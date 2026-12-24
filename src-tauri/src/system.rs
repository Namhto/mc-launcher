//! What the launcher asks of the system itself, because it happens outside its own window.
//! Windows only so far; macOS and Linux come with story E25-3.

#[cfg(windows)]
pub use self::windows::{bring_to_front, show_error};

#[cfg(windows)]
mod windows {
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        MB_ICONERROR, MB_OK, MessageBoxW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows_sys::core::BOOL;

    /// Puts the window of another process in front of all others, and says whether it has one.
    /// Windows allows this to the program that the user has just started, which is the one that
    /// calls this.
    pub fn bring_to_front(process: u32) -> bool {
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

    /// Shows a message in a window of the system, for when the launcher cannot open its own.
    pub fn show_error(message: &str) {
        let text = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (message, title) = (text(message), text("MC Launcher"));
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
}

#[cfg(not(windows))]
pub fn bring_to_front(_process: u32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn show_error(message: &str) {
    eprintln!("{message}");
}
