//! What the launcher asks of the system itself, because it happens outside its own window.
//! Windows only so far; macOS and Linux come with story E25-3.

#[cfg(windows)]
pub use self::windows::{bring_to_front, show_error};

#[cfg(not(windows))]
pub fn bring_to_front(_process: u32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn show_error(message: &str) {
    eprintln!("{message}");
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        MB_ICONERROR, MB_OK, MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows_sys::core::BOOL;

    /// Puts the window of another launcher in front of all others, and says whether that process is
    /// a launcher and has a window. Windows allows this to the program that the user has just started, which is the one that
    /// calls this.
    pub fn bring_to_front(process: u32) -> bool {
        if !is_launcher(process) {
            return false;
        }

        struct Search {
            process: u32,
            window: HWND,
        }

        unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
            // SAFETY: `search` is the pointer given to `EnumWindows` below, which is valid and used
            // by nobody else until that call returns.
            let search = unsafe { &mut *(search as *mut Search) };
            let mut process = 0;
            // SAFETY: Windows hands out the window, and these calls accept one that is already gone.
            let is_it = unsafe {
                GetWindowThreadProcessId(window, &mut process);
                process == search.process
                    && IsWindowVisible(window) != 0
                    // The app has other windows, without a title, that nobody sees.
                    && GetWindowTextLengthW(window) > 0
            };
            if is_it {
                search.window = window;
            }
            BOOL::from(!is_it)
        }

        let mut search = Search {
            process,
            window: null_mut(),
        };
        // SAFETY: `look` has the expected signature, and `search` outlives the call.
        unsafe { EnumWindows(Some(look), &raw mut search as LPARAM) };
        if search.window.is_null() {
            return false;
        }
        // SAFETY: these calls accept a window that is already gone.
        unsafe {
            if IsIconic(search.window) != 0 {
                ShowWindow(search.window, SW_RESTORE);
            }
            SetForegroundWindow(search.window);
        }
        true
    }

    /// Whether the process runs an executable with the name of this one. The folder may differ,
    /// because two copies of the launcher can share a data folder.
    fn is_launcher(process: u32) -> bool {
        let own = std::env::current_exe().ok();
        let own = own.as_deref().and_then(|path| path.file_name());
        let other = executable(process);
        let other = other.as_deref().and_then(|path| path.file_name());
        matches!((own, other), (Some(own), Some(other)) if own.eq_ignore_ascii_case(other))
    }

    fn executable(process: u32) -> Option<PathBuf> {
        // The longest path Windows knows.
        let mut path = vec![0; 32_768];
        let mut length = path.len() as u32;
        // SAFETY: the handle is used only when it was given and is closed once, and `length` is the
        // size of the buffer, which outlives the call.
        let found = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            if handle.is_null() {
                return None;
            }
            let found = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                path.as_mut_ptr(),
                &mut length,
            );
            CloseHandle(handle);
            found != 0
        };
        found.then(|| OsString::from_wide(&path[..length as usize]).into())
    }

    /// Shows a message in a window of the system, for when the launcher cannot open its own.
    pub fn show_error(message: &str) {
        let text = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (message, title) = (text(message), text(mc_launcher_core::app_info().name));
        // SAFETY: both texts end with a zero and live until the call returns.
        unsafe {
            MessageBoxW(
                null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }

    #[cfg(test)]
    mod tests {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        use super::*;

        #[test]
        fn only_a_process_of_the_same_program_is_a_launcher() {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            // Waits for its input until it is killed.
            let mut other = Command::new("cmd")
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let found = executable(other.id());
            let other_is_launcher = is_launcher(other.id());
            other.kill().unwrap();
            other.wait().unwrap();

            assert!(found.unwrap().ends_with("cmd.exe"));
            assert!(!other_is_launcher);
            assert!(is_launcher(std::process::id()));
            // The system itself, which nobody may open.
            assert!(!is_launcher(4));
        }

        #[test]
        fn a_launcher_without_a_window_cannot_be_shown() {
            assert!(!bring_to_front(std::process::id()));
        }
    }
}
