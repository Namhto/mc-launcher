//! What the launcher asks of the system itself, because it happens outside its own window.
//! Windows only so far; macOS and Linux come with story E25-3.

#[cfg(windows)]
pub use self::windows::{
    bring_to_front, choose_files, maximise, open_in_browser, show_error, show_folder,
};

#[cfg(not(windows))]
pub fn bring_to_front(_process: u32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn maximise(_process: u32) -> bool {
    true
}

#[cfg(not(windows))]
pub fn open_in_browser(_address: &str) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(not(windows))]
pub fn show_folder(_folder: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(not(windows))]
pub fn choose_files<R: tauri::Runtime>(
    _over: Option<&tauri::WebviewWindow<R>>,
    _question: crate::files::Question,
) -> crate::files::Choosing {
    Box::pin(std::future::ready(Vec::new()))
}

#[cfg(not(windows))]
pub fn show_error(message: &str) {
    eprintln!("{message}");
}

/// Puts a file or a folder into the recycle bin. It waits until that is done.
pub fn put_into_the_recycle_bin(path: &std::path::Path) -> std::io::Result<()> {
    trash::delete(path).map_err(std::io::Error::other)
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};

    use tauri::{Runtime, WebviewWindow};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_STYLE, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, IsZoomed, MB_ICONERROR, MB_OK, MessageBoxW, SW_MAXIMIZE,
        SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow, ShowWindowAsync,
        WS_MAXIMIZEBOX,
    };
    use windows_sys::core::BOOL;

    use crate::files::{Choosing, Question};

    /// Lets the player choose files in the dialog of Windows. The launcher waits behind it.
    pub fn choose_files<R: Runtime>(
        over: Option<&WebviewWindow<R>>,
        question: Question,
    ) -> Choosing {
        let Question {
            title,
            kind,
            ending,
        } = question;
        let dialog = rfd::AsyncFileDialog::new()
            .set_title(title.to_string())
            .add_filter(kind.to_string(), &[ending]);
        let dialog = match over {
            Some(window) => dialog.set_parent(window),
            None => dialog,
        };
        let chosen = dialog.pick_files();
        Box::pin(async move {
            let files = chosen.await.unwrap_or_default();
            files.iter().map(|file| file.path().to_owned()).collect()
        })
    }

    /// Puts the window of another launcher in front of all others, and says whether that process is
    /// a launcher and has a window. Windows allows this to the program that the user has just started, which is the one that
    /// calls this.
    pub fn bring_to_front(process: u32) -> bool {
        if !is_launcher(process) {
            return false;
        }
        let Some(window) = window_of(process) else {
            return false;
        };
        // SAFETY: these calls accept a window that is already gone.
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        true
    }

    /// Maximises the window of a game, and says whether nothing is left to do. The game does it when it takes its
    /// next messages, and while it loads that can take some seconds, so whoever calls this asks again.
    pub fn maximise(process: u32) -> bool {
        let Some(window) = window_of(process) else {
            return false;
        };
        // SAFETY: these calls accept a window that is already gone. The last one does not wait for the game.
        unsafe {
            // A game in full screen has no such button.
            let has_button = GetWindowLongW(window, GWL_STYLE) as u32 & WS_MAXIMIZEBOX != 0;
            if !has_button || IsZoomed(window) != 0 {
                return true;
            }
            ShowWindowAsync(window, SW_MAXIMIZE);
        }
        false
    }

    /// The window of a process that the user can see.
    fn window_of(process: u32) -> Option<HWND> {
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
                    // The launcher has other windows, without a title, that nobody sees.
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
        (!search.window.is_null()).then_some(search.window)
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

    /// Opens a web address in the default browser. Windows would start a program for whatever else it is
    /// given here, so anything that does not begin like a web address is refused once more: the core has
    /// checked it already.
    pub fn open_in_browser(address: &str) -> io::Result<()> {
        if !["https://", "http://"]
            .iter()
            .any(|web| address.starts_with(web))
            || address.contains('\0')
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        shell("open", address.encode_utf16().collect())
    }

    /// Opens a folder in the Explorer. Windows would start a program or open a document for whatever else
    /// it is given, so only a folder gets there.
    pub fn show_folder(folder: &Path) -> io::Result<()> {
        if !folder.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        // Not "open": should a file take the place of the folder in between, that would start it.
        shell("explore", folder.as_os_str().encode_wide().collect())
    }

    /// Has Windows do something with an address or a path.
    fn shell(what: &str, mut with: Vec<u16>) -> io::Result<()> {
        let mut what: Vec<u16> = what.encode_utf16().collect();
        what.push(0);
        with.push(0);
        // SAFETY: both texts end with a zero and live until the call returns, and the thread lets go of
        // COM as often as it took it.
        let answer = unsafe {
            let com = CoInitializeEx(
                null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let answer = ShellExecuteW(
                null_mut(),
                what.as_ptr(),
                with.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            if com >= 0 {
                CoUninitialize();
            }
            answer as usize
        };
        // A number above 32 means that it worked, and one below names the reason.
        if answer > 32 {
            Ok(())
        } else {
            Err(io::Error::other(format!("ShellExecuteW answered {answer}")))
        }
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

        /// A web address is not tried here, because it would open a page in front of whoever runs this.
        #[test]
        fn only_a_web_address_reaches_windows() {
            for other in ["calc.exe", "file:///C:/a.exe", "", "https://a.example/\0b"] {
                assert_eq!(
                    open_in_browser(other).unwrap_err().kind(),
                    io::ErrorKind::InvalidInput,
                    "{other:?}"
                );
            }
        }

        /// A folder is not tried here, because it would open a window in front of whoever runs this.
        #[test]
        fn only_a_folder_reaches_the_explorer() {
            let program = std::env::current_exe().unwrap();
            for other in [program.as_path(), Path::new("nowhere"), Path::new("")] {
                let error = show_folder(other).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::NotADirectory, "{other:?}");
            }
        }

        /// The recycle bin is the one of whoever runs this, so what the test put there is taken out again.
        #[test]
        fn a_folder_goes_into_the_recycle_bin_with_everything_in_it() {
            let temp = tempfile::tempdir().unwrap();
            let folder = temp.path().join("survival");
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("level.dat"), "a world").unwrap();

            // The one that the app gives to the core.
            let recycle = crate::outside::outside().recycle;
            recycle(&folder).unwrap();

            assert!(!folder.exists());
            let mut there = trash::os_limited::list().unwrap();
            there.retain(|item| item.original_path() == folder);
            assert_eq!(there.len(), 1);
            trash::os_limited::purge_all(there).unwrap();
            assert!(recycle(&folder).is_err(), "nothing is there any more");
        }

        #[test]
        fn a_launcher_without_a_window_cannot_be_shown() {
            assert!(!bring_to_front(std::process::id()));
        }

        /// What it does with a window is in the scenario G1-23, on a desktop that nobody sees.
        #[test]
        fn a_game_without_a_window_is_not_maximised_yet() {
            assert!(!maximise(std::process::id()));
        }
    }
}
