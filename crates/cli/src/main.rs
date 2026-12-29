//! Command-line test binary: calls the core with no UI. It is a development tool and is not part
//! of the installed app.
//!
//! `info` prints the name and the version. Every other command goes through the running core the
//! way a command of the UI does, on the data folder it is given, and prints a line of JSON for each
//! event and then one for the answer. The exit code is 0 for a result, 1 for an error of the core
//! and 2 for a wrong call.

use std::io::BufRead;
use std::path::{Component, Path};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use mc_launcher_core::Core;
use mc_launcher_core::error::{Error, ErrorCode, Result};
use mc_launcher_core::net::{CancellationToken, Download, Expected, Settings, Transfer};
use mc_launcher_core::store::{self, DataFolder, Document};
use mc_launcher_core::task::{Task, TaskState};
use mc_launcher_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const USAGE: &str = "usage: mc-launcher-cli info
       mc-launcher-cli <data folder> report <text>
       mc-launcher-cli <data folder> diagnostics
       mc-launcher-cli <data folder> rewrite    writes trial.json over and over until it is killed
       mc-launcher-cli <data folder> fetch <address> <size> <sha1> <file>
                                                downloads a file to a place inside the data folder
       mc-launcher-cli <data folder> task fetch <address> <size> <sha1> <file>
                                                the same as a task; on its input, a line \"cancel\"
                                                stops it and a line \"retry\" runs it again after
                                                it has failed; a failed task waits for that line
                                                until the input ends
       mc-launcher-cli <data folder> install <version>
                                                fetches the files of a game version from Mojang into
                                                the shared store, as a task that takes the same
                                                lines
       mc-launcher-cli <data folder> verify <version>
                                                checks the files of a game version and fetches those
                                                that are missing or wrong, as a task like the others";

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
        Some([folder, "report", text]) => with_core(folder, |core| {
            core.answer("report_problem", || core.report_problem(text))
        }),
        Some([folder, "diagnostics"]) => with_core(folder, |core| Ok(core.diagnostics())),
        Some([folder, "rewrite"]) => with_core(folder, |core| -> Result<()> {
            rewrite(&core.data().root().join("trial.json"))
        }),
        Some([folder, "fetch", address, size, sha1, file]) => {
            let Ok(size) = size.parse() else {
                return wrong_call();
            };
            with_core(folder, |core| {
                core.answer("fetch", || fetch(core, address, size, sha1, file))
            })
        }
        Some([folder, "task", "fetch", address, size, sha1, file]) => {
            let Ok(size) = size.parse() else {
                return wrong_call();
            };
            with_core(folder, |core| {
                // What goes wrong before there is a task is logged like the error of any command. The
                // failure of the task itself is logged by the task.
                let begun = || begin(core, address, size, sha1, file);
                follow(core, core.answer("task fetch", begun)?)
            })
        }
        Some([folder, "install", version]) => with_core(folder, |core| {
            follow(
                core,
                core.answer("install", || core.install_version(version, version))?,
            )
        }),
        Some([folder, "verify", version]) => with_core(folder, |core| {
            follow(
                core,
                core.answer("verify", || core.verify_files(version, version))?,
            )
        }),
        _ => wrong_call(),
    }
}

