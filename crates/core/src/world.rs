//! The worlds in the folder `saves` of an instance. Each is a folder of its own, and `level.dat` in it says what the
//! player knows it by. Its place is the same before and from version 26.1 on, which moved most of the rest.

pub mod backup;
mod level;
pub(crate) mod risk;

use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use specta::Type;

use crate::error::{Error, ErrorCode, Result};
use crate::install;
use crate::instance::Instance;
use crate::meta::versions::Releases;
use crate::signs::on_one_line;
use crate::text::{fill, say};
use level::Level;

const LEVEL: &str = "level.dat";
/// The one before, which the game keeps while it writes and offers when the other is of no use.
const LEVEL_BEFORE: &str = "level.dat_old";
/// The picture that the game takes of the world.
const PICTURE: &str = "icon.png";

/// The first version whose worlds say which version saved them.
const FIRST_TO_SAY: &str = "1.9";

/// The end of the year 9999. No calendar of the UI goes much further.
const LAST_MOMENT: i64 = 253_402_300_799;

/// One world of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// The name of its folder, which no other world of the instance has.
    pub folder: String,
    /// That name for the player to read.
    pub shown_folder: String,
    /// The name that the game shows, or that of the folder when nobody can read the other.
    pub name: String,
    pub mode: Option<WorldMode>,
    /// In seconds since 1970.
    pub last_played: Option<i64>,
    /// How many bytes its files have.
    pub size: u64,
    /// The version that it was saved in, when that is another one than the instance has.
    pub saved_in: Option<SavedIn>,
    pub fault: Option<WorldFault>,
    /// Another text for another picture. Without a picture there is none.
    pub picture: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WorldMode {
    Survival,
    Creative,
    Adventure,
    Spectator,
    Hardcore,
}

/// Another version than that of the instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SavedIn {
    /// Its name, which worlds from before 1.9 do not have.
    pub version: Option<String>,
    /// Nothing while the launcher does not know which of the two came first.
    pub age: Option<WorldAge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WorldAge {
    Newer,
    Older,
}

/// Why nobody knows more about a world than its folder says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WorldFault {
    /// Its `level.dat` is not there or makes no sense.
    Damaged,
    /// The system does not let the launcher read it.
    Closed,
}

/// The version of the game that would open the worlds.
pub(crate) struct Opener<'a> {
    pub game: &'a str,
    /// The number that it writes into its worlds, when it is known.
    pub data_version: Option<i64>,
    pub releases: &'a Releases,
}

/// How many worlds are in a folder. Without the folder there are none.
pub(crate) fn count(saves: &Path) -> u32 {
    u32::try_from(folders(saves).count()).unwrap_or(u32::MAX)
}

/// What the worlds of a folder are called, in the order of the alphabet. It blocks.
pub(crate) fn names(saves: &Path) -> Vec<String> {
    let mut names: Vec<String> = folders(saves)
        .map(|(path, folder)| name_of(&path, &folder))
        .collect();
    names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    names
}

/// What the player knows a world by.
pub(crate) fn name_of(world: &Path, folder: &str) -> String {
    let name = level::read(&world.join(LEVEL)).0.name;
    name.unwrap_or_else(|| shown(folder))
}

/// The worlds of a folder, the one played last first. It reads the size of every file in them, and blocks.
pub(crate) fn list(saves: &Path, opener: &Opener) -> Result<Vec<World>> {
    // One that is not there yet has no worlds, and of one that cannot be read nobody knows.
    if let Err(error) = fs::read_dir(saves)
        && error.kind() != ErrorKind::NotFound
    {
        let detail = format!("{}: {error}", saves.display());
        return Err(Error::new(
            ErrorCode::Storage,
            say("worlds.not-read"),
            detail,
        ));
    }
    let mut worlds: Vec<World> = folders(saves)
        .map(|(path, folder)| look(&path, folder, opener))
        .collect();
    worlds.sort_by_cached_key(|world| {
        let name = world.name.to_lowercase();
        (Reverse(world.last_played), name, world.folder.clone())
    });
    Ok(worlds)
}

/// The world with this folder, whose name comes from outside. Nothing when there is none.
pub(crate) fn place_of(saves: &Path, folder: &str) -> Option<PathBuf> {
    let is_name = Path::new(folder)
        .file_name()
        .is_some_and(|name| name == folder);
    let path = saves.join(folder);
    (is_name && is_world(&path)).then_some(path)
}

/// The world with this folder, or why the player does not get it.
pub(crate) fn one(saves: &Path, folder: &str) -> Result<PathBuf> {
    place_of(saves, folder).ok_or_else(|| {
        let detail = format!("no world {folder:?} in {}", saves.display());
        Error::new(
            ErrorCode::InvalidInput,
            fill("worlds.gone", &[("name", &shown(folder))]),
            detail,
        )
    })
}

