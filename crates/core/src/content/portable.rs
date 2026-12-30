//! Which mods of an instance go into a preset. A preset names projects, so only what the launcher knows as one of
//! the source can be in it, and what those mods need is worked out again when the preset is applied.

use std::collections::HashSet;

use serde::Serialize;
use specta::Type;

use super::SourceId;
use super::add::{Adder, name_of, what_they_say};
use super::folder::ModFile;
use super::lock::{Entry, Reason};
use crate::error::Result;
use crate::signs::on_one_line;

/// What a player reads before the mods of an instance are saved as a preset. Each is a name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct Portable {
    /// The mods that go into the preset, in the order in which they came.
    pub mods: Vec<String>,
    /// Those of them that stay on the version that the player chose.
    pub pinned: Vec<String>,
    /// The files that the launcher does not know as a mod of the source.
    pub local: Vec<String>,
    /// The mods that are turned off.
    pub off: Vec<String>,
    /// Whether there are libraries that these mods need, which come again with them.
    pub libraries: bool,
    /// The libraries that came with a mod that is not in the preset.
    pub strays: Vec<String>,
}

/// A mod that the player chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub source: SourceId,
    pub project: String,
    /// The ID of its build, when the player chose that too.
    pub version: Option<String>,
}

impl Adder {
    /// What of the mods of an instance goes into a preset, and what does not. It asks nobody.
    pub async fn portable(&self, id: &str) -> Result<(Vec<Chosen>, Portable)> {
        let (lock, places, files) = self.see(id).await?;
        let says = what_they_say(&places, &files).await?;
        let mut chosen = Vec::new();
        let mut told = Portable::default();
        let mut there: Vec<(&Entry, &ModFile)> = Vec::new();
        for file in &files {
            match lock.mod_of(file) {
                Some(entry) => there.push((entry, file)),
                None => told.local.push(name_of(file, &lock, &says)),
            }
        }
        told.local.sort_by_cached_key(|name| name.to_lowercase());
        // The lockfile has them in the order in which they came. Of two files of one mod, the one that is on counts.
        let place = |entry: &Entry| lock.mods().position(|one| one == entry);
        there.sort_by_cached_key(|(entry, file)| (!lock.will_be_on(file), place(entry)));
        let mut seen = HashSet::new();
        there.retain(|(entry, _)| seen.insert((entry.source, entry.project.clone())));

        // The projects that go in, and the libraries of these with their own.
        let mut needed: HashSet<&str> = HashSet::new();
        let mut libraries = Vec::new();
        for (entry, file) in there {
            let name = on_one_line(&entry.name);
            // Whoever chose the version of a library wants that one.
            match &entry.reason {
                Reason::Dependency { id } if !entry.pinned => {
                    libraries.push((entry.project.as_str(), id.as_str(), name));
                }
                _ if !lock.will_be_on(file) => told.off.push(name),
                _ => {
                    needed.insert(&entry.project);
                    if entry.pinned {
                        told.pinned.push(name.clone());
                    }
                    told.mods.push(name);
                    chosen.push(Chosen {
                        source: entry.source,
                        project: entry.project.clone(),
                        version: entry.pinned.then(|| entry.version.clone()),
                    });
                }
            }
        }
        // A library can be needed by one that stands after it.
        loop {
            let before = libraries.len();
            libraries.retain(|(project, by, _)| {
                let is_needed = needed.contains(by);
                if is_needed {
                    needed.insert(project);
                }
                !is_needed
            });
            told.libraries |= libraries.len() < before;
            if libraries.len() == before {
                break;
            }
        }
        told.strays = libraries.into_iter().map(|(.., name)| name).collect();
        Ok((chosen, told))
    }
}

#[cfg(test)]
mod tests;
