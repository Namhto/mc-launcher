//! What is in a folder and in the folders below it, for whoever takes all of it somewhere else.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Something in a folder, with its place below it.
pub(crate) struct Part {
    pub path: PathBuf,
    /// The bytes of a file. A folder has none.
    pub file: Option<u64>,
}

/// What is in a folder.
#[derive(Default)]
pub(crate) struct Parts {
    /// A folder comes before what is in it.
    pub all: Vec<Part>,
    /// How many links lead somewhere else. Whoever took the same links would share what is behind them with the
    /// folder, and what one does there would happen to the other.
    pub links: usize,
}

impl Parts {
    /// Everything in a folder but these places below it. With an error comes the folder that could not be read.
    pub fn of(folder: &Path, left_out: &[PathBuf]) -> Result<Self, (PathBuf, io::Error)> {
        let mut parts = Self::default();
        parts.look(folder, Path::new(""), left_out)?;
        Ok(parts)
    }

    /// The bytes of all files.
    pub fn size(&self) -> u64 {
        self.all.iter().filter_map(|part| part.file).sum()
    }

    fn look(
        &mut self,
        from: &Path,
        below: &Path,
        left_out: &[PathBuf],
    ) -> Result<(), (PathBuf, io::Error)> {
        let folder = from.join(below);
        let unreadable = |error| (folder.clone(), error);
        for entry in fs::read_dir(&folder).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            let path = below.join(entry.file_name());
            if left_out.iter().any(|out| is_same(&path, out)) {
                continue;
            }
            // It speaks of the entry itself, so a link is a link here, and a junction of Windows is one too.
            let about = entry.metadata().map_err(unreadable)?;
            if about.is_symlink() {
                self.links += 1;
                continue;
            }
            self.all.push(Part {
                path: path.clone(),
                file: about.is_file().then_some(about.len()),
            });
            if about.is_dir() {
                self.look(from, &path, left_out)?;
            }
        }
        Ok(())
    }
}

/// Whether two paths lead to the same place. To Windows, "Saves" and "saves" are one folder.
fn is_same(one: &Path, other: &Path) -> bool {
    one == other || cfg!(windows) && one.as_os_str().eq_ignore_ascii_case(other)
}
