//! `content.lock.json`: what is in an instance, exactly, and why: what the launcher has put there, and what the
//! player has put there and a source knows. With it the same files
//! can be had again, and nothing that the player chose is taken for a library that nobody needs any more.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::change::ModChange;
use super::folder::{self, ENDING, ModFile};
use super::packs::{PackKind, is_pack_name};
use super::{Build, BuildFile, Kind, SourceId, Stage};
use crate::error::{ErrorCode, Result};
use crate::meta::description::is_file_name;
use crate::signs::on_one_line;
use crate::store::{self, Document};

/// The file, in the folder of the instance.
pub(crate) const FILE: &str = "content.lock.json";

/// Where the files from before an update are, in the folder of the instance.
pub(crate) const KEPT: &str = "history";

/// The folders of the mods and of the packs, as the file names them: seen from the folder of the game.
const MODS: &str = "mods/";
const PACKS: &str = "resourcepacks/";
const SHADERS: &str = "shaderpacks/";

/// Whoever has it writes the file. Work with mods and work with packs go on side by side, and each keeps what the other
/// has written.
static ONE_WRITER: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Lock {
    pub content: Vec<Entry>,
    /// What the player can go back from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_update: Option<Update>,
    /// What the player has done with mods while the game ran. It is done once the game has ended.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<Waiting>,
    /// The same for resource packs and shader packs, in the order in which it is done.
    #[serde(
        default,
        rename = "waitingPacks",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub waiting_packs: Vec<WaitingPack>,
    /// What this launcher does not know. It stays as it is.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// A change to a mod that waits for the end of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Waiting {
    /// The name of the file as it is now, in the folder of the mods.
    pub file: String,
    /// In small letters. Another file with the same name is left alone.
    pub sha512: String,
    pub change: ModChange,
}

/// A change to a pack that waits for the end of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WaitingPack {
    /// It says so when it is no resource pack.
    #[serde(default, skip_serializing_if = "PackKind::is_resource")]
    pub kind: PackKind,
    /// The name of its file or of its folder.
    pub file: String,
    /// What the file was like then. Another one with the same name is left alone. A pack can have hundreds of
    /// megabytes, so this is not made of all that is in it.
    pub stamp: String,
    pub change: ModChange,
}

/// One file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub kind: Kind,
    pub source: SourceId,
    pub project: String,
    /// The ID of the build.
    pub version: String,
    /// The name of the project, for the player.
    pub name: String,
    pub version_name: String,
    /// How finished the build is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    /// Its place in the folder of the game: `resourcepacks/Fancy.zip`, or `mods/sodium.jar`, which is the one that a mod
    /// has while it is on.
    pub file: String,
    pub size: u64,
    /// In small letters.
    pub sha512: String,
    pub reason: Reason,
    /// Whether a mod is on. The game itself knows which packs are, so a pack always says so.
    pub enabled: bool,
    /// The player has chosen this version, so no update takes its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// The last update of mods, whose files are kept until the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Update {
    /// In seconds since 1970.
    pub at: i64,
    /// The name of the folder in [`KEPT`] that has the files from before.
    pub folder: String,
    pub mods: Vec<Updated>,
    /// The SHA-512 of the mods that came because an updated one needs them, as long as nothing else has come.
    pub brought: Vec<String>,
    /// Those of them that count as the player's own from the start, because the player has agreed to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<String>,
    /// The SHA-512 of the mods that were off and that an updated one needs, as they are now.
    #[serde(default)]
    pub turned_on: Vec<String>,
    /// The files that were turned off, because a build that fits took their place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gave_way: Vec<GaveWay>,
    /// The player has chosen a version, which can be an older one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chosen: bool,
    /// The entries of the mods that went away. Their files are kept as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Entry>,
    /// It was a preset that was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<FromPreset>,
}

/// What applying a preset has changed beside the files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FromPreset {
    pub id: String,
    /// What it was called then.
    pub name: String,
    /// The presets that the instance had before, in the order in which they were applied.
    #[serde(default)]
    pub before: Vec<String>,
    /// The projects that were there as libraries and count as mods of the preset since then, each with the project
    /// that needed it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub adopted: BTreeMap<String, String>,
    /// The projects that were there and that no update changes since then, because the preset names their build.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub held: BTreeSet<String>,
    /// The version of the mod loader that the instance got for the mods of the preset, when it had none before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_loader: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Updated {
    /// The entry from before. Its file is kept under the name that this says.
    pub before: Entry,
    /// The SHA-512 of the file that came for it.
    pub now: String,
}

