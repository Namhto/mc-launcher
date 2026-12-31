//! The resource packs and the shader packs of an instance: what is in their folders, and how a file of the player gets
//! there. The game and Iris read a pack as it is, so nothing is ever unpacked.

pub mod add;
mod change;
pub mod copy;
pub mod find;
mod iris;
pub(crate) mod made_for;
pub mod online;
mod options;

use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use specta::Type;
use zip::ZipArchive;
use zip::result::ZipError;

use self::made_for::OtherVersion;
use super::about::{LARGEST, from_json, line_of, seen, shown};
use super::change::ModChange;
use super::lock::Lock;
use super::{Kind, Stage, picture};
use crate::busy::InstanceWork;
use crate::error::{Error, ErrorCode, Result};
use crate::instance;
use crate::meta::description::is_file_name;
use crate::meta::versions::Releases;
use crate::signs::without_colours;
use crate::text::say;

/// What the name of a pack ends in when it is one file. The game looks for small letters only.
const ENDING: &str = ".zip";

/// The file that makes a pack one, at its top, and its picture beside that.
const ABOUT: &str = "pack.mcmeta";
const PICTURE: &str = "pack.png";

/// The folder that makes a shader pack one, and the one that everything of a resource pack is in, also shaders.
const SHADERS: &str = "shaders";
const ASSETS: &str = "assets";

/// The kinds of packs that an instance has a folder for. The game reads resource packs, and Iris reads shader packs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PackKind {
    #[default]
    Resource,
    Shader,
}

impl PackKind {
    /// What the lockfile and a source call it.
    pub(crate) fn content(self) -> Kind {
        self.pick(Kind::ResourcePack, Kind::ShaderPack)
    }

    /// One thing for each kind.
    pub(crate) fn pick<T>(self, resource: T, shader: T) -> T {
        match self {
            Self::Resource => resource,
            Self::Shader => shader,
        }
    }

    pub(crate) fn is_resource(&self) -> bool {
        *self == Self::Resource
    }

    /// Packs come, get a newer build, and are changed by the player.
    pub(crate) fn adding(self) -> InstanceWork {
        self.pick(InstanceWork::Packs, InstanceWork::Shaders)
    }

    pub(crate) fn updating(self) -> InstanceWork {
        self.pick(InstanceWork::UpdatePacks, InstanceWork::UpdateShaders)
    }

    pub(crate) fn changing(self) -> InstanceWork {
        self.pick(InstanceWork::ChangePacks, InstanceWork::ChangeShaders)
    }
}

/// The kind of packs that this is, when an instance has a folder for it.
pub(crate) fn pack_kind(kind: Kind) -> Option<PackKind> {
    let mut kinds = [PackKind::Resource, PackKind::Shader].into_iter();
    kinds.find(|one| one.content() == kind)
}

/// A pack in the folder of an instance. A shader pack says nothing about itself and nothing about formats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InstancePack {
    /// The name of its file or of its folder.
    pub file: String,
    /// What the player calls it: the name of its project, or that of its file without the ending, as in the game.
    pub name: String,
    /// The name of its file for the player to read, without its colours and the signs that nobody can see.
    pub shown_file: String,
    /// The ID of its project. The launcher knows it for the packs that are in the lockfile.
    pub project: Option<String>,
    /// What the player reads for its version. It is empty without a project.
    pub version: String,
    /// How finished its build is, when somebody has said so.
    pub stage: Option<Stage>,
    /// What it says about itself, on one line. It can be empty.
    pub description: String,
    /// The formats that it is made for, when it says so.
    pub formats: Option<Formats>,
    /// What the player hears when it is made for other versions of the game than that of the instance.
    pub other_version: Option<OtherVersion>,
    /// Why the game may not use it.
    pub fault: Option<PackFault>,
    /// Changes when the file does.
    pub stamp: String,
    /// Whether the game uses it. It says so itself, in its own file, as Iris does for a shader pack.
    pub is_on: bool,
    /// What happens to it once the game has ended.
    pub waiting: Option<ModChange>,
}

/// What is wrong with a file that should be a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PackFault {
    /// It is a folder or a file of another kind.
    NoZip,
    /// The archive cannot be read.
    Damaged,
    /// A path in the archive leads out of the folder that it would be unpacked in.
    Unsafe,
    /// It has no `pack.mcmeta` at its top, or as a shader pack no folder `shaders`.
    NoPack,
    /// Its `pack.mcmeta` makes no sense to the launcher. The game reads some that the launcher does not.
    Unclear,
}

/// The formats that a pack is made for, from the first to the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Type)]
pub struct Formats {
    #[specta(type = String)]
    pub from: Format,
    #[specta(type = String)]
    pub to: Format,
}