/// The picture of a world, up to so many bytes.
pub(crate) fn picture_of(world: &Path, most: u64) -> Option<Vec<u8>> {
    let mut picture = Vec::new();
    let file = File::open(world.join(PICTURE)).ok()?;
    file.take(most).read_to_end(&mut picture).ok()?;
    Some(picture)
}

/// The folders that are worlds, each with its name.
fn folders(saves: &Path) -> impl Iterator<Item = (PathBuf, String)> {
    let entries = fs::read_dir(saves).into_iter().flatten().flatten();
    entries
        .filter(|entry| is_world(&entry.path()))
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (entry.path(), name)
        })
}

/// The game lists a folder with one of the two.
fn is_world(folder: &Path) -> bool {
    [LEVEL, LEVEL_BEFORE]
        .iter()
        .any(|name| folder.join(name).is_file())
}

fn look(path: &Path, folder: String, opener: &Opener) -> World {
    let (level, done) = level::read(&path.join(LEVEL));
    let fault = done.err().map(|error| match error.kind() {
        // Of the first two, one is what the packer says of a wrong content, and the other what the reader says.
        ErrorKind::InvalidInput
        | ErrorKind::InvalidData
        | ErrorKind::UnexpectedEof
        | ErrorKind::NotFound => WorldFault::Damaged,
        _ => WorldFault::Closed,
    });
    World {
        mode: mode_of(&level),
        last_played: level
            .last_played
            .map(|at| at / 1000)
            .filter(|at| (1..=LAST_MOMENT).contains(at)),
        size: size_of(path),
        // What was not read cannot say that there is no version.
        saved_in: opener.compare(&level).filter(|_| fault.is_none()),
        fault,
        picture: stamp_of(&path.join(PICTURE)),
        name: level.name.unwrap_or_else(|| shown(&folder)),
        shown_folder: shown(&folder),
        folder,
    }
}

fn mode_of(level: &Level) -> Option<WorldMode> {
    match level.mode? {
        // The game calls it a mode of its own, whatever the other number says.
        _ if level.is_hardcore => Some(WorldMode::Hardcore),
        0 => Some(WorldMode::Survival),
        1 => Some(WorldMode::Creative),
        2 => Some(WorldMode::Adventure),
        3 => Some(WorldMode::Spectator),
        _ => None,
    }
}

impl<'a> Opener<'a> {
    /// The game of an instance, as far as it is there. It blocks.
    pub fn of(root: &Path, instance: &'a Instance, releases: &'a Releases) -> Self {
        let game = &instance.game.version;
        let client = install::place_of_the_client(root, game);
        Self {
            game,
            data_version: client.and_then(|client| install::client::data_version(&client)),
            releases,
        }
    }

    /// The version that saved a world, when it is another one.
    fn compare(&self, level: &Level) -> Option<SavedIn> {
        let numbers = level.data_version.map(i64::from).zip(self.data_version);
        let version = level.version.clone();
        let is_same = match numbers {
            Some((saved, now)) => saved == now,
            None => version.as_deref() == Some(self.game),
        };
        if is_same {
            return None;
        }
        let age = match numbers {
            Some((saved, now)) if saved > now => Some(WorldAge::Newer),
            Some(_) => Some(WorldAge::Older),
            None => self.by_date(version.as_deref()),
        };
        // Between two versions that do not say what they are there is nothing to tell.
        (version.is_some() || age.is_some()).then_some(SavedIn { version, age })
    }

    fn by_date(&self, saved: Option<&str>) -> Option<WorldAge> {
        let came_out = |version| self.releases.came_out(version);
        match saved {
            Some(saved) if came_out(saved)? > came_out(self.game)? => Some(WorldAge::Newer),
            Some(_) => Some(WorldAge::Older),
            // It is from before the first that says it, and so may the game be. One whose client has a number is not.
            None => (self.data_version.is_some()
                || came_out(self.game)? >= came_out(FIRST_TO_SAY)?)
            .then_some(WorldAge::Older),
        }
    }
}

/// The name of a folder in the place of that of the world. It can come from a stranger as well.
fn shown(folder: &str) -> String {
    let shown = on_one_line(folder);
    if shown.is_empty() {
        folder.to_owned()
    } else {
        shown
    }
}

/// How many bytes the files of a folder have. What a link leads to is not in it.
fn size_of(folder: &Path) -> u64 {
    let mut size = 0;
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(about) if about.is_dir() => folders.push(entry.path()),
                Ok(about) if about.is_file() => size += about.len(),
                _ => {}
            }
        }
    }
    size
}

fn stamp_of(picture: &Path) -> Option<String> {
    let about = fs::metadata(picture).ok()?;
    let since = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{}-{}", since.as_millis(), about.len()))
}

#[cfg(test)]
pub(crate) mod tests;
