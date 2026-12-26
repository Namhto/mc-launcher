//! The data folder: its layout, who may use it, and how its JSON files are read and written.

mod folder;
mod json;

pub use folder::DataFolder;
pub use json::{Document, read, set_aside, write};
pub(crate) use json::{damaged, not_saved, patiently, replace, unreadable};
