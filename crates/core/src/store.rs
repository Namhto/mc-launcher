//! The data folder: its layout, who may use it, and how its JSON files are read and written.

pub(crate) mod aside;
mod folder;
mod json;

use std::path::Path;

use crate::error::{Error, ErrorCode, Result};
use crate::text::say;

pub use folder::DataFolder;
#[cfg(test)]
pub(crate) use json::tests::hold;
pub use json::{Document, read, set_aside, write};
pub(crate) use json::{
    allow_to_replace, damaged, in_use, not_saved, patiently, replace, unreadable,
};

/// Does work that waits for the disk, for the system or for a lock on a thread where that holds up nobody. This is
/// the one place that does so, for what becomes of a mistake in the launcher: whoever waits gets an answer. Tauri gives
/// the page none when a command panics. The words of a panic can hold a piece of what the program was reading,
/// which may be a token, so the error does not have them.
#[expect(clippy::disallowed_methods, reason = "everybody else comes by here")]
pub(crate) async fn apart<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(|_| {
        let detail = "work on a thread of its own panicked";
        Error::new(ErrorCode::Internal, say("task.broken"), detail)
    })
}

/// Work with a file blocks, so it runs where that holds up nobody. `path` is the file or the folder that
/// the work is about.
pub(crate) async fn on_the_disk<T: Send + 'static>(
    path: &Path,
    work: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T> {
    let path = path.to_owned();
    apart(move || work(&path)).await?
}

#[cfg(all(test, unix))]
pub(crate) fn link_to(folder: &std::path::Path, link: &std::path::Path) {
    std::os::unix::fs::symlink(folder, link).unwrap();
}

/// A junction, which everybody may make. A symbolic link needs a right that few users have.
#[cfg(all(test, windows))]
pub(crate) fn link_to(folder: &std::path::Path, link: &std::path::Path) {
    // With the separator of Windows alone: what follows another one is an option to it.
    let link: std::path::PathBuf = link.components().collect();
    let mut mklink = std::process::Command::new("cmd");
    mklink.args(["/c", "mklink", "/J"]).arg(&link).arg(folder);
    assert!(mklink.output().unwrap().status.success());
    assert!(link.is_dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn work_that_panics_ends_with_an_error_that_does_not_have_its_words() {
        let read = |_: &Path| -> Result<()> { panic!("token=abc") };

        let error = on_the_disk(Path::new("a file"), read).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Internal);
        assert!(!error.to_string().contains("token"), "{error}");
        assert_eq!(apart(|| 3).await.unwrap(), 3);
    }
}
