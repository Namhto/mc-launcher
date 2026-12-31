//! What is made aside: a folder of its own in the cache, in which something is put together until all of it is
//! there. Then it goes to its place, so nobody ever sees the half of it.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use super::patiently;

/// Where instances are copied, inside the data folder.
pub(crate) const COPIES: &str = "cache/copies";

/// Where mods wait until all that belong together have come.
pub(crate) const MODS: &str = "cache/mods";

/// Where resource packs are copied before they go into an instance.
pub(crate) const PACKS: &str = "cache/packs";

/// Where the worlds are put together that come out of a backup, and where the backups are packed.
pub(crate) const WORLDS: &str = "cache/worlds";

/// A folder that something is made in. What is still there at the end is only a part of it, and goes.
pub(crate) struct Aside(PathBuf);

impl Aside {
    /// A folder that nobody else has, in one of those above. It is not there yet.
    pub fn new(root: &Path, place: &str) -> Self {
        Self(root.join(place).join(format!("{:016x}", fastrand::u64(..))))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = patiently(|| fs::remove_dir_all(&self.0));
        }
    }
}

/// Removes what a launcher that was ended in the middle of its work left behind. That can be thousands of
/// files, so nobody waits for it. What begins meanwhile is not among what is removed.
pub(crate) fn tidy_up(root: &Path) -> Option<JoinHandle<()>> {
    let left: Vec<PathBuf> = [COPIES, MODS, PACKS, WORLDS]
        .iter()
        .flat_map(|place| left_in(&root.join(place)))
        .collect();
    (!left.is_empty()).then(|| {
        thread::spawn(move || {
            for half in left {
                let _ = fs::remove_dir_all(half);
            }
        })
    })
}

fn left_in(place: &Path) -> Vec<PathBuf> {
    // Behind a link is the folder of somebody else.
    let is_link = fs::symlink_metadata(place).is_ok_and(|about| about.is_symlink());
    let entries = (!is_link).then(|| fs::read_dir(place).ok()).flatten();
    let entries = entries.into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}
