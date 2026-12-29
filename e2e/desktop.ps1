# Runs a program on a Windows desktop of its own, so that its windows are real but never appear in front of
# the user, take the focus or receive what the user types. Whatever the program starts is on that desktop too.
#
# e2e/app.ts talks to it over standard input and output, one line at a time:
#   out  started <process id>     the program runs
#   in   title                    out  title <title of the visible window, or nothing>
#   in   state                    out  state <minimized or normal>, of the visible window
#   in   maximized <process id>   out  maximized <yes or no>, of the visible window of a program on this desktop
#   in   minimize                 minimizes the window
#   in   again                    starts the program a second time;  out  again <exit code> when that one ends
#   in   close                    asks the window to close, as its close button does
#   out  exit <code>              the program has ended
# When standard input ends, or this script is killed, Windows ends the program with all it started.
param([Parameter(Mandatory = $true)][string]$Executable)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class HiddenDesktop
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct StartupInfo
    {
        public int cb; public string reserved; public string desktop; public string title;
        public int x, y, width, height, columns, rows, fill, flags; public short show, reservedSize;
        public IntPtr reservedBytes, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct ProcessInfo { public IntPtr process, thread; public uint processId, threadId; }
    [StructLayout(LayoutKind.Sequential)]
    struct JobLimits
    {
        public long processTime, jobTime; public uint flags; public UIntPtr minimumMemory, maximumMemory; public uint processes;
        public UIntPtr affinity; public uint priority, scheduling; public ulong reads, writes, others, readBytes, writtenBytes, otherBytes;
        public UIntPtr processMemory, jobMemory, peakProcessMemory, peakJobMemory;
    }
    delegate bool WindowCallback(IntPtr window, IntPtr data);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr desktop);
    [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desktop, WindowCallback callback, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int size);
    [DllImport("user32.dll", SetLastError = true)] static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcessW(string file, StringBuilder command, IntPtr processSecurity, IntPtr threadSecurity, bool inherit,
        uint flags, IntPtr environment, string folder, ref StartupInfo startup, out ProcessInfo info);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateJobObjectW(IntPtr security, string name);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool SetInformationJobObject(IntPtr job, int kind, ref JobLimits limits, int size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32.dll")] static extern bool TerminateJobObject(IntPtr job, uint code);
    [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr process, uint code);
    [DllImport("kernel32.dll")] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out uint code);

    const int ExtendedLimits = 9, Minimize = 6;
    const uint GenericAll = 0x10000000, CreateNoWindow = 0x08000000, CreateSuspended = 0x4, KillOnJobClose = 0x2000, CloseMessage = 0x0010, Infinite = 0xFFFFFFFF;

    static IntPtr desktop;
    static uint processId;

    public static void Run(string executable)
    {
        Console.OutputEncoding = new UTF8Encoding(false);
        string name = "mc-launcher-e2e-" + Process.GetCurrentProcess().Id;
        desktop = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, GenericAll, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Win32Exception();
        // The windows are reached from a thread on the same desktop. This one may already belong to the user's.
        Exception failure = null;
        var worker = new Thread(() => { try { Serve(executable, name); } catch (Exception e) { failure = e; } });
        worker.Start();
        worker.Join();
        if (failure != null) throw failure;
    }

    static void Serve(string executable, string name)
    {
        if (!SetThreadDesktop(desktop)) throw new Win32Exception();
        // Windows ends everything in the job when its last handle closes, so also when this helper is killed.
        IntPtr job = CreateJobObjectW(IntPtr.Zero, null);
        var limits = new JobLimits { flags = KillOnJobClose };
        if (job == IntPtr.Zero || !SetInformationJobObject(job, ExtendedLimits, ref limits, Marshal.SizeOf(limits))) throw new Win32Exception();

        ProcessInfo info = Launch(executable, name, job);
        processId = info.processId;
        Console.WriteLine("started " + processId);

        Thread watcher = Watch(info.process, "exit");

        for (string line = Console.ReadLine(); line != null; line = Console.ReadLine())
        {
            if (line == "title") Console.WriteLine("title " + Title());
            if (line == "state") Console.WriteLine("state " + (Minimized() ? "minimized" : "normal"));
            if (line.StartsWith("maximized ")) Console.WriteLine("maximized " + (Maximized(uint.Parse(line.Substring(10))) ? "yes" : "no"));
            if (line == "minimize") EachWindow(processId, (window, title) => ShowWindow(window, Minimize));
            if (line == "again") Watch(Launch(executable, name, job).process, "again");
            if (line == "close") EachWindow(processId, (window, title) => PostMessageW(window, CloseMessage, IntPtr.Zero, IntPtr.Zero));
        }

        TerminateJobObject(job, 1);
        watcher.Join(10000);
    }

    static ProcessInfo Launch(string executable, string name, IntPtr job)
    {
        var startup = new StartupInfo { desktop = name };
        startup.cb = Marshal.SizeOf(startup);
        ProcessInfo info;
        if (!CreateProcessW(executable, new StringBuilder("\"" + executable + "\""), IntPtr.Zero, IntPtr.Zero, false,
            CreateNoWindow | CreateSuspended, IntPtr.Zero, null, ref startup, out info)) throw new Win32Exception();
        if (!AssignProcessToJobObject(job, info.process))
        {
            var error = new Win32Exception();
            TerminateProcess(info.process, 1);
            throw error;
        }
        ResumeThread(info.thread);
        return info;
    }

    // Writes the word and the exit code when the process ends.
    static Thread Watch(IntPtr process, string word)
    {
        var watcher = new Thread(() =>
        {
            uint code;
            WaitForSingleObject(process, Infinite);
            GetExitCodeProcess(process, out code);
            Console.WriteLine(word + " " + unchecked((int)code));
        });
        watcher.IsBackground = true;
        watcher.Start();
        return watcher;
    }

    static bool Minimized()
    {
        bool minimized = false;
        EachWindow(processId, (window, title) => { minimized = minimized || IsIconic(window); });
        return minimized;
    }

    static bool Maximized(uint process)
    {
        bool maximized = false;
        EachWindow(process, (window, title) => { maximized = maximized || IsZoomed(window); });
        return maximized;
    }

    static string Title()
    {
        string found = "";
        EachWindow(processId, (window, title) => { if (found == "") found = title; });
        return found;
    }

    // The visible windows with a title. The app also has windows without one that are inner parts of its event loop and its
    // web view: asked to close, they are gone and the app no longer reacts.
    static void EachWindow(uint process, Action<IntPtr, string> action)
    {
        EnumDesktopWindows(desktop, (window, data) =>
        {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            var title = new StringBuilder(512);
            if (owner == process && IsWindowVisible(window) && GetWindowTextW(window, title, title.Capacity) > 0) action(window, title.ToString());
            return true;
        }, IntPtr.Zero);
    }
}
'@

try { [HiddenDesktop]::Run($Executable) }
catch { [Console]::Error.WriteLine($_.Exception.GetBaseException().Message); exit 1 }
