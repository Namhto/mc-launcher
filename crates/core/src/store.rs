//! The data folder: its layout, who may use it, and how its JSON files are read and written.

mod folder;
mod json;

pub use folder::DataFolder;
pub(crate) use json::patiently;
pub use json::{Document, read, set_aside, write};
