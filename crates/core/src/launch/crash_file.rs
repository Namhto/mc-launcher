//! What Java writes when it crashes itself, as with a broken graphics driver. The file has the whole command
//! line in it, so the token too, and players send it to whoever helps them. So Java writes it to a place of
//! the launcher, and only what the filter leaves of it stays.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::Outlet;
use crate::event::LogLevel;

/// As Java writes it, in the folder of the instance. It is there until the launcher has seen to it.
pub(crate) const RAW: &str = "java-crash.raw";

/// The same without secrets, from the last crash.
pub(crate) const FILE: &str = "java-crash.log";

/// The option that tells Java the place. In it `%p` would be the number of the process.
pub(super) fn option(raw: &Path) -> String {
    format!("-XX:ErrorFile={}", raw.display()).replace('%', "%%")
}

pub(super) fn place(instance: &Path) -> PathBuf {
    instance.join(RAW)
}

/// Takes the secrets out of what a game of the instance in this folder has left, if it crashed.
pub(super) fn see_to(folder: &Path, out: &Outlet) {
    let raw = place(folder);
    let kept = match fs::read(&raw) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        read => read.and_then(|bytes| {
            let text = out.clean(&String::from_utf8_lossy(&bytes));
            fs::write(folder.join(FILE), text)
        }),
    };
    let line = match kept {
        Ok(()) => format!("launch: Java has crashed, see {FILE} of the instance"),
        Err(error) => format!("launch: what Java wrote as it crashed is lost: {error}"),
    };
    out.log(LogLevel::Warning, line);
    // With the token in it, it does not stay, whatever became of the rest.
    if let Err(error) = fs::remove_file(&raw) {
        out.log(
            LogLevel::Error,
            format!("launch: {RAW} is still there: {error}"),
        );
    }
}
