//! Which mods and packs of an instance go into a preset. A preset names projects, so only what the launcher knows as one of
//! the source can be in it, and what those mods need is worked out again when the preset is applied.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::add::{Adder, name_of, what_they_say};
use super::folder::ModFile;
use super::lock::{Entry, Reason};
use super::packs::PackKind;
use super::packs::online::Packer;
use super::{Kind, SourceId};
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
    /// The packs, first the resource packs and then the shader packs. The player decides whether they come along.
    pub packs: Vec<PortablePacks>,
}

/// What of an instance the player saves as a preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PresetOf {
    Mods,
    Packs,
    ModsAndPacks,
}

/// The packs of one kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PortablePacks {
    pub kind: PackKind,
    /// Those that can go into the preset, beginning with the one that wins or that is in use.
    pub known: Vec<String>,
    /// The files that the launcher does not know as a pack of the source.
    pub local: Vec<String>,
    /// The resource packs that are turned off.
    pub off: Vec<String>,
}

/// A mod or a pack that the player chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub kind: Kind,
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
                        kind: Kind::Mod,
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

impl Packer {
    /// What of the packs of an instance goes into a preset, and what does not: the resource packs that are on, and all
    /// shader packs, because only one of those is on at a time. It asks nobody.
    pub async fn portable(&self, id: &str) -> Result<(Vec<Chosen>, PortablePacks)> {
        let kind = self.kind;
        let mut chosen = Vec::new();
        let mut told = PortablePacks {
            kind,
            known: Vec::new(),
            local: Vec::new(),
            off: Vec::new(),
        };
        let mut seen = HashSet::new();
        let (packs, off) = self.in_order(id).await?;
        for (file, entry) in packs {
            let Some(entry) = entry else {
                told.local.push(on_one_line(&file));
                continue;
            };
            if seen.insert(entry.project.clone()) {
                told.known.push(on_one_line(&entry.name));
                chosen.push(Chosen {
                    kind: kind.content(),
                    source: entry.source,
                    project: entry.project,
                    version: None,
                });
            }
        }
        for (file, entry) in off {
            match entry {
                // Another file of it is on.
                Some(entry) if seen.contains(&entry.project) => {}
                Some(entry) => told.off.push(on_one_line(&entry.name)),
                None => told.off.push(on_one_line(&file)),
            }
        }
        Ok((chosen, told))
    }
}

#[cfg(test)]
mod tests;