/// A file that was turned off for another build of the same mod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct GaveWay {
    /// The name of the file while it was on. It is compared only, and never a place.
    pub file: String,
    pub sha512: String,
    /// Its entry from before, when the lockfile had it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Entry>,
}

/// Why a file is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Reason {
    /// The player wanted it.
    User,
    /// The mod of this project needs it. When several do, it is the first.
    Dependency { id: String },
    /// This preset has it.
    Preset { id: String },
}

impl Document for Lock {
    const SCHEMA: u32 = 1;
}

impl Lock {
    /// The file of an instance. One without it has nothing from the launcher yet. It blocks.
    pub fn read(instance: &Path) -> Result<Self> {
        let path = instance.join(FILE);
        let mut lock: Self = store::read(&path)?.unwrap_or_default();
        // An instance can come from somebody else, and these names become files.
        if let Some(wrong) = lock.content.iter().find(|one| !one.is_safe()) {
            let reason = format!("{:?} is no place or hash of a file", wrong.file);
            return Err(store::damaged(&path, reason));
        }
        if lock
            .last_update
            .as_ref()
            .is_some_and(|last| !last.is_safe())
        {
            return Err(store::damaged(&path, "the last update names no file"));
        }
        if let Some(wrong) = lock.waiting.iter().find(|one| !one.is_safe()) {
            let reason = format!("{:?} is no name of a mod", wrong.file);
            return Err(store::damaged(&path, reason));
        }
        if let Some(wrong) = lock.waiting_packs.iter().find(|one| !one.is_safe()) {
            let reason = format!("{:?} is no name of a pack", wrong.file);
            return Err(store::damaged(&path, reason));
        }
        let mut before = Vec::new();
        if let Some(last) = &mut lock.last_update {
            before.extend(last.mods.iter_mut().map(|one| &mut one.before));
            before.extend(&mut last.removed);
            before.extend(
                last.gave_way
                    .iter_mut()
                    .filter_map(|one| one.before.as_mut()),
            );
            if let Some(preset) = &mut last.preset {
                preset.name = on_one_line(&preset.name);
            }
        }
        for entry in lock.content.iter_mut().chain(before) {
            entry.name = on_one_line(&entry.name);
        }
        Ok(lock)
    }

    /// Writes what whoever works with the mods knows. The packs stay as they are in the file, because some can have come
    /// meanwhile. A damaged file is put aside, so nothing of it is lost, and one of a later launcher stays. It blocks.
    pub fn write(&self, instance: &Path) -> Result<()> {
        let _alone = ONE_WRITER.lock().unwrap_or_else(PoisonError::into_inner);
        let path = instance.join(FILE);
        let before = match Self::read(instance) {
            Err(error) if error.code == ErrorCode::DamagedFile => {
                store::set_aside(&path)?;
                Self::default()
            }
            before => before?,
        };
        let packs = before
            .content
            .into_iter()
            .filter(|one| one.kind != Kind::Mod);
        let content = self.mods().cloned().chain(packs).collect();
        let now = Self {
            content,
            waiting_packs: before.waiting_packs,
            ..self.clone()
        };
        store::write(&path, &now)
    }

    /// Changes what is known about the packs of an instance, and leaves the rest. A damaged file is put aside
    /// as above. It blocks.
    pub fn change_packs(instance: &Path, change: impl FnOnce(&mut Self)) -> Result<()> {
        let _alone = ONE_WRITER.lock().unwrap_or_else(PoisonError::into_inner);
        let path = instance.join(FILE);
        let (mut lock, is_damaged) = match Self::read(instance) {
            Err(error) if error.code == ErrorCode::DamagedFile => (Self::default(), true),
            before => (before?, false),
        };
        let before = lock.clone();
        change(&mut lock);
        if lock == before {
            return Ok(());
        }
        if is_damaged {
            store::set_aside(&path)?;
        }
        store::write(&path, &lock)
    }

    pub fn packs(&self, kind: PackKind) -> impl Iterator<Item = &Entry> {
        let content = self.content.iter();
        content.filter(move |one| one.kind == kind.content())
    }

    pub fn mods(&self) -> impl Iterator<Item = &Entry> {
        self.content.iter().filter(|one| one.kind == Kind::Mod)
    }

