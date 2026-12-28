//! Which updates did not go together with the other mods of an instance. The Mods tab says so, and does not offer
//! them as if nobody had tried.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, PoisonError};

use super::Build;
use super::folder::ModFile;

/// It is in memory only: after a start of the launcher they are tried once more.
#[derive(Debug, Default)]
pub(crate) struct LeftOut(Mutex<HashMap<String, Left>>);

#[derive(Debug)]
struct Left {
    /// The mods that were there then, by their SHA-512, and whether they were on. With others it may work.
    beside: BTreeSet<(String, bool)>,
    /// The IDs of the builds that were left out, by their projects.
    builds: BTreeMap<String, String>,
}

fn as_they_are(files: &[ModFile]) -> BTreeSet<(String, bool)> {
    let files = files.iter();
    files
        .map(|file| (file.sha512.clone(), file.is_on))
        .collect()
}

impl LeftOut {
    /// Keeps what was left out of an update of an instance, whose mods are these now.
    pub fn put(&self, id: &str, files: &[ModFile], builds: BTreeMap<String, String>) {
        if builds.is_empty() {
            return;
        }
        let beside = as_they_are(files);
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match all.get_mut(id).filter(|left| left.beside == beside) {
            Some(left) => left.builds.extend(builds),
            None => drop(all.insert(id.to_owned(), Left { beside, builds })),
        }
    }

    /// The projects among these builds that were left out with the mods as they are.
    pub fn among(
        &self,
        id: &str,
        files: &[ModFile],
        newer: &BTreeMap<String, Build>,
    ) -> Vec<String> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let left = all.get(id);
        let Some(left) = left.filter(|left| left.beside == as_they_are(files)) else {
            return Vec::new();
        };
        let is_left =
            |(project, build): &(&String, &Build)| left.builds.get(*project) == Some(&build.id);
        newer
            .iter()
            .filter(is_left)
            .map(|(project, _)| project.clone())
            .collect()
    }
}
