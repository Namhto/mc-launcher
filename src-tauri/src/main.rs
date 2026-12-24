//! The desktop app: opens the window and, from story E1-2 on, passes typed commands from the UI to
//! the core.

// A release build opens no console window beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("the app could not start");
}
