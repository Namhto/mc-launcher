//! The bridge between the UI and the core: the commands the UI may call, and the core's events.
//!
//! There is no launcher logic here. A command hands its arguments to the core and gives back the
//! answer. `src/core/bindings.ts` is generated from this file and the core's types; after a change
//! run `npm run bindings` and look at the difference.

use mc_launcher_core::error::Result;
use mc_launcher_core::event::Event;
use mc_launcher_core::store::DataFolder;
use mc_launcher_core::{AppInfo, Core};
use serde::Serialize;
use specta::Type;
use tauri::{Manager, Runtime, State};
use tauri_specta::{ErrorHandlingMode, Event as _, collect_commands, collect_events};

/// Gives the UI an answer of the core as a value it has to look at, error or not. Anything else that
/// goes wrong, such as a command that does not exist, is a mistake in the program and is thrown.
const TYPED_ERROR: &str = r#"async function typedError<T, E>(result: Promise<T>): Promise<{ status: "ok"; data: T } | { status: "error"; error: E }> {
    try {
        return { status: "ok", data: await result };
    } catch (e) {
        if (typeof e === "object" && e !== null && "code" in e) return { status: "error", error: e as E };
        throw e instanceof Error ? e : new Error(String(e));
    }
}"#;

/// The one Tauri event that carries every event of the core.
#[derive(Debug, Clone, Serialize, Type, tauri_specta::Event)]
pub struct CoreEvent(pub Event);

/// The launcher's name and version.
#[tauri::command]
fn app_info() -> AppInfo {
    mc_launcher_core::app_info()
}

/// Takes a script error of the UI into the launcher log.
#[tauri::command]
fn report_problem(core: State<'_, Core>, text: String) -> Result<()> {
    core.answer("report_problem", core.report_problem(&text))
}

fn definition<R: Runtime>() -> tauri_specta::Builder<R> {
    tauri_specta::Builder::new()
        .commands(collect_commands![app_info, report_problem])
        .events(collect_events![CoreEvent])
        .error_handling(ErrorHandlingMode::Result)
        .typed_error_impl(TYPED_ERROR)
        // The core's types only travel towards the UI, so one TypeScript type each is enough.
        .disable_serde_phases()
        // For byte counts and the like. JavaScript is exact up to 9 petabytes.
        .dangerously_cast_bigints_to_number()
}

/// Adds the commands and the core to the app. It uses the one setup hook that Tauri has, so anything
/// else that has to happen at the start goes in here too.
pub fn connect<R: Runtime>(app: tauri::Builder<R>, data: DataFolder) -> tauri::Builder<R> {
    let definition = definition();
    app.invoke_handler(definition.invoke_handler())
        .setup(move |app| {
            definition.mount_events(app)?;
            let handle = app.handle().clone();
            app.manage(Core::new(data, move |event| {
                // This fails only while the app ends, when nobody listens any more.
                let _ = CoreEvent(event).emit(&handle);
            }));
            Ok(())
        })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc;

    use mc_launcher_core::error::{Error, ErrorCode};
    use mc_launcher_core::event::{LogLevel, Progress, TaskChange, TaskState};
    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;
    use tauri::{Listener, WebviewWindow, WebviewWindowBuilder};
    use tempfile::TempDir;

    use super::*;

    /// The app with a window that is not drawn, and every event that reaches the UI.
    fn window() -> (WebviewWindow<MockRuntime>, mpsc::Receiver<Value>, TempDir) {
        let folder = tempfile::tempdir().expect("there is a temporary folder");
        let data = DataFolder::open(folder.path()).expect("the data folder opens");
        let mut app = connect(mock_builder(), data)
            .build(mock_context(noop_assets()))
            .expect("the app builds");
        // The setup runs with the first turn of the event loop.
        #[allow(deprecated)]
        app.run_iteration(|_, _| {});
        let window = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("the window builds");
        let (sender, events) = mpsc::channel();
        window.listen_any("core-event", move |event| {
            let _ = sender.send(serde_json::from_str(event.payload()).expect("events are JSON"));
        });
        (window, events, folder)
    }

    /// Calls a command the way the web view does.
    fn call(
        window: &WebviewWindow<MockRuntime>,
        command: &str,
        arguments: Value,
    ) -> std::result::Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        tauri::test::get_ipc_response(
            window,
            InvokeRequest {
                cmd: command.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().expect("the address is valid"),
                body: InvokeBody::Json(arguments),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize().expect("answers are JSON"))
    }

    #[test]
    fn a_command_gives_the_ui_a_typed_result() {
        let (window, _events, _folder) = window();

        assert_eq!(
            call(&window, "app_info", json!({})),
            Ok(json!({ "name": "MC Launcher", "version": env!("CARGO_PKG_VERSION") }))
        );
    }

    #[test]
    fn a_command_that_fails_gives_the_ui_a_typed_error_and_the_log_its_detail() {
        let (window, events, _folder) = window();

        let answer = call(&window, "report_problem", json!({ "text": " " }));

        assert_eq!(
            answer,
            Err(json!({ "code": "invalidInput", "message": "There is nothing to report." }))
        );
        let logged = events.try_recv().expect("the error is logged");
        assert_eq!(logged["type"], "log");
        assert_eq!(logged["data"]["level"], "error");
        let text = logged["data"]["text"].as_str().expect("a line has a text");
        assert!(text.starts_with("report_problem: InvalidInput"), "{text}");
        assert!(text.contains("without a text"), "{text}");
    }

    #[test]
    fn every_kind_of_event_reaches_the_ui() {
        let (window, events, _folder) = window();
        let core = window.state::<Core>();

        core.send(Event::Progress(Progress {
            task: 7,
            stage: "Downloading".into(),
            percent: Some(50),
            done_bytes: Some(5_000_000_000),
            total_bytes: None,
        }));
        core.send(Event::State(TaskChange {
            task: 7,
            state: TaskState::Failed(Error::new(ErrorCode::InvalidInput, "No.", "for the log")),
        }));
        core.send(Event::State(TaskChange {
            task: 8,
            state: TaskState::Running,
        }));
        core.log(LogLevel::Info, "hello");

        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [
                json!({ "type": "progress", "data": {
                    "task": 7, "stage": "Downloading", "percent": 50,
                    "doneBytes": 5_000_000_000_u64, "totalBytes": null } }),
                json!({ "type": "state", "data": { "task": 7, "state": {
                    "type": "failed", "error": { "code": "invalidInput", "message": "No." } } } }),
                json!({ "type": "state", "data": { "task": 8, "state": { "type": "running" } } }),
                json!({ "type": "log", "data": { "level": "info", "text": "hello" } }),
            ]
        );
    }

    #[test]
    fn a_command_that_is_not_listed_is_refused() {
        let (window, _events, _folder) = window();

        assert!(call(&window, "read_token", json!({})).is_err());
    }

    /// Writes the TypeScript side anew and fails when that changed the file, so that nobody can
    /// change a type here and forget the UI.
    #[test]
    fn the_typescript_bindings_are_up_to_date() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/core/bindings.ts");
        let before = fs::read_to_string(&file).unwrap_or_default();

        // The generated code has unused parts, which this project's compiler settings refuse.
        let typescript = specta_typescript::Typescript::default().header("// @ts-nocheck\n");
        definition::<MockRuntime>()
            .export(typescript, &file)
            .expect("the bindings can be written");

        let after = fs::read_to_string(&file).expect("the bindings exist");
        assert!(
            before == after,
            "src/core/bindings.ts was out of date and has been written anew. Look at the \
             difference, adapt the UI and commit it."
        );
    }
}
