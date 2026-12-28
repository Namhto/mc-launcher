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
