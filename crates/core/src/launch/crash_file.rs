//! What Java writes when it crashes itself, as with a broken graphics driver. The file has the whole command
//! line in it, so the token too, and players send it to whoever helps them. So Java writes it to a place of
//! the launcher, and only what the filter leaves of it stays.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, io};

use crate::Outlet;
use crate::event::LogLevel;
use crate::instance::GAME;
use crate::store::{in_use, patiently};

/// As Java writes it, in the folder of the instance. It is there until the launcher has seen to it.
pub(crate) const RAW: &str = "java-crash.raw";

/// The same without secrets, from the last crash.
pub(crate) const FILE: &str = "java-crash.log";

/// How long it tries at least, while another program holds a file. All files of a game share this time, because the
/// launcher reports the end of the game after it.
const PATIENCE: Duration = Duration::from_secs(3);

/// The option that tells Java the place. In it `%p` would be the number of the process.
pub(super) fn option(raw: &Path) -> String {
    format!("-XX:ErrorFile={}", raw.display()).replace('%', "%%")
}

pub(super) fn place(instance: &Path) -> PathBuf {
    instance.join(RAW)
}

/// Takes the secrets out of what a game of the instance in this folder has left, if it crashed. `process` is
/// the number that its process had. A virus scanner likes to look at new files, so it is patient.
pub(super) fn see_to(folder: &Path, process: Option<u32>, out: &Outlet) {
    // Java goes on to these when it cannot write to the place it was given, as below a folder whose name has
    // letters that it does not know.
    let elsewhere = process.map(|number| self::elsewhere(folder, number));
    let until = Instant::now() + PATIENCE;
    without_a_link(&place(folder), out);
    see_to_one(folder, &place(folder), until, out);
    for file in elsewhere
        .into_iter()
        .flatten()
        .filter(|file| !is_something_else(file))
    {
        match persistently(until, || fs::read(&file)) {
            // Another program can have had the number.
            Ok(bytes) if !String::from_utf8_lossy(&bytes).contains(RAW) => {}
            Ok(_) => see_to_one(folder, &file, until, out),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                let line = format!("launch: {} cannot be read: {error}", file.display());
                out.log(LogLevel::Error, line);
            }
        }
    }
}

pub(super) fn elsewhere(folder: &Path, process: u32) -> [PathBuf; 2] {
    [folder.join(GAME), std::env::temp_dir()]
        .map(|place| place.join(format!("hs_err_pid{process}.log")))
}

/// Another program can hold a new file for longer than usual, as a virus scanner on a busy computer. The launcher waits
/// longer for this one than for others, because of the token in it.
fn persistently<T>(until: Instant, action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    loop {
        match patiently(&action) {
            Err(error) if in_use(&error) && Instant::now() < until => {}
            done => return done,
        }
    }
}

/// Java would write through a link in its place, to wherever the link leads. Its target stays as it is.
fn without_a_link(raw: &Path, out: &Outlet) {
    if fs::symlink_metadata(raw).is_ok_and(|about| about.is_symlink()) {
        // Windows takes a link to a folder for a folder.
        let gone = fs::remove_file(raw).or_else(|_| fs::remove_dir(raw));
        let line = format!(
            "launch: {} was a link and is removed: {gone:?}",
            raw.display()
        );
        out.log(LogLevel::Warning, line);
    }
}

/// Whether a folder or a link has the name. Java writes neither, but an instance can come from somebody else. To wait
/// for a folder would hold up each start of the launcher, and a link could lead to a file of the player.
fn is_something_else(file: &Path) -> bool {
    fs::symlink_metadata(file).is_ok_and(|about| !about.is_file())
}

fn see_to_one(folder: &Path, raw: &Path, until: Instant, out: &Outlet) {
    if is_something_else(raw) {
        return;
    }
    let kept = match persistently(until, || fs::read(raw)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        read => read.and_then(|bytes| {
            let text = without_the_user(&out.clean(&String::from_utf8_lossy(&bytes)));
            persistently(until, || fs::write(folder.join(FILE), &text))
        }),
    };
    let line = match kept {
        Ok(()) => format!("launch: Java has crashed, see {FILE} of the instance"),
        Err(error) => format!("launch: what Java wrote as it crashed is lost: {error}"),
    };
    out.log(LogLevel::Warning, line);
    // With the token in it, it does not stay, whatever became of the rest.
    if let Err(error) = persistently(until, || fs::remove_file(raw)) {
        let line = format!("launch: {} is still there: {error}", raw.display());
        out.log(LogLevel::Error, line);
    }
}

/// Java lists the variables of the system, one on each line. The filter knows the name of the user in a path
/// only.
fn without_the_user(text: &str) -> String {
    let line = |line: &str| match line.split_once('=') {
        Some((name @ ("USERNAME" | "USER" | "LOGNAME"), _)) => format!("{name}=<user>"),
        _ => line.trim_end_matches('\r').to_owned(),
    };
    text.split('\n').map(line).collect::<Vec<_>>().join("\n")
}
