//! Runs the built binary the way a person or the end-to-end harness does.

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mc_launcher_test_server::{Answer, Server};
use serde_json::json;
use sha1::{Digest, Sha1};

fn run(args: &[impl AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mc-launcher-cli"))
        .args(args)
        .output()
        .expect("the binary starts")
}

#[test]
fn info_prints_what_the_core_answers() {
    let output = run(&["info"]);

    let info = mc_launcher_core::app_info();
    let printed = String::from_utf8(output.stdout).expect("the output is UTF-8");
    assert!(output.status.success());
    assert_eq!(
        printed.trim_end(),
        format!("{} {}", info.name, info.version)
    );
}

#[test]
fn anything_else_prints_the_usage_and_fails() {
    for args in [
        &[][..],
        &["unknown"],
        &["info", "extra"],
        &["folder", "report"],
        &[
            "folder",
            "fetch",
            "https://example.org/file",
            "five",
            "00",
            "file",
        ],
        &["folder", "fetch", "https://example.org/file", "5", "00"],
        &["folder", "install"],
        &["folder", "verify"],
        &[
            "folder",
            "task",
            "fetch",
            "https://example.org/file",
            "five",
            "00",
            "file",
        ],
        &[
            "folder",
            "task",
            "https://example.org/file",
            "5",
            "00",
            "file",
        ],
    ] {
        let output = run(args);

        assert_eq!(output.status.code(), Some(2), "arguments: {args:?}");
        assert!(output.stdout.is_empty(), "arguments: {args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).starts_with("usage:"));
    }
}

/// Windows allows arguments that are not valid Unicode, and `std::env::args` panics on them.
#[cfg(windows)]
#[test]
fn an_argument_that_is_not_unicode_prints_the_usage_and_fails() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    let unpaired_surrogate = OsString::from_wide(&[0xD800]);
    let output = run(&[unpaired_surrogate]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("usage:"));
}

fn json_lines(output: &Output) -> Vec<serde_json::Value> {
    std::str::from_utf8(&output.stdout)
        .expect("the output is UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is JSON"))
        .collect()
}

/// Gold scenario G0-2.
#[test]
fn g0_2_the_core_answers_without_the_ui() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_str().unwrap();
    let output = run(&[folder, "report", "it broke"]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        json_lines(&output),
        [
            json!({ "event": { "type": "log", "data": { "level": "error", "text": "UI: it broke" } } }),
            json!({ "result": null }),
        ]
    );

    let output = run(&[folder, "report", ""]);

    assert_eq!(output.status.code(), Some(1));
    let lines = json_lines(&output);
    assert_eq!(lines.len(), 2);
    let logged = lines[0]["event"]["data"]["text"].as_str().unwrap();
    assert!(logged.contains("(the UI reported a problem without a text)"));
    assert_eq!(
        lines[1],
        json!({ "error": { "code": "invalidInput", "message": "There is nothing to report." } })
    );
}

/// The round in the file that `rewrite` writes, or `None` when there is no file yet. Panics when the
/// file is not whole.
fn whole_round(file: &Path) -> Option<u64> {
    let content = match fs::read(file) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => panic!("the file cannot be read: {error}"),
    };
    let trial: serde_json::Value = serde_json::from_slice(&content).expect("the file is whole");
    let rounds = trial["rounds"].as_array().unwrap();
    assert_eq!(rounds.len(), 20_000);
    assert!(rounds.iter().all(|round| *round == trial["round"]));
    trial["round"].as_u64()
}

