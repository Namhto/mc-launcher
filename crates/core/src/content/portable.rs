//! Which mods of an instance go into a preset. A preset names projects, so only what the launcher knows as one of
//! the source can be in it, and what those mods need is worked out again when the preset is applied.

use std::collections::HashSet;

use serde::Serialize;
use specta::Type;

use super::SourceId;
use super::add::{Adder, name_of, what_they_say};
use super::lock::Reason;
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
    /// Whether there are libraries, which come again with the mods that need them.
    pub libraries: bool,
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
        for file in files.iter().filter(|file| lock.mod_of(file).is_none()) {
            told.local.push(name_of(file, &lock, &says));
        }
        told.local.sort_by_cached_key(|name| name.to_lowercase());
        let mut seen = HashSet::new();
        // The lockfile has them in the order in which they came, and the folder says which are there.
        for one in lock.mods() {
            let mut of_it = files.iter().filter(|file| file.sha512 == one.sha512);
            let is_on = of_it.clone().any(|file| lock.will_be_on(file));
            if of_it.next().is_none() || !seen.insert((one.source, one.project.clone())) {
                continue;
            }
            let name = on_one_line(&one.name);
            if matches!(one.reason, Reason::Dependency { .. }) {
                told.libraries = true;
            } else if !is_on {
                told.off.push(name);
            } else {
                if one.pinned {
                    told.pinned.push(name.clone());
                }
                chosen.push(Chosen {
                    source: one.source,
                    project: one.project.clone(),
                    version: one.pinned.then(|| one.version.clone()),
                });
                told.mods.push(name);
            }
        }
        Ok((chosen, told))
    }
}

#[cfg(test)]
mod tests;
