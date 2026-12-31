//! Packs of another instance. The player picks some of them and their files are copied, so nothing that happens to the
//! one instance later changes the other.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::made_for::{self, OtherVersion, PackAge};
use super::online::Packer;
use super::{InstancePack, PackFault, PackKind, file_of, in_folder, not_read, seen_in};
use crate::content::Build;
use crate::content::about::shown;
use crate::content::lock::{Entry, Lock};
use crate::content::version::Version;
use crate::error::Result;
use crate::event::LogLevel;
use crate::instance;
use crate::meta::versions::Releases;
use crate::net::sha512_of;

/// How long the player waits for what Modrinth says of the packs. They can be picked without it.
const PATIENCE: Duration = Duration::from_secs(4);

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
    let paths = files.iter().map(|file| file_of(&there, kind, file));
    paths.collect()
}

/// Writes down what the other instance knows about the files that came from it, so that they have their names at once
/// and get updates. A project that is there already keeps its own file. It blocks.
pub(crate) fn take_over(
    root: &Path,
    id: &str,
    kind: PackKind,
    from: &str,
    files: &[String],
) -> Result<()> {
    let known = Lock::read(&instance::folder_of(root, from)?)?;
    let folder = instance::packs_of(root, id, kind)?;
    let mut entries = Vec::new();
    for file in files {
        let size = fs::metadata(folder.join(file)).map_or(0, |about| about.len());
        let mut packs = known.packs(kind).filter(|one| one.size == size).peekable();
        // A pack can have hundreds of megabytes.
        if packs.peek().is_none() {
            continue;
        }
        let Ok(sha512) = sha512_of(&folder.join(file)) else {
            continue;
        };
        if let Some(entry) = packs.find(|one| one.sha512 == sha512) {
            let mut entry = entry.clone();
            entry.is_called(file);
            entries.push(entry);
        }
    }
    let is_there = |file: &str| folder.join(file).is_file();
    Lock::change_packs(&instance::folder_of(root, id)?, |lock| {
        for entry in entries {
            let is_it = |one: &Entry| one.project == entry.project && is_there(one.file_name());
            if !lock.packs(kind).any(is_it) {
                lock.put(entry);
            }
        }
    })
}

impl Packer {
    /// Says of the packs of another instance for which versions of the game Modrinth has them. A shader pack does not
    /// say it itself. Without an answer they are as they were.
    pub async fn compare(&self, id: &str, from: &str, packs: &mut [InstancePack], all: &Releases) {
        let look = async {
            let game = self.game(id).await?;
            Ok::<_, crate::error::Error>((game, self.builds_by_file(from).await?))
        };
        let why = match tokio::time::timeout(PATIENCE, look).await {
            Ok(Ok((game, builds))) => {
                for pack in packs {
                    let build = builds.get(&pack.file);
                    pack.other_version = build.and_then(|build| other(build, &game, all));
                }
                return;
            }
            Ok(Err(error)) => error.to_string(),
            Err(_) => "no answer in time".to_owned(),
        };
        let line = format!("nobody says what the packs of {from:?} are made for: {why}");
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
    if let Some((_, old)) = older {
        let is_far = made_for::is_far_behind(old, game, all);
        return Some(OtherVersion {
            age: if is_far {
                PackAge::TooOld
            } else {
                PackAge::Older
            },
            game: Some(shown(old)),
        });
    }
    let newer = newer.into_iter().min_by(|one, other| one.0.cmp(&other.0))?;
    Some(OtherVersion {
        age: PackAge::Newer,
        game: Some(shown(newer.1)),
    })
}

#[cfg(test)]
mod tests;