    pub fn packs_mut(&mut self, kind: PackKind) -> impl Iterator<Item = &mut Entry> {
        let content = self.content.iter_mut();
        content.filter(move |one| one.kind == kind.content())
    }

    /// These are all the packs of a kind, in the place of those that were there `before`. When they are others by now,
    /// somebody has changed them meanwhile, and they stay as they are.
    pub fn has_packs(&mut self, kind: PackKind, before: &[Entry], packs: Vec<Entry>) {
        if !self.packs(kind).eq(before) {
            return;
        }
        self.content.retain(|one| one.kind != kind.content());
        self.content.extend(packs);
    }

    /// The entry of a file that is there. One that was replaced by hand has none.
    pub fn mod_of(&self, file: &ModFile) -> Option<&Entry> {
        self.mods().find(|entry| entry.sha512 == file.sha512)
    }

    /// What waits for a file until the game has ended.
    pub fn waits_for(&self, file: &ModFile) -> Option<ModChange> {
        let name = file.name_now();
        let mut waiting = self.waiting.iter();
        let one = waiting.find(|one| one.file == name && one.sha512 == file.sha512);
        one.map(|one| one.change)
    }

    /// The same for a pack.
    pub fn waits_for_pack(&self, kind: PackKind, file: &str, stamp: &str) -> Option<ModChange> {
        let mut waiting = self.waiting_packs.iter();
        let one = waiting.find(|one| one.is(kind, file) && one.stamp == stamp);
        one.map(|one| one.change)
    }

    /// Whether the loader reads a file at the next start of the game.
    pub fn will_be_on(&self, file: &ModFile) -> bool {
        match self.waits_for(file) {
            Some(change) => change == ModChange::TurnOn,
            None => file.is_on,
        }
    }

    /// Whether a loader would read a file now or later, as far as anybody can say. The lockfile can come from somebody
    /// else and say two things of a file. It makes this true, and never false for one that is on.
    pub fn may_load(&self, file: &ModFile) -> bool {
        let is_to_be_on =
            |one: &Waiting| one.sha512 == file.sha512 && one.change == ModChange::TurnOn;
        file.is_on || self.waiting.iter().any(is_to_be_on)
    }

    /// Takes over the name of a file and whether it is on. A player can rename it by hand. A name that would
    /// make the lockfile a damaged one is not taken over.
    pub fn is_as(&mut self, file: &ModFile) {
        let mut content = self.content.iter_mut();
        let entry = content.find(|one| one.kind == Kind::Mod && one.sha512 == file.sha512);
        if let Some(entry) = entry {
            if is_mod_name(&file.name) {
                entry.file = format!("{MODS}{}", file.name);
            }
            entry.enabled = file.is_on;
        }
    }

    /// The same for all files that are there. Of two copies the one counts that is on.
    pub fn are_as(&mut self, files: &[ModFile]) {
        let (on, off): (Vec<_>, Vec<_>) = files.iter().partition(|file| file.is_on);
        for file in off.into_iter().chain(on) {
            self.is_as(file);
        }
    }

    pub fn of_mut(&mut self, kind: Kind, project: &str) -> Option<&mut Entry> {
        let mut content = self.content.iter_mut();
        content.find(|one| one.kind == kind && one.project == project)
    }

    /// Why a mod is there. Without an entry, whoever put it there by hand wanted it. The entry can be that of another
    /// file, when this one has given way before.
    pub fn reason_of(&self, project: &str) -> Reason {
        let mut mods = self.mods();
        let entry = mods.find(|entry| entry.project == project);
        entry.map_or(Reason::User, |entry| entry.reason.clone())
    }

    /// Takes the place of the entry of the same project, or comes last. A file with a name that would make the
    /// lockfile a damaged one gets no entry, and is like one that the player has put there.
    pub fn put(&mut self, entry: Entry) {
        if !entry.is_safe() {
            return;
        }
        match self.of_mut(entry.kind, &entry.project) {
            Some(before) => *before = entry,
            None => self.content.push(entry),
        }
    }
}

impl Waiting {
    /// Nothing for a name that would make the lockfile a damaged one.
    pub fn of(file: &ModFile, change: ModChange) -> Option<Self> {
        let one = Self {
            file: file.name_now(),
            sha512: file.sha512.clone(),
            change,
        };
        one.is_safe().then_some(one)
    }

