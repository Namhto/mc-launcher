//! Runs the built binary the way a person or the end-to-end harness does.

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::json;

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