/// Gold scenario G0-5. Each round kills the process at another moment of its writing, and the next
/// one has to be able to read what is there. A kill rarely hits the few microseconds in which a
/// careless write leaves half a file, so the file is also read all the time while it is written: what
/// a reader can see at some moment is what a stop at that moment would leave.
#[test]
fn g0_5_a_file_survives_a_stop_in_mid_write() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("trial.json");
    let mut last_round = None;

    for kill in 0..25 {
        let mut writer = Command::new(env!("CARGO_BIN_EXE_mc-launcher-cli"))
            .args([folder.path().as_os_str(), OsStr::new("rewrite")])
            .stdout(Stdio::piped())
            .spawn()
            .expect("the binary starts");
        // The first line comes when the old file has been read and the writing begins.
        let mut line = String::new();
        BufReader::new(writer.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert!(line.contains("from"), "kill {kill}: {line}");
        let stop = Instant::now() + Duration::from_micros(20_000 + kill * 1_700);
        while Instant::now() < stop {
            if let Some(round) = whole_round(&file) {
                assert!(Some(round) >= last_round, "kill {kill}");
                last_round = Some(round);
            }
        }
        writer.kill().unwrap();
        writer.wait().unwrap();

        let round = whole_round(&file);
        assert!(
            round >= last_round,
            "kill {kill}: {round:?} after {last_round:?}"
        );
        last_round = round;
    }
    assert!(last_round > Some(0), "nothing was written");
}

/// The install itself is tried against a stand-in of Mojang in the core, and against Mojang by the live
/// scenario G1-2.
#[test]
fn an_install_is_a_task_that_says_why_it_failed() {
    let folder = tempfile::tempdir().unwrap();

    // No version has such a name, so nobody is asked.
    let output = run(&[folder.path().to_str().unwrap(), "install", "../26.4.1"]);

    assert_eq!(output.status.code(), Some(1));
    let lines = json_lines(&output);
    assert_eq!(
        lines[0]["event"]["data"]["title"],
        "../26.4.1: getting the game"
    );
    assert_eq!(
        lines.last().unwrap(),
        &json!({ "error": { "code": "invalidInput",
            "message": "MC Launcher does not know this game version. Choose another one. \
                Nothing new was downloaded." } })
    );
}