    fn is_safe(&self) -> bool {
        let name = folder::mod_name(Path::new(&self.file));
        is_file_name(&self.file) && name.is_some_and(|(name, _)| is_mod_name(&name))
    }
}

impl WaitingPack {
    /// Nothing for a name that would make the lockfile a damaged one.
    pub fn of(kind: PackKind, file: &str, stamp: String, change: ModChange) -> Option<Self> {
        let one = Self {
            kind,
            file: file.to_owned(),
            stamp,
            change,
        };
        one.is_safe().then_some(one)
    }

    pub fn is(&self, kind: PackKind, file: &str) -> bool {
        self.kind == kind && self.file == file
    }

    /// It can be a folder as well.
    fn is_safe(&self) -> bool {
        is_file_name(&self.file)
    }
}

impl Update {
    /// Where its files are, for the folder of the instance.
    pub fn place(&self, instance: &Path) -> PathBuf {
        instance.join(KEPT).join(&self.folder)
    }

    fn is_safe(&self) -> bool {
        let is_plain = |sign: u8| sign.is_ascii_alphanumeric();
        !self.folder.is_empty()
            && self.folder.bytes().all(is_plain)
            && is_file_name(&self.folder)
            && self.mods.iter().all(|one| one.before.is_safe())
            && self.removed.iter().all(Entry::is_safe)
            && self
                .gave_way
                .iter()
                .filter_map(|one| one.before.as_ref())
                .all(Entry::is_safe)
    }
}

impl Entry {
    /// A mod from a build. `file` is the name of its file while it is on.
    pub fn of_mod(build: &Build, name: &str, file: &str, reason: Reason) -> Self {
        Self::of(Kind::Mod, build, name, format!("{MODS}{file}"), reason)
    }

    /// A pack from a build, with the name that its file has in the instance.
    pub fn of_pack(kind: PackKind, build: &Build, name: &str, file: &str) -> Self {
        let place = format!("{}{file}", folder_of(kind.content()));
        Self::of(kind.content(), build, name, place, Reason::User)
    }

    fn of(kind: Kind, build: &Build, name: &str, file: String, reason: Reason) -> Self {
        Self {
            kind,
            source: SourceId::Modrinth,
            project: build.project.clone(),
            version: build.id.clone(),
            name: name.to_owned(),
            version_name: build.version.clone(),
            stage: Some(build.stage),
            file,
            size: build.file.size,
            sha512: build.file.sha512.clone(),
            reason,
            enabled: true,
            pinned: false,
            rest: Map::new(),
        }
    }

    /// The name of the file as it is now.
    pub fn name_now(&self) -> String {
        folder::file_name(self.file_name(), self.enabled)
    }

    /// The name of the file, for a mod the one that it has while it is on.
    pub fn file_name(&self) -> &str {
        let folder = folder_of(self.kind);
        self.file.strip_prefix(folder).unwrap_or(&self.file)
    }

    /// Notes another name of the file of a pack, unless it would make the lockfile a damaged one.
    pub fn is_called(&mut self, name: &str) {
        if is_pack_name(name) {
            self.file = format!("{}{name}", folder_of(self.kind));
        }
    }

    /// What is known of its build without asking the source, which may not have it any more.
    pub fn as_build(&self) -> Build {
        Build {
            id: self.version.clone(),
            project: self.project.clone(),
            version: self.version_name.clone(),
            stage: Stage::Release,
            published: 0,
            games: Vec::new(),
            file: BuildFile {
                name: self.file_name().to_owned(),
                address: String::new(),
                size: self.size,
                sha1: String::new(),
                sha512: self.sha512.clone(),
            },
            is_main: true,
            needs: Vec::new(),
        }
    }

    fn is_safe(&self) -> bool {
        let is_hash = self.sha512.len() == 128
            && self
                .sha512
                .bytes()
                .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'));
        let name = self.file.strip_prefix(folder_of(self.kind));
        let is_place = match self.kind {
            Kind::Mod => name.is_some_and(is_mod_name),
            Kind::ResourcePack | Kind::ShaderPack => name.is_some_and(is_pack_name),
            // Nothing does anything with those yet.
            _ => true,
        };
        is_hash && is_place
    }
}

/// Where the files of a kind are.
fn folder_of(kind: Kind) -> &'static str {
    match kind {
        Kind::ResourcePack => PACKS,
        Kind::ShaderPack => SHADERS,
        _ => MODS,
    }
}

