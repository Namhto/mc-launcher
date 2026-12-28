//! The data folder: its layout, who may use it, and how its JSON files are read and written.

pub(crate) mod aside;
mod folder;
mod json;

use std::path::Path;

use crate::error::Result;

pub use folder::DataFolder;
#[cfg(test)]
pub(crate) use json::tests::hold;
pub use json::{Document, read, set_aside, write};
pub(crate) use json::{
    allow_to_replace, damaged, in_use, not_saved, patiently, replace, unreadable,
};

/// Work with a file blocks, so it runs where that holds up nobody. `path` is the file or the folder that
/// the work is about.
pub(crate) async fn on_the_disk<T: Send + 'static>(
    path: &Path,
    work: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T> {
    let path = path.to_owned();
    match tokio::task::spawn_blocking(move || work(&path)).await {
        Ok(done) => done,
        Err(ended) => std::panic::resume_unwind(ended.into_panic()),
    }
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