#[test]
fn a_data_folder_in_use_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let _open = mc_launcher_core::store::DataFolder::open(folder.path()).unwrap();

    let output = run(&[folder.path().to_str().unwrap(), "report", "x"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(json_lines(&output)[0]["error"]["code"], "alreadyRunning");
}

#[test]
fn a_data_folder_without_a_name_is_a_wrong_call() {
    let output = run(&["", "report", "x"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage"));
}

fn sha1_of(content: &[u8]) -> String {
    Sha1::digest(content)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The names of what is in a folder, which may not be there.
fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// Gold scenario G0-3.
#[test]
fn g0_3_a_download_is_verified() {
    let temporary = tempfile::tempdir().unwrap();
    // A data folder sits below the name of the player, which can hold a space and any letter.
    let folder = temporary.path().join("Zoë Müller données");
    let data = folder.to_str().unwrap();
    let unfinished = folder.join("cache/downloads");
    let server = Server::start();
    let content: Vec<u8> = (0..200_000usize)
        .map(|at| (at * 7 + at / 253) as u8)
        .collect();
    let (size, sha1) = (content.len().to_string(), sha1_of(&content));
    let fetch = |path: &str, sha1: &str, file: &str| {
        let url = server.url(path);
        run(&[data, "fetch", &url, &size, sha1, file])
    };

    // A file with the right hash is stored.
    server.serve("/right", [Answer::file(content.clone())]);
    let output = fetch("/right", &sha1, "shared/libraries/right é ж.jar");

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(json_lines(&output), [json!({ "result": null })]);
    let stored = folder.join("shared/libraries/right é ж.jar");
    assert_eq!(fs::read(stored).unwrap(), content);
    assert_eq!(names_in(&unfinished), [] as [&str; 0]);

    // A server that fails once is asked again, and the log says so.
    server.serve(
        "/again",
        [Answer::status(503), Answer::file(content.clone())],
    );
    let output = fetch("/again", &sha1, "shared/libraries/again.jar");

    assert_eq!(output.status.code(), Some(0));
    let lines = json_lines(&output);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["event"]["data"]["level"], "warning");
    let logged = lines[0]["event"]["data"]["text"].as_str().unwrap();
    assert!(logged.contains("status 503. Try 2 of 5"), "{logged}");
    assert_eq!(lines[1], json!({ "result": null }));
    let stored = folder.join("shared/libraries/again.jar");
    assert_eq!(fs::read(stored).unwrap(), content);

    // A file with a wrong hash is refused, and nothing is left in its place.
    let mut other = content.clone();
    other[100_000] ^= 1;
    server.serve("/wrong", [Answer::file(other)]);
    let output = fetch("/wrong", &sha1, "shared/libraries/wrong.jar");

    assert_eq!(output.status.code(), Some(1));
    let lines = json_lines(&output);
    assert_eq!(lines.len(), 2);
    let logged = lines[0]["event"]["data"]["text"].as_str().unwrap();
    assert!(logged.contains("its SHA-1 is"), "{logged}");
    assert_eq!(lines[1]["error"]["code"], "wrongContent");
    // The message for the player names no server. The log line names the address.
    assert_eq!(
        lines[1]["error"]["message"],
        "A file from the download server is not the one MC Launcher expected, so it was not \
         kept. Try again later."
    );
    assert!(logged.contains(&server.url("/wrong")), "{logged}");
    let mut stored = names_in(&folder.join("shared/libraries"));
    stored.sort();
    assert_eq!(stored, ["again.jar", "right é ж.jar"]);
    assert_eq!(names_in(&unfinished), [] as [&str; 0]);

    // An interrupted download is finished on a second try. The server sends the first 80 000
    // bytes and then nothing, and the launcher is killed while it waits for the rest.
    server.serve("/cut", [Answer::file(content.clone()).stall_after(80_000)]);
    let url = server.url("/cut");
    let mut waiting = Command::new(env!("CARGO_BIN_EXE_mc-launcher-cli"))
        .args([
            data,
            "fetch",
            &url,
            &size,
            &sha1,
            "shared/libraries/cut.jar",
        ])
        .stdout(Stdio::null())
        .spawn()
        .expect("the binary starts");
    let part = unfinished.join(format!("{sha1}.part"));
    let began = Instant::now();
    while !fs::metadata(&part).is_ok_and(|part| part.len() == 80_000) {
        assert!(began.elapsed() < Duration::from_secs(60), "no part came");
        assert_eq!(waiting.try_wait().unwrap(), None, "it ended by itself");
        std::thread::sleep(Duration::from_millis(5));
    }
    waiting.kill().unwrap();
    waiting.wait().unwrap();
    assert!(!folder.join("shared/libraries/cut.jar").exists());

    server.serve("/cut", [Answer::file(content.clone())]);
    let output = fetch("/cut", &sha1, "shared/libraries/cut.jar");

    assert_eq!(output.status.code(), Some(0));
    let stored = folder.join("shared/libraries/cut.jar");
    assert_eq!(fs::read(stored).unwrap(), content);
    assert_eq!(names_in(&unfinished), [] as [&str; 0]);
    // The second try asked for the rest only.
    let asked = server.requests_for("/cut");
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].header("range"), None);
    assert_eq!(asked[1].header("range"), Some("bytes=80000-"));

    // An address with a user name and a password is refused without a request, and nothing of
    // the two is printed, however the address is written. In the third the @ is written as
    // its code. The three after it have a password with a ?, a # or a / in it. The last two
    // are read as an address of the server "alice": a password that begins like a port. That
    // number has five digits and is none that Windows gives the test server as its port, so it
    // cannot be found in the address of the test server by chance.
    server.serve("/secret", [Answer::file(content.clone())]);
    let before = server.requests().len();
    for written in [
        "://alice:s3c-ret9@",
        ":/alice:s3c-ret9@",
        "://alice:s3c-ret9%40",
        "://alice:s3c?ret9@",
        "://alice:s3c#ret9@",
        "://alice:s3c/ret9@",
        "://alice:12345?ret9@",
        "://alice:12345/ret9@",
    ] {
        let url = server.url("/secret?key=k3y").replacen("://", written, 1);
        let output = run(&[
            data,
            "fetch",
            &url,
            &size,
            &sha1,
            "shared/libraries/secret.jar",
        ]);

        assert_eq!(output.status.code(), Some(1), "{written}");
        let lines = json_lines(&output);
        assert_eq!(lines.len(), 2, "{written}");
        assert_eq!(lines[1]["error"]["code"], "invalidInput", "{written}");
        let printed = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        for secret in ["alice", "s3c", "12345", "ret9", "k3y"] {
            assert!(!printed.contains(secret), "{written}: {printed}");
        }
    }
    assert_eq!(server.requests().len(), before);
    assert!(!folder.join("shared/libraries/secret.jar").exists());
}

#[test]
fn a_fetched_file_cannot_leave_the_data_folder() {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    let outside = folder.path().join("outside.txt");

    let (address, sha1) = ("http://127.0.0.1:9/file", sha1_of(b"12345"));
    for file in ["../outside.txt", outside.to_str().unwrap(), ""] {
        // As a download by itself and as a task. Either way the refusal is the answer of a
        // command, so the log gets its detail and no task is started.
        for command in [&["fetch"][..], &["task", "fetch"]] {
            let mut args = vec![data.to_str().unwrap()];
            args.extend_from_slice(command);
            args.extend_from_slice(&[address, "5", &sha1, file]);
            let output = run(&args);

            assert_eq!(output.status.code(), Some(1), "{command:?} {file:?}");
            let lines = json_lines(&output);
            assert_eq!(lines.len(), 2, "{command:?} {file:?}: {lines:?}");
            let logged = lines[0]["event"]["data"]["text"].as_str().unwrap();
            assert!(
                logged.contains("is not a path below the data folder"),
                "{logged}"
            );
            assert_eq!(lines[1]["error"]["code"], "invalidInput");
        }
    }
    assert!(!outside.exists());
}

#[test]
fn g0_4_a_task_shows_progress_and_can_be_cancelled() {
    let temporary = tempfile::tempdir().unwrap();
    let folder = temporary.path().join("data");
    let data = folder.to_str().unwrap();
    let unfinished = folder.join("cache/downloads");
    let server = Server::start();
    let content: Vec<u8> = (0..200_000_u32)
        .map(|place| (place % 239) as u8 ^ (place / 239) as u8)
        .collect();
    let (size, sha1) = (content.len().to_string(), sha1_of(&content));
    let task_of = |line: &serde_json::Value| {
        (line["event"]["type"] == "task").then(|| line["event"]["data"].clone())
    };

    // A task that runs to its end says how far it is on the way, and what came of it.
    server.serve("/whole", [Answer::file(content.clone())]);
    let url = server.url("/whole");
    let output = run(&[
        data,
        "task",
        "fetch",
        &url,
        &size,
        &sha1,
        "shared/libraries/whole.jar",
    ]);

    assert_eq!(output.status.code(), Some(0));
    let lines = json_lines(&output);
    let states: Vec<_> = lines.iter().filter_map(task_of).collect();
    assert_eq!(states[0]["title"], "Fetch of shared/libraries/whole.jar");
    assert_eq!(states[0]["state"]["type"], "running");
    assert_eq!(states[0]["percent"], json!(null));
    assert_eq!(states[1]["stage"], "Downloading");
    let percents: Vec<u64> = states
        .iter()
        .filter_map(|task| task["percent"].as_u64())
        .collect();
    assert!(percents.is_sorted(), "{percents:?}");
    let last = states.last().unwrap();
    assert_eq!(last["state"]["type"], "finished");
    assert_eq!(last["stage"], "Downloaded and checked");
    assert_eq!(last["percent"], 100);
    assert_eq!(last["doneBytes"], 200_000);
    assert_eq!(last["totalBytes"], 200_000);
    assert_eq!(lines.last().unwrap(), &json!({ "result": last }));
    assert_eq!(
        fs::read(folder.join("shared/libraries/whole.jar")).unwrap(),
        content
    );

    // A task that is cancelled in the middle leaves no file behind. The server sends the first
    // 80 000 bytes and then nothing.
    server.serve("/slow", [Answer::file(content.clone()).stall_after(80_000)]);
    let url = server.url("/slow");
    let (mut waiting, printed) = follow(&[
        data,
        "task",
        "fetch",
        &url,
        &size,
        &sha1,
        "shared/libraries/slow.jar",
    ]);
    let next = || printed.recv_timeout(Duration::from_secs(60)).ok();

    let halfway = loop {
        let line = next().expect("the task gets to 80 000 bytes");
        if let Some(task) = task_of(&line)
            && task["doneBytes"] == 80_000
        {
            break task;
        }
    };
    assert_eq!(halfway["state"]["type"], "running");
    assert_eq!(halfway["stage"], "Downloading");
    assert_eq!(halfway["percent"], 40);
    assert_eq!(halfway["totalBytes"], 200_000);
    assert_eq!(names_in(&unfinished), [format!("{sha1}.part")]);

    // A line that says nothing, and one that is not even text, are passed over.
    let mut input = waiting.stdin.take().unwrap();
    input.write_all(b"stop\n\xff\xfe\xfd\ncancel\n").unwrap();
    drop(input);
    let rest: Vec<_> = std::iter::from_fn(next).collect();

    assert_eq!(waiting.wait().unwrap().code(), Some(1));
    let states: Vec<_> = rest
        .iter()
        .filter_map(task_of)
        .map(|task| task["state"]["type"].clone())
        .collect();
    assert_eq!(states, ["cancelling", "cancelled"]);
    let last = rest.iter().filter_map(task_of).next_back().unwrap();
    assert_eq!(last["doneBytes"], json!(null));
    assert_eq!(last["percent"], json!(null));
    assert_eq!(rest.last().unwrap()["error"]["code"], "cancelled");
    assert_eq!(names_in(&unfinished), [] as [&str; 0]);
    assert_eq!(names_in(&folder.join("shared/libraries")), ["whole.jar"]);
    assert_eq!(server.requests_for("/slow").len(), 1);

    // A task that fails stays and says what failed, and a second try goes on from what the first
    // one fetched. The server sends 30 000 of 100 000 bytes, cuts the connection, and answers
    // the request for the rest with 404.
    let half = content[..100_000].to_vec();
    let (size, sha1) = (half.len().to_string(), sha1_of(&half));
    server.serve(
        "/gone",
        [
            Answer::file(half.clone()).cut_after(30_000),
            Answer::status(404),
            Answer::file(half.clone()),
        ],
    );
    let url = server.url("/gone");
    let (mut waiting, printed) = follow(&[
        data,
        "task",
        "fetch",
        &url,
        &size,
        &sha1,
        "shared/libraries/gone.jar",
    ]);
    let next = || printed.recv_timeout(Duration::from_secs(60)).ok();

    let mut before = Vec::new();
    let failed = loop {
        let line = next().expect("the task fails");
        match task_of(&line) {
            Some(task) if task["state"]["type"] == "failed" => break task,
            _ => before.push(line),
        }
    };
    assert_eq!(
        failed["state"]["error"],
        json!({ "code": "unavailable", "message":
            "A file that MC Launcher needs is not available from the download server." })
    );
    assert_eq!(failed["stage"], "Downloading");
    assert_eq!(failed["percent"], 30);
    assert_eq!(failed["doneBytes"], 30_000);
    // The line of the log before it names the task and holds the detail.
    let logged = before.last().unwrap()["event"]["data"]["text"]
        .as_str()
        .expect("a line of the log comes before the end of the task");
    assert!(
        logged.starts_with("Task \"Fetch of shared/libraries/gone.jar\": Unavailable: "),
        "{logged}"
    );
    assert!(logged.contains("404"), "{logged}");
    assert_eq!(names_in(&unfinished), [format!("{sha1}.part")]);

    // The process waits for its input: a moment later it still runs.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(waiting.try_wait().unwrap(), None);
    assert!(printed.try_recv().is_err());

    let mut input = waiting.stdin.take().unwrap();
    input.write_all(b"retry\n").unwrap();
    drop(input);
    let rest: Vec<_> = std::iter::from_fn(next).collect();

    assert_eq!(waiting.wait().unwrap().code(), Some(0));
    let states: Vec<_> = rest.iter().filter_map(task_of).collect();
    assert_eq!(states[0]["id"], failed["id"]);
    assert_eq!(states[0]["state"]["type"], "running");
    assert_eq!(states[0]["percent"], json!(null));
    let last = states.last().unwrap();
    assert_eq!(last["state"]["type"], "finished");
    assert_eq!(last["doneBytes"], 100_000);
    assert_eq!(rest.last().unwrap(), &json!({ "result": last }));
    let asked = server.requests_for("/gone");
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[2].header("range"), Some("bytes=30000-"));
    assert_eq!(
        fs::read(folder.join("shared/libraries/gone.jar")).unwrap(),
        half
    );
    assert_eq!(names_in(&unfinished), [] as [&str; 0]);

    // A task that fails with nobody there to try it again ends the process with its error.
    server.serve("/never", [Answer::status(404)]);
    let url = server.url("/never");
    let output = run(&[
        data,
        "task",
        "fetch",
        &url,
        &size,
        &sha1,
        "shared/libraries/never.jar",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let lines = json_lines(&output);
    assert_eq!(lines.last().unwrap()["error"]["code"], "unavailable");
    assert!(!folder.join("shared/libraries/never.jar").exists());

    // A task whose address has an @ after its server fails before it asks anybody, and shows nothing
    // of the address: what looks like the server is a user name.
    let before = server.requests().len();
    let url = server
        .url("/secret")
        .replacen("://", "://alice:12345/ret9@", 1);
    let output = run(&[
        data,
        "task",
        "fetch",
        &url,
        &size,
        &sha1,
        "shared/libraries/never.jar",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let lines = json_lines(&output);
    let states: Vec<_> = lines.iter().filter_map(task_of).collect();
    assert_eq!(states.last().unwrap()["state"]["type"], "failed");
    assert_eq!(lines.last().unwrap()["error"]["code"], "invalidInput");
    let printed = String::from_utf8_lossy(&output.stdout);
    for secret in ["alice", "12345", "ret9"] {
        assert!(!printed.contains(secret), "{printed}");
    }
    assert_eq!(server.requests().len(), before);
}

/// Starts the binary with an input that the test can write to, and gives what it prints line by
/// line while it runs.
fn follow(args: &[&str]) -> (Child, mpsc::Receiver<serde_json::Value>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mc-launcher-cli"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let (sender, printed) = mpsc::channel();
    let output = BufReader::new(child.stdout.take().unwrap());
    std::thread::spawn(move || {
        for line in output.lines().map_while(|line| line.ok()) {
            let line: serde_json::Value = serde_json::from_str(&line).expect("lines are JSON");
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    (child, printed)
}

/// Every file below a folder, with its content as far as it is text.
fn files_below(folder: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_below(&path));
        } else {
            // The lock file cannot be read while it is held, and it is empty.
            let content = fs::read(&path).unwrap_or_default();
            files.push((
                path.display().to_string(),
                String::from_utf8_lossy(&content).into_owned(),
            ));
        }
    }
    files
}

/// Gold scenario G0-6.
#[test]
fn g0_6_no_secret_reaches_the_log() {
    let temporary = tempfile::tempdir().unwrap();
    // The home folder of a player, whose name must not get out either.
    let home = temporary.path().join("Zoë Müller");
    let folder = home.join("AppData/data");
    let data = folder.to_str().unwrap();
    let run_at_home = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mc-launcher-cli"))
            .args(args)
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("USERNAME", "zoem")
            .output()
            .expect("the binary starts")
    };
    let mark = "m4rkedS3cret";
    let drawn = "Zk3vQ9xLw2Rt7BnY5cHs8JdF1gMp4KaXe6UoT0iWq3VbN7yCz2SrE9hGj5DlP8mA";
    let in_base64 = "Zk3vQ9xLw2Rt7BnY5cHs/JdF1gMp4KaXe6UoT0iWq3Vb=";
    let mut printed = String::new();
    let mut take = |output: Output| {
        printed += &String::from_utf8_lossy(&output.stdout);
        printed += &String::from_utf8_lossy(&output.stderr);
        output
    };

    // Secrets in a report of the UI, by name and by shape.
    for text in [
        format!("access_token={mark}"),
        format!(r#"{{"refresh_token":"{mark}","password":"{mark} {mark}"}}"#),
        format!("game --username Zoe --accessToken {mark} --version 1.21.11"),
        format!("Authorization: XBL3.0 x=123;{mark}"),
        format!("Authorization: Bearer {mark}"),
        format!("http://127.0.0.1:5000/?code={mark}&state={mark}"),
        format!("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.{mark}"),
        format!("M.C541_BAY.0.U.-{mark}*x!y$"),
        format!("the server sent {drawn}"),
        format!(r#"{{"access_token":"abc\/{mark}\u002B{mark}"}}"#),
        format!("the key is {in_base64}"),
        format!(r#"access_token: Some("{mark}")"#),
        format!(r#"{{"Token":"{mark}","DisplayClaims":{{"xui":[{{"uhs":"1"}}]}}}}"#),
        format!(r#"{{"identityToken":"XBL3.0 x=1;{mark}"}}"#),
        format!("one\n2026-01-01T00:00:00Z ERROR forged token: {mark}"),
        format!("{} cannot be read", home.join("saves").display()),
    ] {
        assert_eq!(
            take(run_at_home(&[data, "report", &text])).status.code(),
            Some(0)
        );
    }
    // A download that fails, whose address holds a key, by itself and as a task.
    let server = Server::start();
    let url = server.url(&format!("/files/{drawn}/a.jar?key={mark}"));
    let (sha1, file) = (sha1_of(b"12345"), "shared/libraries/a.jar");
    for command in [&["fetch"][..], &["task", "fetch"]] {
        let mut args = vec![data];
        args.extend_from_slice(command);
        args.extend_from_slice(&[&url, "5", &sha1, file]);
        assert_eq!(take(run_at_home(&args)).status.code(), Some(1));
    }
    // A place outside the data folder, below the home folder.
    let outside = home.join("a.jar");
    let args = [data, "fetch", &url, "5", &sha1, outside.to_str().unwrap()];
    assert_eq!(take(run_at_home(&args)).status.code(), Some(1));

    let output = take(run_at_home(&[data, "diagnostics"]));

    assert_eq!(output.status.code(), Some(0));
    let lines = json_lines(&output);
    let diagnostics = lines[0]["result"].as_str().unwrap();
    assert!(
        diagnostics.starts_with(&format!("MC Launcher {}\n", env!("CARGO_PKG_VERSION"))),
        "{diagnostics}"
    );
    assert!(diagnostics.lines().nth(1).unwrap().starts_with("Windows ") || cfg!(not(windows)));
    // The errors are there, each on its line, without what was marked. Of the 16, two pairs are the same text
    // without it, and a text is there once. The log file has every one.
    assert_eq!(diagnostics.matches("Z UI: ").count(), 14, "{diagnostics}");
    assert!(
        diagnostics.contains("access_token=[removed]"),
        "{diagnostics}"
    );
    assert!(diagnostics.contains(r"one\n2026-01-01"), "{diagnostics}");

    let mut places = files_below(&folder);
    assert!(places.iter().any(|(path, content)| {
        path.ends_with("launcher.log")
            && content
                .lines()
                .filter(|line| line.split(' ').nth(1) == Some("ERROR"))
                .count()
                == 19
    }));
    places.push(("the output".to_owned(), printed));
    for (place, content) in places {
        for secret in [mark, drawn, in_base64, "Zoë", "Müller", "zoem"] {
            assert!(
                !content.contains(secret),
                "{secret} is in {place}: {content}"
            );
        }
    }
}
