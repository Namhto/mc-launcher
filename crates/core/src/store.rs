//! The data folder: its layout, who may use it, and how its JSON files are read and written.

mod folder;
mod json;

pub use folder::DataFolder;
#[cfg(test)]
pub(crate) use json::tests::hold;
pub use json::{Document, read, set_aside, write};
pub(crate) use json::{damaged, not_saved, patiently, replace, unreadable};
