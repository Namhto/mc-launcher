//! Command-line test binary: calls the core with no UI. It is a development tool and is not part
//! of the installed app.
//!
//! `info` prints the name and the version. Every other command goes through the running core the
//! way a command of the UI does, and prints a line of JSON for each event and then one for the
//! answer. The exit code is 0 for a result, 1 for an error of the core and 2 for a wrong call.

use std::process::ExitCode;

use mc_launcher_core::Core;
use mc_launcher_core::error::Result;
use serde::Serialize;
use serde_json::{Value, json};

const USAGE: &str = "usage: mc-launcher-cli info | report <text>";

fn main() -> ExitCode {
    // `args_os`, because `args` panics on an argument that is not valid Unicode.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let args: Option<Vec<&str>> = args.iter().map(|arg| arg.to_str()).collect();

    match args.as_deref() {
        Some(["info"]) => {
            let info = mc_launcher_core::app_info();
            println!("{} {}", info.name, info.version);
            ExitCode::SUCCESS
        }
        Some(["report", text]) => {
            let core = Core::new(|event| print("event", event));
            print_answer(core.answer("report_problem", core.report_problem(text)))
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn print(kind: &str, content: impl Serialize) {
    let content: Value = serde_json::to_value(content).expect("the core's types fit into JSON");
    println!("{}", json!({ kind: content }));
}

fn print_answer(answer: Result<impl Serialize>) -> ExitCode {
    match answer {
        Ok(result) => {
            print("result", result);
            ExitCode::SUCCESS
        }
        Err(error) => {
            print("error", error);
            ExitCode::FAILURE
        }
    }
}
