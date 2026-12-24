//! Command-line test binary: calls the core with no UI. It is a development tool and is not part
//! of the installed app.

use std::process::ExitCode;

const USAGE: &str = "usage: mc-launcher-cli info";

fn main() -> ExitCode {
    // `args_os`, because `args` panics on an argument that is not valid Unicode.
    let args: Vec<_> = std::env::args_os().skip(1).collect();

    if args.len() == 1 && args[0] == "info" {
        let info = mc_launcher_core::app_info();
        println!("{} {}", info.name, info.version);
        ExitCode::SUCCESS
    } else {
        eprintln!("{USAGE}");
        ExitCode::from(2)
    }
}
