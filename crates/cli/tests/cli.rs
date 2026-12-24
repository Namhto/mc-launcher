//! Runs the built binary the way a person or the end-to-end harness does.

use std::ffi::OsStr;
use std::process::{Command, Output};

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
    for args in [&[][..], &["unknown"], &["info", "extra"]] {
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
