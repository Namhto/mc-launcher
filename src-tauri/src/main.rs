//! The desktop app: opens the window and connects its UI to the core.

// A release build opens no console window beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod files;
mod navigation;
mod outside;
mod start;
mod system;

use std::process::ExitCode;

use start::Start;

fn main() -> ExitCode {
    let context = tauri::generate_context!();
    let given = std::env::var_os(start::DATA_FOLDER_VARIABLE);
    let started = start::data_folder(given, &context.config().identifier)
        .and_then(|root| start::start(&root, start::PATIENCE, system::bring_to_front));
    match started {
        Ok(Start::First(data)) => {
            let app = tauri::Builder::default().plugin(navigation::guard());
            #[cfg(debug_assertions)]
            let app = outside::with_drags_of_a_test(app);
            bridge::connect(app, data, outside::outside(), outside::chooser())
                .run(context)
                .expect("the app could not start");
            ExitCode::SUCCESS
        }
        Ok(Start::Second) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            system::show_error(&error.message);
            ExitCode::FAILURE
        }
    }
}