/// Whether a text can be the name of the file of a mod that is on.
pub(crate) fn is_mod_name(name: &str) -> bool {
    is_file_name(name) && name.to_lowercase().ends_with(ENDING)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;

    /// An entry as `data-model.md` shows it.
    fn sodium() -> Value {
        json!({
            "kind": "mod", "source": "modrinth", "project": "AANobbMI", "version": "Q5eO2uNw",
            "name": "Sodium", "versionName": "mc26.4-0.9.4-fabric", "file": "mods/sodium-0.9.4.jar",
            "size": 2_228_088, "sha512": "ab".repeat(64),
            "reason": { "type": "preset", "id": "vanilla-essentials" }, "enabled": true
        })
    }

    fn read(content: &Value) -> Result<Lock> {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), content.to_string()).unwrap();
        Lock::read(folder.path())
    }

    fn with(key: &str, value: Value) -> Value {
        let mut entry = sodium();
        entry[key] = value;
        json!({ "schema": 1, "content": [entry] })
    }

    #[test]
    fn the_file_is_as_the_documents_say_and_keeps_what_is_unknown() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        let mut content = with("later", json!(1));
        content["more"] = json!([2]);
        fs::write(&file, content.to_string()).unwrap();

        Lock::read(folder.path())
            .unwrap()
            .write(folder.path())
            .unwrap();

        let written: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(written, content);
    }

    #[test]
    fn every_reason_has_its_name() {
        let id = || "a".to_owned();
        let reasons = [
            Reason::User,
            Reason::Dependency { id: id() },
            Reason::Preset { id: id() },
        ];
        let expected = json!([{ "type": "user" }, { "type": "dependency", "id": "a" },
            { "type": "preset", "id": "a" }]);
        assert_eq!(serde_json::to_value(reasons).unwrap(), expected);
    }

    #[test]
    fn a_name_from_somebody_else_is_one_line_without_unseen_signs() {
        let lock = read(&with("name", json!("So\u{202e}di\num"))).unwrap();
        assert_eq!(lock.content[0].name, "Sodi um");
    }

    #[test]
    fn an_instance_without_the_file_has_nothing() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Lock::read(folder.path()).unwrap(), Lock::default());
    }

    #[test]
    fn a_place_outside_the_folder_of_the_mods_is_refused() {
        let places = [
            "mods/../evil.jar",
            "mods/..\\evil.jar",
            "mods/a/b.jar",
            "mods/C:evil.jar",
            "mods/run.exe",
            "mods/nul.jar",
            "mods/.jar.disabled",
            "config/a.jar",
            "a.jar",
        ];
        for place in places {
            let error = read(&with("file", json!(place))).unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile, "{place}");
        }
        for hash in ["", "AB", &"AB".repeat(64), &"xy".repeat(64)] {
            let error = read(&with("sha512", json!(hash))).unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile, "{hash}");
        }
        // Nor does one that went away with the last update come from there.
        for (place, is_fine) in [("mods/../evil.jar", false), ("mods/old.jar", true)] {
            let mut lock = with("file", json!(place));
            let removed = std::mem::replace(&mut lock["content"], json!([]));
            lock["lastUpdate"] =
                json!({ "at": 1, "folder": "a", "mods": [], "brought": [], "removed": removed });
            assert_eq!(read(&lock).is_ok(), is_fine, "{place}");
            let gone = json!({ "file": "a.jar", "sha512": "a", "before": removed[0] });
            lock["lastUpdate"] =
                json!({ "at": 1, "folder": "a", "mods": [], "brought": [], "gaveWay": [gone] });
            assert_eq!(read(&lock).is_ok(), is_fine, "{place}");
        }
        assert!(read(&with("file", json!("mods/My Mod.JAR"))).is_ok());
    }

    /// An entry of a resource pack with this place.
    fn a_pack(place: &str) -> Value {
        let mut entry = sodium();
        entry["kind"] = json!("resourcepack");
        entry["file"] = json!(place);
        entry["reason"] = json!({ "type": "user" });
        entry
    }

    #[test]
    fn a_place_outside_the_folder_of_the_packs_is_refused() {
        let read_one = |place: &str| read(&json!({ "schema": 1, "content": [a_pack(place)] }));
        for place in [
            "resourcepacks/../evil.zip",
            "shaderpacks/a.zip",
            "resourcepacks/..\\evil.zip",
            "resourcepacks/a/b.zip",
            "resourcepacks/C:evil.zip",
            "resourcepacks/run.exe",
            "resourcepacks/Large.ZIP",
            "resourcepacks/.zip",
            "resourcepacks/nul.zip",
            "mods/a.zip",
            "a.zip",
        ] {
            let error = read_one(place).unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile, "{place}");
        }
        // A shader pack has a folder of its own.
        for (place, is_fine) in [
            ("shaderpacks/a.zip", true),
            ("shaderpacks/../a.zip", false),
            ("resourcepacks/a.zip", false),
        ] {
            let mut entry = a_pack(place);
            entry["kind"] = json!("shaderpack");
            let lock = read(&json!({ "schema": 1, "content": [entry] }));
            assert_eq!(lock.is_ok(), is_fine, "{place}");
        }
        let lock = read_one("resourcepacks/§6[Border]§r (1).zip").unwrap();
        assert_eq!(
            lock.packs(PackKind::Resource).next().unwrap().file_name(),
            "§6[Border]§r (1).zip"
        );
        assert_eq!(lock.mods().count(), 0);
    }

    #[test]
    fn mods_and_packs_do_not_write_over_each_other() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        let mut content = with("later", json!(1));
        content["content"]
            .as_array_mut()
            .unwrap()
            .push(a_pack("resourcepacks/a.zip"));
        fs::write(path.join(FILE), content.to_string()).unwrap();
        // Somebody looks at the mods, and then the packs change.
        let mut mods = Lock::read(path).unwrap();
        Lock::change_packs(path, |lock| {
            lock.packs_mut(PackKind::Resource)
                .for_each(|one| one.is_called("b.zip"));
        })
        .unwrap();
        mods.content[0].pinned = true;
        mods.write(path).unwrap();

        let now = Lock::read(path).unwrap();
        assert!(now.mods().all(|one| one.pinned) && now.mods().count() == 1);
        assert_eq!(
            now.packs(PackKind::Resource).next().unwrap().file,
            "resourcepacks/b.zip"
        );

        // Without a change nothing is written.
        fs::write(path.join(FILE), content.to_string()).unwrap();
        Lock::change_packs(path, |_| {}).unwrap();
        let kept = fs::read_to_string(path.join(FILE)).unwrap();
        assert_eq!(kept, content.to_string());
        fs::write(path.join(FILE), "{ half").unwrap();
        Lock::change_packs(path, |_| {}).unwrap();
        assert_eq!(fs::read_to_string(path.join(FILE)).unwrap(), "{ half");
        let entry: Entry = serde_json::from_value(a_pack("resourcepacks/a.zip")).unwrap();
        Lock::change_packs(path, |lock| lock.put(entry)).unwrap();
        let aside = path.join("content.lock.json.damaged");
        assert_eq!(fs::read_to_string(aside).unwrap(), "{ half");
        assert_eq!(
            Lock::read(path).unwrap().packs(PackKind::Resource).count(),
            1
        );
    }

    #[test]
    fn packs_that_somebody_has_changed_meanwhile_stay() {
        let entry = |file: &str| {
            let entry: Entry = serde_json::from_value(a_pack(file)).unwrap();
            entry
        };
        let (one, two) = (entry("resourcepacks/a.zip"), entry("resourcepacks/b.zip"));
        let kind = PackKind::Resource;
        let mut lock = Lock::default();
        lock.has_packs(kind, &[], vec![one.clone()]);
        lock.has_packs(kind, &[], vec![two.clone()]);
        assert!(lock.packs(kind).eq([&one]));
        lock.has_packs(kind, &[one], vec![two.clone()]);
        assert!(lock.packs(kind).eq([&two]));
    }

    #[test]
    fn a_damaged_file_is_put_aside_and_a_newer_one_stays() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        fs::write(&file, "{ half").unwrap();
        Lock::default().write(folder.path()).unwrap();
        let aside = folder.path().join("content.lock.json.damaged");
        assert_eq!(fs::read_to_string(aside).unwrap(), "{ half");
        assert_eq!(Lock::read(folder.path()).unwrap(), Lock::default());

        fs::write(&file, r#"{ "schema": 2 }"#).unwrap();
        let error = Lock::default().write(folder.path()).unwrap_err();
        assert_eq!(error.code, ErrorCode::NewerFile);
        assert_eq!(fs::read_to_string(&file).unwrap(), r#"{ "schema": 2 }"#);
    }
}