fn wrong_call() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn with_core<T: Serialize>(folder: &str, command: impl FnOnce(&Core) -> Result<T>) -> ExitCode {
    // Only an empty name has no path.
    let Ok(folder) = std::path::absolute(folder) else {
        return wrong_call();
    };
    // The test server speaks plain http on this computer, which the launcher itself never asks.
    let network = Settings {
        http_to_this_computer: true,
        ..Settings::default()
    };
    let answer = DataFolder::open(folder).and_then(|data| {
        command(&Core::with_network(data, network, |event| {
            print("event", event)
        }))
    });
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

fn print(kind: &str, content: impl Serialize) {
    let content: Value = serde_json::to_value(content).expect("the core's types fit into JSON");
    println!("{}", json!({ kind: content }));
}

/// A file whose two parts fit together only when both come from the same write.
#[derive(Serialize, Deserialize)]
struct Trial {
    round: usize,
    rounds: Vec<usize>,
}

impl Document for Trial {
    const SCHEMA: u32 = 1;
}

fn rewrite(path: &Path) -> Result<()> {
    let first = store::read::<Trial>(path)?.map_or(0, |trial| trial.round + 1);
    print("event", json!({ "from": first }));
    for round in first.. {
        // Large enough for a write to take several steps.
        let rounds = vec![round; 20_000];
        store::write(path, &Trial { round, rounds })?;
    }
    Ok(())
}

/// Downloads one file the way the launcher downloads all of them: checked against its size and
/// its hash, and moved to its place only when both fit.
fn fetch(core: &Core, address: &str, size: u64, sha1: &str, file: &str) -> Result<()> {
    let download = download(core, address, size, sha1, file)?;
    let net = core.net()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the runtime starts")
        .block_on(net.download(&download, &Transfer::new(), &CancellationToken::new()))
}

fn download(core: &Core, address: &str, size: u64, sha1: &str, file: &str) -> Result<Download> {
    let inside = Path::new(file)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if file.is_empty() || !inside {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            Text::unlisted("The file has to be inside the data folder."),
            format!("{file:?} is not a path below the data folder"),
        ));
    }
    Ok(Download {
        url: address.to_owned(),
        target: core.data().root().join(file),
        expected: Expected::sha1(size, sha1)?,
    })
}

/// Waits for a task of the core, which is how the launcher runs all long work. Every change of the
/// task is printed as an event. On the input, a line "cancel" stops the task, and a line
/// "retry" runs it again once it has failed; a failed task waits for that line until the input
/// ends. The answer is the task as it ended, or the error it failed with.
fn follow(core: &Core, id: u32) -> Result<Task> {
    // The input is read in a thread of its own, which ends with the process: a read that waits
    // cannot be given up.
    let (said, lines) = mpsc::channel();
    std::thread::spawn(move || {
        // A line that is no text is a line like any other that says nothing.
        let (mut input, mut line) = (std::io::stdin().lock(), Vec::new());
        while matches!(input.read_until(b'\n', &mut line), Ok(read) if read > 0) {
            if said
                .send(String::from_utf8_lossy(&line).into_owned())
                .is_err()
            {
                break;
            }
            line.clear();
        }
    });
    let mut input_has_ended = false;
    loop {
        match lines.recv_timeout(Duration::from_millis(10)) {
            Ok(line) if line.trim() == "cancel" => core.tasks().cancel(id),
            Ok(line) if line.trim() == "retry" => {
                core.answer("task retry", || core.tasks().retry(id))?;
            }
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                input_has_ended = true;
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let list = core.tasks().list();
        let task = list.into_iter().find(|task| task.id == id);
        let Some(task) = task else {
            unreachable!("nothing takes the task out of the list");
        };
        match &task.state {
            TaskState::Running | TaskState::Cancelling => {}
            TaskState::Finished => return Ok(task),
            TaskState::Failed(error) if input_has_ended => return Err(error.clone()),
            // A line "retry" can still come.
            TaskState::Failed(_) => {}
            TaskState::Cancelled => {
                return Err(Error::new(
                    ErrorCode::Cancelled,
                    Text::unlisted("The task was cancelled."),
                    "a line on the input asked for it",
                ));
            }
        }
    }
}

/// Starts the download as a task and gives the number of the task.
fn begin(core: &Core, address: &str, size: u64, sha1: &str, file: &str) -> Result<u32> {
    let download = download(core, address, size, sha1, file)?;
    let net = core.net()?.clone();
    core.tasks()
        .start(Text::unlisted(format!("Fetch of {file}")), move |step| {
            let (net, download) = (net.clone(), download.clone());
            async move {
                step.stage(Text::unlisted("Downloading"));
                net.download(&download, step.transfer(), step.stop())
                    .await?;
                Ok(Text::unlisted("Downloaded and checked"))
            }
        })
}
