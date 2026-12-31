//! Packs of another instance. The player picks some of them and their files are copied, so nothing that happens to the
//! one instance later changes the other. What the lockfile of the other one says does not come along, because an
//! instance can come from somebody else. The next look for updates asks Modrinth what the new files are.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

use serde::Serialize;
use specta::Type;

use super::made_for::{self, OtherVersion, PackAge};
use super::online::{Hashes, Packer};
use super::{InstancePack, PackFault, PackKind, in_folder, name_of, not_read, seen_in};
use crate::content::Build;
use crate::content::about::shown;
use crate::content::version::Version;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::meta::versions::Releases;
use crate::text::fill;

/// How long the player waits for what Modrinth says of the packs. They can be picked without it.
const PATIENCE: Duration = Duration::from_secs(4);

/// The packs of another instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PacksElsewhere {
    pub packs: Vec<InstancePack>,
    /// The names of the files of those that this instance has already.
    pub there: Vec<String>,
}

/// The packs of the instance `from`, compared with the version of the game of `id`, which would get them. It blocks.
pub(crate) fn of_another(
    root: &Path,
    id: &str,
    kind: PackKind,
    from: &str,
    all: &Releases,
) -> Result<Vec<InstancePack>> {
    // One that is gone has no packs, and is not empty either.
    instance::one(root, from)?;
    let mut packs = seen_in(root, from, kind)?;
    let folder = instance::packs_of(root, from, kind)?;
    for pack in &mut packs {
        // Only files are copied, as when the player adds one.
        if folder.join(&pack.file).is_dir() {
            pack.fault = Some(PackFault::NoZip);
        }
    }
    // The first shader pack that comes is the one in use, so it is the one that is in use there.
    packs.sort_by_key(|pack| !pack.is_on);
    if kind.is_resource() {
        made_for::compare_for(root, id, &mut packs, all);
    }
    Ok(packs)
}

/// Where these packs of an instance are, by the names of their files. It blocks.
pub(crate) fn paths_of(
    root: &Path,
    from: &str,
    kind: PackKind,
    files: &[String],
) -> Result<Vec<PathBuf>> {
    let folder = instance::packs_of(root, from, kind)?;
    let there = in_folder(&folder, kind).map_err(|error| not_read(&folder, kind, &error))?;
    let name = instance::one(root, from)?.name;
    let paths = files.iter().map(|file| {
        // The names come from outside, so each has to be one of those that are there.
        let one = there.iter().find(|(name, _)| name == file);
        one.map(|(_, path)| path.clone()).ok_or_else(|| {
            let message = fill("packs.gone-elsewhere", &[("name", &name), ("file", file)]);
            Error::new(ErrorCode::InvalidInput, message, file)
        })
    });
    paths.collect()
}

/// Which of these packs of the instance `from` are in the instance `id` already: as the same project, or as the same
/// file, which nobody has to know. It blocks.
pub(crate) fn there_already(
    root: &Path,
    id: &str,
    kind: PackKind,
    from: &str,
    packs: &[InstancePack],
    hashes: &Hashes,
) -> Result<Vec<String>> {
    let here = seen_in(root, id, kind)?;
    let projects: HashSet<&String> = here
        .iter()
        .filter_map(|pack| pack.project.as_ref())
        .collect();
    let (ours, theirs) = (
        instance::packs_of(root, id, kind)?,
        instance::packs_of(root, from, kind)?,
    );
    // A pack can have hundreds of megabytes, so it is read only when there is no other way, and only once.
    let is_same = |one: &Path, other: &Path| -> io::Result<bool> {
        let is_as_long = fs::metadata(one)?.len() == fs::metadata(other)?.len();
        Ok(is_as_long && hashes.of(one)? == hashes.of(other)?)
    };
    let is_there = |pack: &&InstancePack| {
        let is_the_file = |one: &InstancePack| {
            is_same(&theirs.join(&pack.file), &ours.join(&one.file)).unwrap_or(false)
        };
        let project = pack.project.as_ref();
        project.is_some_and(|project| projects.contains(project)) || here.iter().any(is_the_file)
    };
    Ok(packs
        .iter()
        .filter(is_there)
        .map(|pack| pack.file.clone())
        .collect())
}

impl Packer {
    /// Says of the packs of another instance which projects they are, and of a shader pack, which does not say it
    /// itself, for which versions of the game Modrinth has it. Without an answer they are as they were.
    pub async fn compare(&self, id: &str, from: &str, packs: &mut [InstancePack], all: &Releases) {
        let look = async {
            let game = self.game(id).await?;
            Ok::<_, Error>((game, self.builds_by_file(from).await?))
        };
        let why = match tokio::time::timeout(PATIENCE, look).await {
            Ok(Ok((game, builds))) => {
                for pack in packs {
                    let build = builds.get(&pack.file);
                    // What only adds to a pack is not the pack.
                    let project = build.filter(|build| build.is_main);
                    let project = project.map(|build| build.project.clone());
                    // The lockfile there can come from somebody else, so what it says of another project is not said.
                    if pack.project != project {
                        pack.name = name_of(&pack.file);
                        pack.version.clear();
                        pack.stage = None;
                    }
                    pack.project = project;
                    // A resource pack says itself what it is made for.
                    if !self.kind.is_resource() {
                        pack.other_version = build.and_then(|build| other(build, &game, all));
                    }
                }
                return;
            }
            Ok(Err(error)) => error.to_string(),
            Err(_) => "no answer in time".to_owned(),
        };
        let line = format!("nobody says what the packs of {from:?} are: {why}");
        self.out.log(LogLevel::Warning, line);
    }
}

/// What the player hears about a build that is not for this version of the game. It names the version that is nearest.
fn other(build: &Build, game: &str, all: &Releases) -> Option<OtherVersion> {
    if build.games.is_empty() || build.games.iter().any(|one| one == game) {
        return None;
    }
    let now = Version::read(game)?;
    let games = build.games.iter();
    let games = games.filter_map(|one| Some((Version::read(one)?, one)));
    let (older, newer): (Vec<_>, Vec<_>) = games.partition(|(one, _)| *one < now);
    let older = older.into_iter().max_by(|one, other| one.0.cmp(&other.0));
    let older = older.map(|(_, one)| match made_for::is_far_behind(one, game, all) {
        true => (PackAge::TooOld, one),
        false => (PackAge::Older, one),
    });
    let newer = newer.into_iter().min_by(|one, other| one.0.cmp(&other.0));
    let (age, nearest) = older.or_else(|| newer.map(|(_, one)| (PackAge::Newer, one)))?;
    Some(OtherVersion {
        age,
        game: Some(shown(nearest)),
    })
}

#[cfg(test)]
mod tests;
