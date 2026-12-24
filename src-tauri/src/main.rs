//! The desktop app: opens the window and connects its UI to the core.

// A release build opens no console window beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;

fn main() {
    bridge::connect(tauri::Builder::default())
        .run(tauri::generate_context!())
        .expect("the app could not start");
}