impl Serialize for Formats {
    /// As a player reads them.
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let Self { from, to } = self;
        // From 88.1 to every 88 there is.
        let is_the_rest = from.major == to.major && from.minor > 0 && to.minor == ANY;
        let to = match is_the_rest {
            true => format!("{}.x", to.major),
            false => to.to_string(),
        };
        let mut both = serializer.serialize_struct("Formats", 2)?;
        both.serialize_field("from", &from.to_string())?;
        both.serialize_field("to", &to)?;
        both.end()
    }
}

/// A version of the format that packs have, such as 34 or 88.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Format {
    major: u32,
    /// The largest number stands for every one.
    minor: u32,
}

/// Every minor version of a format.
const ANY: u32 = u32::MAX;

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.minor {
            0 | ANY => write!(f, "{}", self.major),
            minor => write!(f, "{}.{minor}", self.major),
        }
    }
}

/// What is in `pack.mcmeta`. The words are of anybody, so each is looked at by itself.
#[derive(Deserialize)]
struct About {
    pack: Section,
}

#[derive(Deserialize)]
struct Section {
    #[serde(default)]
    description: Value,
    #[serde(default)]
    pack_format: Value,
    /// Between 1.20.2 and 1.21.8, beside the one above.
    #[serde(default)]
    supported_formats: Value,
    /// Since 1.21.9.
    #[serde(default)]
    min_format: Value,
    #[serde(default)]
    max_format: Value,
}

impl Section {
    fn formats(&self) -> Option<Formats> {
        let supported = &self.supported_formats;
        let either = |at: usize, name: &str| match supported {
            Value::Array(both) if both.len() == 2 => &both[at],
            Value::Object(both) => both.get(name).unwrap_or(&Value::Null),
            one => one,
        };
        let pairs = [
            (&self.min_format, &self.max_format),
            (either(0, "min_inclusive"), either(1, "max_inclusive")),
            (&self.pack_format, &self.pack_format),
        ];
        let mut said = pairs.into_iter().filter_map(|(from, to)| {
            let (from, to) = (format(from, 0)?, format(to, ANY)?);
            (from <= to).then_some(Formats { from, to })
        });
        said.next()
    }
}

/// A format, as a number or as a list of its two numbers. `minor` is the second one when only the first is given.
fn format(value: &Value, minor: u32) -> Option<Format> {
    let number = |value: &Value| value.as_u64().and_then(|number| u32::try_from(number).ok());
    let (major, minor) = match value.as_array().map(Vec::as_slice) {
        None => (number(value)?, minor),
        Some([major]) => (number(major)?, minor),
        Some([major, minor]) => (number(major)?, number(minor)?),
        Some(_) => return None,
    };
    Some(Format { major, minor })
}

/// The words of a text of the game, which can be made of several with colours of their own. Those that stand in the
/// language files of the game are not known here.
fn words_of(text: &Value, words: &mut String) {
    match text {
        Value::String(text) => words.push_str(text),
        Value::Array(parts) => parts.iter().for_each(|part| words_of(part, words)),
        Value::Object(part) => {
            for name in ["text", "fallback", "extra"] {
                words_of(part.get(name).unwrap_or(&Value::Null), words);
            }
        }
        _ => {}
    }
}

/// What the player reads of a file name, which can have the colours of the game in it.
fn name_of(file: &str) -> String {
    let name = file.strip_suffix(ENDING).unwrap_or(file);
    let plain = seen(&without_colours(name));
    if plain.is_empty() { seen(file) } else { plain }
}

/// The packs in a folder with the names of their files. A folder that is not there has none. It blocks.
fn in_folder(folder: &Path, kind: PackKind) -> io::Result<Vec<(String, PathBuf)>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut packs = Vec::new();
    for entry in entries {
        let entry = entry?;
        // The name goes to the UI and comes back, so it has to be a text.
        if let Ok(name) = entry.file_name().into_string()
            && is_pack(&entry.path(), &name, kind)
        {
            packs.push((name, entry.path()));
        }
    }
    Ok(packs)
}

/// Whether a text can be the name of the file of a pack that the launcher has put there.
pub(crate) fn is_pack_name(name: &str) -> bool {
    is_file_name(name) && name.len() > ENDING.len() && name.ends_with(ENDING)
}

/// Whether the game or Iris takes this for a pack, as far as that can be seen from outside.
fn is_pack(path: &Path, name: &str, kind: PackKind) -> bool {
    let is_folder = || kind.pick(path.join(ABOUT).is_file(), path.join(SHADERS).is_dir());
    name.ends_with(ENDING) && path.is_file() || is_folder()
}

/// How many packs are in a folder. One that cannot be read has none. It blocks.
pub(crate) fn count(folder: &Path, kind: PackKind) -> u32 {
    let packs = in_folder(folder, kind).unwrap_or_default();
    u32::try_from(packs.len()).unwrap_or(u32::MAX)
}

/// The packs of a kind in a folder with what the lockfile knows about them: those that are `on`, whose names stand there from
/// the one that wins to the last, and then the others in the order of their names. It opens each of them, and blocks.
pub(crate) fn packs_in(
    folder: &Path,
    kind: PackKind,
    lock: &Lock,
    on: &[String],
) -> Result<Vec<InstancePack>> {
    let packs = in_folder(folder, kind).map_err(|error| not_read(folder, kind, &error))?;
    let mut packs: Vec<InstancePack> = packs
        .into_iter()
        .map(|(file, path)| look(file, &path, kind, lock, on))
        .collect();
    packs.sort_by_cached_key(|pack| {
        // One shader pack alone is on, and has no place among the others.
        let mut on = on.iter().filter(|_| kind.is_resource());
        let place = on.position(|file| *file == pack.file).unwrap_or(usize::MAX);
        (place, pack.name.to_lowercase(), pack.file.clone())
    });
    Ok(packs)
}

/// The packs of an instance. Resource packs are compared with its version of the game. It blocks.
pub(crate) fn of_instance(
    root: &Path,
    id: &str,
    kind: PackKind,
    all: &Releases,
) -> Result<Vec<InstancePack>> {
    let mut packs = seen_in(root, id, kind)?;
    match kind {
        PackKind::Resource => made_for::compare_for(root, id, &mut packs, all),
        // It does not say what it is made for.
        PackKind::Shader => gives_way(&mut packs),
    }
    Ok(packs)
}

/// The packs of an instance without what comes from its version of the game. It blocks.
fn seen_in(root: &Path, id: &str, kind: PackKind) -> Result<Vec<InstancePack>> {
    // Without it the packs are there all the same. Whoever looks for updates says what is wrong with it.
    let lock = Lock::read(&instance::folder_of(root, id)?).unwrap_or_default();
    let folder = instance::packs_of(root, id, kind)?;
    let on = folder.parent();
    let on = on.map_or(Ok(Vec::new()), |game| change::packs_on(game, kind))?;
    packs_in(&folder, kind, &lock, &on)
}

/// The files of the packs of an instance that are there and are on once the game has ended, beginning with the one that
/// wins. When the file of the game cannot be read, none is. It blocks.
pub(crate) fn on_later(root: &Path, id: &str, kind: PackKind) -> Result<Vec<String>> {
    let lock = Lock::read(&instance::folder_of(root, id)?).unwrap_or_default();
    let folder = instance::packs_of(root, id, kind)?;
    let game = instance::game_of(root, id)?;
    // A name in the file of the game can be anything, also the address of another computer. So nobody looks for it.
    let there = in_folder(&folder, kind).map_err(|error| not_read(&folder, kind, &error))?;
    let is_there = |file: &String| there.iter().any(|(name, _)| name == file);
    let mut on = change::packs_on(&game, kind).unwrap_or_default();
    on.retain(is_there);
    let waits = |file: &str| lock.waits_for_pack(kind, file, &stamp_of(&folder.join(file)));
    let comes = lock.waiting_packs.iter();
    let comes = comes.filter(|one| one.kind == kind && is_there(&one.file));
    let comes = comes.filter(|one| waits(&one.file) == Some(ModChange::TurnOn));
    // The one that is done last wins.
    let mut later: Vec<String> = comes.rev().map(|one| one.file.clone()).collect();
    let is_new = !later.is_empty() && !kind.is_resource();
    let stays = on
        .into_iter()
        .filter(|file| !is_new && waits(file).is_none());
    let stays: Vec<String> = stays.filter(|file| !later.contains(file)).collect();
    later.extend(stays);
    Ok(later)
}

/// The shader pack that is on goes off when another one waits to be turned on, whoever has turned it on since.
fn gives_way(packs: &mut [InstancePack]) {
    let comes = |pack: &InstancePack| pack.waiting == Some(ModChange::TurnOn);
    if packs.iter().any(comes) {
        for pack in packs {
            if pack.is_on && pack.waiting.is_none() {
                pack.waiting = Some(ModChange::TurnOff);
            }
        }
    }
}

fn not_read(folder: &Path, kind: PackKind, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", folder.display());
    let message = kind.pick(say("packs.not-read"), say("shaders.not-read"));
    Error::new(ErrorCode::Storage, message, detail)
}

fn look(file: String, path: &Path, kind: PackKind, lock: &Lock, on: &[String]) -> InstancePack {
    let looked = match kind {
        PackKind::Resource => about(path).map(Some),
        PackKind::Shader => has_shaders(path).map(|()| None),
    };
    let (about, fault) = match looked {
        Ok(section) => (section, None),
        Err(fault) => (None, Some(fault)),
    };
    let mut words = String::new();
    if let Some(about) = &about {
        words_of(&about.description, &mut words);
    }
    // To read all of it would take too long here. Whoever looks for updates does that.
    let size = path.is_file().then(|| fs::metadata(path).ok()).flatten();
    let size = size.map(|about| about.len());
    let mut packs = lock.packs(kind);
    let entry = packs.find(|one| one.file_name() == file && Some(one.size) == size);
    let stamp = stamp_of(path);
    InstancePack {
        is_on: on.contains(&file),
        other_version: None,
        waiting: lock.waits_for_pack(kind, &file, &stamp),
        name: entry.map_or_else(|| name_of(&file), |entry| entry.name.clone()),
        shown_file: seen(&without_colours(&file)),
        project: entry.map(|entry| entry.project.clone()),
        version: entry
            .map(|entry| shown(&entry.version_name))
            .unwrap_or_default(),
        stage: entry.and_then(|entry| entry.stage),
        description: line_of(&without_colours(&words)),
        formats: about.and_then(|about| about.formats()),
        fault,
        stamp,
        file,
    }
}

/// What a pack says about itself, or why it says nothing.
fn about(path: &Path) -> std::result::Result<Section, PackFault> {
    let content = read(path, ABOUT, LARGEST)?;
    let about = from_json::<About>(content).map_err(|_| PackFault::Unclear)?;
    Ok(about.pack)
}

/// Whether Iris finds shaders in a pack. In an archive their folder can be inside of others, as Iris has it. Those of a
/// resource pack are for the game itself, and Iris cannot draw with them.
fn has_shaders(path: &Path) -> std::result::Result<(), PackFault> {
    // Only a folder with them is taken for a pack.
    if path.is_dir() {
        return Ok(());
    }
    let archive = open(path)?;
    let has_some = archive.file_names_raw().any(|name| {
        let mut folders: Vec<&[u8]> = name.split(|sign| *sign == b'/').collect();
        folders.pop();
        folders.contains(&SHADERS.as_bytes()) && !folders.contains(&ASSETS.as_bytes())
    });
    match has_some {
        true => Ok(()),
        false => Err(PackFault::NoPack),
    }
}

/// The picture of a resource pack, which can be anything that has the size of one.
pub(crate) fn picture_of(folder: &Path, file: &str) -> Option<Vec<u8>> {
    let path = folder.join(file);
    let is_name = Path::new(file).file_name().is_some_and(|name| name == file);
    let is_one = is_name && is_pack(&path, file, PackKind::Resource);
    // One byte more shows that it is too large.
    let most = picture::LARGEST as u64 + 1;
    is_one.then(|| read(&path, PICTURE, most).ok()).flatten()
}

/// Reads a file at the top of a pack, up to so many bytes.
fn read(path: &Path, name: &str, most: u64) -> std::result::Result<Vec<u8>, PackFault> {
    let mut content = Vec::new();
    let read = if path.is_dir() {
        let file = File::open(path.join(name)).map_err(|_| PackFault::NoPack)?;
        file.take(most).read_to_end(&mut content)
    } else {
        let mut archive = open(path)?;
        let entry = archive.by_name(name).map_err(|error| match error {
            ZipError::FileNotFound => PackFault::NoPack,
            _ => PackFault::Damaged,
        })?;
        entry.take(most).read_to_end(&mut content)
    };
    read.map(|_| content).map_err(|_| PackFault::Damaged)
}

fn open(path: &Path) -> std::result::Result<ZipArchive<BufReader<File>>, PackFault> {
    let file = File::open(path).map_err(|_| PackFault::Damaged)?;
    ZipArchive::new(BufReader::new(file)).map_err(|_| PackFault::Damaged)
}

/// Another text for another content, without reading all of it: a pack can have hundreds of megabytes.
fn stamp_of(path: &Path) -> String {
    let about = |path: &Path| {
        let about = fs::metadata(path).ok()?;
        let since = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!("{}-{}", since.as_millis(), about.len()))
    };
    // A folder has the time of its own entries, and not that of a new picture.
    let picture = path.is_dir().then(|| about(&path.join(PICTURE))).flatten();
    [about(path), picture]
        .map(Option::unwrap_or_default)
        .concat()
}

#[cfg(test)]
pub(crate) mod tests;
