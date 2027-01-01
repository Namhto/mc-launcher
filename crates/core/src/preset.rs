//! The presets: lists of projects that the player likes to have together. A preset names no version of the
//! game and holds no files, so one serves every version; what it means for one is worked out when it is
//! applied. Each is a file in `presets/`, and its name without the ending is the ID: nothing is kept about it
//! elsewhere, so the list is right whatever was done to the files meanwhile.

pub mod apply;
pub mod matrix;
pub(crate) mod packs;
pub mod plan;

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;

use crate::content::packs::PackKind;
use crate::content::portable::Chosen;
use crate::content::{Kind, SourceId, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::ids::ids;
use crate::instance::{self, LONGEST_NAME, Recycler, checked_or, for_the_log};
use crate::java::{Collector, Followed, JavaSettings, KeptJava, in_one_line, rows};
use crate::loader::LoaderKind;
use crate::meta::description::is_file_name;
use crate::signs::on_one_line;
use crate::store::{self, Document};
use crate::text::{fill, say};

/// Where the presets are, inside the data folder.
pub(crate) const FOLDER: &str = "presets";

const ENDING: &str = ".json";

/// The ID of a preset whose name has nothing that could go into one.
const UNNAMED: &str = "preset";

/// How many entries a preset has at most. A file with more would keep a screen and Modrinth busy for minutes.
const MOST_ENTRIES: usize = 1000;
/// The same for the Java options, of which each instance with the preset shows a row.
const MOST_OPTIONS: usize = 100;

/// The content of the file of a preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    /// What the player calls it.
    pub name: String,
    /// The loader that its mods are for.
    pub loader: LoaderKind,
    /// The least finished builds that are taken without a question.
    #[serde(default = "releases")]
    pub builds: Stage,
    /// What an instance with the preset follows as long as it says nothing itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) java: Option<KeptJava>,
    pub entries: Vec<Entry>,
    /// What this launcher does not know, such as the settings of a later one, and the description that presets had
    /// until E11-10. A change leaves it alone.
    #[serde(flatten)]
    pub(crate) rest: Map<String, Value>,
}

/// One project of a preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub source: SourceId,
    /// The ID of the project at the source.
    pub project: String,
    /// The name in the address of its page, for a person who reads the file. The launcher goes by the ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    /// A mod, unless the file says something else.
    #[serde(default = "a_mod", skip_serializing_if = "is_a_mod")]
    pub kind: Kind,
    /// The player decides about it each time the preset is applied.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// The ID of the one build that the player wants. Without it the newest that fits is taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(flatten)]
    pub(crate) rest: Map<String, Value>,
}

/// A preset and the ID that it is known by.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// The name of its file without the ending.
    pub id: String,
    pub preset: Preset,
}

/// A file among the presets that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct UnusablePreset {
    /// The name of its file without the ending, which is all that is known about it.
    pub id: String,
    pub problem: Error,
}

impl From<Chosen> for Entry {
    fn from(one: Chosen) -> Self {
        Self {
            kind: one.kind,
            version: one.version,
            ..Self::new(one.source, one.project)
        }
    }
}

/// What a look at the folder found, in the order of the names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Presets {
    pub all: Vec<Saved>,
    pub unusable: Vec<UnusablePreset>,
}

/// What a screen shows of a preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PresetSeen {
    pub id: String,
    pub name: String,
    pub builds: Stage,
    pub java: PresetJava,
    pub entries: Vec<EntrySeen>,
    pub fabric: FabricFor,
    /// Whether an instance gets anything from it.
    pub brings: bool,
}

/// What a preset wants of the mod loader of an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum FabricFor {
    /// It has mods, so it cannot do without.
    Needed,
    /// Its shader packs come without one too, and do nothing then.
    Used,
    Nothing,
}

/// The Java settings of a preset, as a screen shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetJava {
    pub memory_mb: Option<u32>,
    pub gc: Option<Collector>,
    /// The further options as one line.
    pub options: String,
    /// How many there are.
    pub count: u32,
    /// How many of them no instance gets, because they may do more than tune Java.
    pub off: u32,
}

impl Preset {
    /// Whether an instance needs a mod loader for it.
    pub(crate) fn has_mods(&self) -> bool {
        self.entries.iter().any(|one| one.kind == Kind::Mod)
    }

    pub(crate) fn fabric(&self) -> FabricFor {
        if self.has_mods() {
            FabricFor::Needed
        } else if self.packs(PackKind::Shader).next().is_some() {
            FabricFor::Used
        } else {
            FabricFor::Nothing
        }
    }

    /// Whether an instance gets anything from it: a file, or settings of Java. Data packs cannot be applied yet.
    fn brings(&self) -> bool {
        let is_file = |one: &Entry| one.kind != Kind::DataPack;
        self.entries.iter().any(is_file) || PresetJava::of(self) != PresetJava::default()
    }

    /// The entries of one kind of packs, beginning with the one that wins.
    pub(crate) fn packs(&self, kind: PackKind) -> impl Iterator<Item = &Entry> {
        let kind = kind.content();
        self.entries.iter().filter(move |one| one.kind == kind)
    }

    /// The first and the last one of a kind have nowhere to go on one side, and stay.
    fn move_entry(&mut self, project: &str, kind: Kind, is_up: bool) {
        let of_kind = self.entries.iter().enumerate();
        let of_kind = of_kind.filter(|(_, one)| one.kind == kind);
        let of_kind: Vec<usize> = of_kind.map(|(at, _)| at).collect();
        let place = of_kind
            .iter()
            .position(|&at| self.entries[at].project == project);
        let other = place.and_then(|at| match is_up {
            true => at.checked_sub(1),
            false => Some(at + 1),
        });
        if let (Some(at), Some(&other)) = (place, other.and_then(|at| of_kind.get(at))) {
            self.entries.swap(of_kind[at], other);
        }
    }

    fn java_settings(&self) -> JavaSettings {
        let java = self.java.as_ref();
        java.map(|java| java.settings.clone()).unwrap_or_default()
    }

    /// What an instance follows of this preset once it has it. `others` are the presets that it has already.
    pub(crate) fn followed(
        &self,
        id: &str,
        instance: &JavaSettings,
        others: Vec<(String, JavaSettings)>,
    ) -> Followed {
        Followed::of(instance, others, (id, &self.java_settings()))
    }
}

impl PresetJava {
    pub(crate) fn of(preset: &Preset) -> Self {
        let Some(KeptJava { settings: java, .. }) = &preset.java else {
            return Self::default();
        };
        Self {
            memory_mb: java.memory_mb,
            gc: java.gc,
            options: in_one_line(&java.extra_args),
            count: java.extra_args.len().try_into().unwrap_or(u32::MAX),
            off: Followed::of(&JavaSettings::default(), Vec::new(), ("", java)).off,
        }
    }
}

/// What a screen shows of an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct EntrySeen {
    pub project: String,
    pub kind: Kind,
    /// What it is called as long as nobody has asked the source: the name of its page, when the file has it.
    pub short: Option<String>,
}

/// The presets as a screen lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct PresetsSeen {
    pub all: Vec<PresetSeen>,
    pub unusable: Vec<UnusablePreset>,
}

impl From<Saved> for PresetSeen {
    fn from(Saved { id, preset }: Saved) -> Self {
        let java = PresetJava::of(&preset);
        let (fabric, brings) = (preset.fabric(), preset.brings());
        let entries = preset.entries.into_iter().map(|one| EntrySeen {
            short: one.slug,
            project: one.project,
            kind: one.kind,
        });
        Self {
            id,
            name: preset.name,
            builds: preset.builds,
            java,
            entries: entries.collect(),
            fabric,
            brings,
        }
    }
}

impl From<Presets> for PresetsSeen {
    fn from(Presets { all, unusable }: Presets) -> Self {
        Self {
            all: all.into_iter().map(PresetSeen::from).collect(),
            unusable,
        }
    }
}

/// One change that the player makes to a preset.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum PresetChange {
    Name(String),
    /// The least finished builds that are taken without a question.
    Builds(Stage),
    /// The memory for the game, in megabytes. Nothing leaves it to the launcher.
    Memory(Option<u32>),
    /// How Java frees memory. Nothing to do as the launcher says.
    Collector(Option<Collector>),
    /// The further options of Java, all of them in one line. An empty one has none.
    JavaOptions(String),
    /// Takes an entry out.
    #[serde(rename_all = "camelCase")]
    Remove {
        project: String,
        kind: Kind,
    },
    /// Lets an entry change places with the one of its kind above it or below it.
    #[serde(rename_all = "camelCase")]
    Move {
        project: String,
        kind: Kind,
        is_up: bool,
    },
}

fn releases() -> Stage {
    Stage::Release
}

fn a_mod() -> Kind {
    Kind::Mod
}

fn is_a_mod(kind: &Kind) -> bool {
    *kind == Kind::Mod
}

impl Document for Preset {
    const SCHEMA: u32 = 1;
}

impl Preset {
    /// As it is kept, or what is wrong with it. A preset can come from somebody else.
    fn checked(mut self, id: &str) -> std::result::Result<Self, String> {
        let count = self.entries.len();
        if count > MOST_ENTRIES {
            return Err(format!("{count} entries, and {MOST_ENTRIES} is the most"));
        }
        if let Some(fault) = self.entries.iter().find_map(Entry::fault) {
            return Err(fault);
        }
        let options = self
            .java
            .as_ref()
            .map(|java| java.settings.extra_args.len());
        if let Some(count) = options.filter(|&count| count > MOST_OPTIONS) {
            return Err(format!(
                "{count} Java options, and {MOST_OPTIONS} is the most"
            ));
        }
        // A project that somebody wrote down twice is wanted once, as it stands there first.
        let mut seen = HashSet::new();
        let entries = &mut self.entries;
        entries.retain(|one| seen.insert((one.source, one.kind, one.project.clone())));
        self.name = short(&self.name, LONGEST_NAME);
        if self.name.is_empty() {
            id.clone_into(&mut self.name);
        }
        Ok(self)
    }

    /// One without entries, for the newest finished builds.
    pub fn new(name: impl Into<String>, loader: LoaderKind) -> Self {
        Self {
            name: name.into(),
            loader,
            builds: releases(),
            java: None,
            entries: Vec::new(),
            rest: Map::new(),
        }
    }
}

/// A text on one line that a screen has room for.
fn short(text: &str, most: usize) -> String {
    let begins: String = on_one_line(text).chars().take(most).collect();
    begins.trim_end().to_owned()
}

impl Entry {
    /// A mod of which the newest build is taken.
    pub fn new(source: SourceId, project: impl Into<String>) -> Self {
        Self {
            source,
            project: project.into(),
            slug: None,
            kind: Kind::Mod,
            optional: false,
            version: None,
            rest: Map::new(),
        }
    }

    /// What is wrong with it. The IDs go into addresses.
    fn fault(&self) -> Option<String> {
        if self.kind == Kind::Modpack {
            return Some(format!("a preset has no {:?}", self.kind));
        }
        if !self.source.has_id(&self.project) {
            return Some(format!("{:?} is no ID of a project", self.project));
        }
        let version = self.version.as_ref().filter(|id| !self.source.has_id(id));
        let version = version.map(|id| format!("{id:?} is no ID of a version"));
        let slug = self
            .slug
            .as_ref()
            .filter(|slug| !self.source.has_slug(slug));
        version.or_else(|| slug.map(|slug| format!("{slug:?} is no name of a page")))
    }
}

/// Looks at every preset. It changes nothing, and it blocks. `root` is the data folder.
pub fn find(root: &Path) -> Result<Presets> {
    let folder = &root.join(FOLDER);
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Presets::default()),
        Err(error) => return Err(unreadable(folder, &error)),
    };
    let mut found = Presets::default();
    for entry in entries {
        let entry = entry.map_err(|error| unreadable(folder, &error))?;
        // The ID goes to the UI and comes back, so it has to be a text.
        let name = entry.file_name().into_string().ok();
        let id = name.as_deref().and_then(|name| name.strip_suffix(ENDING));
        let Some(id) = id.filter(|id| file_of(root, id).is_ok()) else {
            continue;
        };
        if !entry.path().is_file() {
            continue;
        }
        let id = id.to_owned();
        match look(root, &id) {
            // It went meanwhile.
            Ok(None) => {}
            Ok(Some(preset)) => found.all.push(Saved { id, preset }),
            Err(problem) => found.unusable.push(UnusablePreset { id, problem }),
        }
    }
    let by_name = |one: &Saved| (one.preset.name.to_lowercase(), one.id.clone());
    found.all.sort_by_cached_key(by_name);
    found.unusable.sort_by(|one, other| one.id.cmp(&other.id));
    Ok(found)
}

/// One preset, by its ID. It blocks.
pub fn one(root: &Path, id: &str) -> Result<Preset> {
    look(root, id)?.ok_or_else(|| gone(id))
}

fn look(root: &Path, id: &str) -> Result<Option<Preset>> {
    let path = file_of(root, id)?;
    let preset: Option<Preset> = store::read(&path)?;
    let preset = preset.map(|preset| preset.checked(id)).transpose();
    preset.map_err(|fault| store::damaged(&path, fault))
}

/// Writes a preset as the next read gives it. One that no read would take is refused, and nothing changes.
fn save(root: &Path, id: &str, preset: Preset) -> Result<Preset> {
    let refused =
        |fault: String| Error::new(ErrorCode::InvalidInput, say("preset.not-kept"), fault);
    let preset = preset.checked(id).map_err(refused)?;
    store::write(&file_of(root, id)?, &preset)?;
    Ok(preset)
}

/// Saves a new preset under an ID that nothing else has. That of a deleted preset is not free while an instance names
/// it: the instance would follow the new one, which nobody applied to it. It blocks.
pub fn create(root: &Path, preset: Preset) -> Result<Saved> {
    let _alone = alone();
    let folder = root.join(FOLDER);
    // The player may have taken the folder away.
    fs::create_dir_all(&folder).map_err(|error| store::not_saved(&folder, error))?;
    // What cannot be read names nothing, and is no reason to have no presets.
    let instances = instance::find(root).unwrap_or_default().all;
    let named = instances.iter().flat_map(|one| &one.presets);
    let named: HashSet<String> = named.map(|id| id.to_lowercase()).collect();
    for id in ids(&preset.name, UNNAMED).filter(|id| !named.contains(id)) {
        let path = file_of(root, &id)?;
        // A link that leads nowhere has the name too.
        if fs::symlink_metadata(&path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
            let preset = save(root, &id, preset)?;
            return Ok(Saved { id, preset });
        }
    }
    let error = io::Error::from(io::ErrorKind::AlreadyExists);
    Err(store::not_saved(&folder, error))
}

/// Changes a preset. Its file keeps the name, so whoever uses the preset finds it. It blocks.
pub fn change(root: &Path, id: &str, change: impl FnOnce(&mut Preset)) -> Result<Preset> {
    let _alone = alone();
    let mut preset = one(root, id)?;
    change(&mut preset);
    save(root, id, preset)
}

/// Saves a new preset with this name and these entries. It blocks.
pub fn begin(root: &Path, name: &str, entries: Vec<Entry>) -> Result<Saved> {
    let preset = Preset::new(can_begin(name, entries.len())?, LoaderKind::Fabric);
    create(root, Preset { entries, ..preset })
}

/// The name of a new preset with so many entries as it is kept, or why there cannot be one.
pub fn can_begin(name: &str, entries: usize) -> Result<String> {
    let name = checked_name(name)?;
    if entries > MOST_ENTRIES {
        return Err(too_many(&name));
    }
    Ok(name)
}

/// Saves a copy of a preset under another name, with all that is in its file. It blocks.
pub fn duplicate(root: &Path, id: &str, name: &str) -> Result<Saved> {
    let name = checked_name(name)?;
    let preset = one(root, id)?;
    create(root, Preset { name, ..preset })
}

/// Makes one change of the player. It blocks.
pub fn change_one(root: &Path, id: &str, wanted: PresetChange) -> Result<Saved> {
    // What is too long is refused here, and not cut like that of a file.
    let wanted = match wanted {
        PresetChange::Name(name) => PresetChange::Name(checked_name(&name)?),
        PresetChange::JavaOptions(line) if !line.trim().is_empty() => {
            let options = rows(&line);
            if options.is_empty() || options.len() > MOST_OPTIONS {
                let message = match options.is_empty() {
                    true => say("java.no-option"),
                    false => fill(
                        "preset.many-options",
                        &[("most", &MOST_OPTIONS.to_string())],
                    ),
                };
                // What was typed can have a token in it.
                let detail = format!("{} options of Java in the line", options.len());
                return Err(Error::new(ErrorCode::InvalidInput, message, detail));
            }
            PresetChange::JavaOptions(line)
        }
        other => other,
    };
    let preset = change(root, id, |preset| match wanted {
        PresetChange::Name(name) => preset.name = name,
        PresetChange::Builds(stage) => preset.builds = stage,
        PresetChange::Memory(memory) => {
            KeptJava::change(&mut preset.java, |java| java.memory_mb = memory);
        }
        PresetChange::Collector(gc) => {
            KeptJava::change(&mut preset.java, |java| java.gc = gc);
        }
        PresetChange::JavaOptions(line) => {
            KeptJava::change(&mut preset.java, |java| java.extra_args = rows(&line));
        }
        PresetChange::Remove { project, kind } => preset
            .entries
            .retain(|one| one.kind != kind || one.project != project),
        PresetChange::Move {
            project,
            kind,
            is_up,
        } => preset.move_entry(&project, kind, is_up),
    })?;
    Ok(Saved {
        id: id.to_owned(),
        preset,
    })
}

/// What these presets say about Java, each with its ID and in this order, and why some of them say nothing. One that is
/// gone has nothing to say, and that is no fault. It blocks.
pub(crate) fn java_of(root: &Path, ids: &[String]) -> (Vec<(String, JavaSettings)>, Vec<Error>) {
    let (mut said, mut faults) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    // On Windows two spellings are one file.
    for id in ids.iter().filter(|id| seen.insert(id.to_lowercase())) {
        match one(root, id) {
            Ok(preset) => said.extend(preset.java.map(|java| (id.clone(), java.settings))),
            Err(error) if error.code == ErrorCode::InvalidInput => {}
            Err(error) => faults.push(error),
        }
    }
    (said, faults)
}

/// Adds an entry at the end, or a resource pack before the others. One that is there already stays as it is. It blocks.
pub fn add(root: &Path, id: &str, entry: Entry) -> Result<Saved> {
    let mut is_full = false;
    let preset = change(root, id, |preset| {
        let is_it = |one: &Entry| {
            (one.source, one.kind, &one.project) == (entry.source, entry.kind, &entry.project)
        };
        if preset.entries.iter().any(is_it) {
            return;
        }
        is_full = preset.entries.len() >= MOST_ENTRIES;
        if !is_full {
            // A new resource pack wins over the others, as in an instance. A new shader pack is not the one in use.
            let mut entries = preset.entries.iter();
            let first = entries.position(|one| one.kind == entry.kind);
            let place = first.filter(|_| entry.kind == Kind::ResourcePack);
            preset
                .entries
                .insert(place.unwrap_or(preset.entries.len()), entry);
        }
    })?;
    if is_full {
        return Err(too_many(id));
    }
    Ok(Saved {
        id: id.to_owned(),
        preset,
    })
}

/// Puts the file of a preset into the recycle bin, also when it cannot be used. It blocks.
pub(crate) fn delete(root: &Path, id: &str, recycle: &Recycler) -> Result<()> {
    let _alone = alone();
    let file = file_of(root, id)?;
    if !file.is_file() {
        return Err(gone(id));
    }
    recycle(&file).map_err(|error| {
        let detail = format!("{}: {error}", file.display());
        Error::new(ErrorCode::Storage, say("preset.not-deleted"), detail)
    })
}

fn too_many(preset: &str) -> Error {
    let message = fill("preset.full", &[("most", &MOST_ENTRIES.to_string())]);
    Error::new(ErrorCode::InvalidInput, message, for_the_log(preset))
}

fn checked_name(name: &str) -> Result<String> {
    checked_or(name, say("preset.no-name"))
}

/// A change reads the file and writes it again, and a new preset looks for a free name. Nothing may come in
/// between.
fn alone() -> impl Drop {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The file of a preset. The ID comes from outside, so it has to be the name of one file and never a way to
/// another place.
fn file_of(root: &Path, id: &str) -> Result<PathBuf> {
    let name = format!("{id}{ENDING}");
    if id.is_empty() || !is_file_name(&name) {
        return Err(gone(id));
    }
    Ok(root.join(FOLDER).join(name))
}

fn gone(id: &str) -> Error {
    let detail = format!("no preset {id:?}");
    Error::new(ErrorCode::InvalidInput, say("preset.gone"), detail)
}

fn unreadable(folder: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", folder.display());
    Error::new(ErrorCode::Storage, say("presets.unreadable"), detail)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    fn with(files: &[(&str, &str)]) -> TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(FOLDER)).unwrap();
        for (name, content) in files {
            fs::write(root.path().join(FOLDER).join(name), content).unwrap();
        }
        root
    }

    fn file(root: &TempDir, name: &str) -> Value {
        let path = root.path().join(FOLDER).join(name);
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    /// The preset of `data-model.md`, with a pinned version.
    fn written() -> Value {
        json!({
            "schema": 1,
            "name": "Vanilla+ essentials",
            "description": "Performance and small comforts",
            "loader": "fabric",
            "builds": "release",
            "java": { "memoryMb": 4096, "extraArgs": ["-XX:+AlwaysPreTouch"] },
            "entries": [
                { "source": "modrinth", "project": "P7dR8mSH", "slug": "fabric-api" },
                { "source": "modrinth", "project": "AANobbMI", "version": "Q5eO2uNw" },
                { "source": "modrinth", "project": "YL57xq9U", "slug": "iris", "optional": true },
                { "source": "modrinth", "project": "OCf6QSF2", "kind": "datapack" }
            ]
        })
    }

    fn with_entry(entry: &Value) -> String {
        let entries = [entry];
        json!({ "schema": 1, "name": "A", "loader": "fabric", "entries": entries }).to_string()
    }

    #[test]
    fn a_preset_is_a_list_of_projects_in_a_file_with_its_schema_number() {
        let root = with(&[]);
        let mut preset = Preset::new("Vanilla+ essentials", LoaderKind::Fabric);
        let entry = |project: &str| Entry::new(SourceId::Modrinth, project);
        preset.entries = vec![
            Entry {
                slug: Some("fabric-api".into()),
                ..entry("P7dR8mSH")
            },
            Entry {
                version: Some("Q5eO2uNw".into()),
                ..entry("AANobbMI")
            },
            Entry {
                slug: Some("iris".into()),
                optional: true,
                ..entry("YL57xq9U")
            },
            Entry {
                kind: Kind::DataPack,
                ..entry("OCf6QSF2")
            },
        ];

        let saved = create(root.path(), preset.clone()).unwrap();

        assert_eq!(saved.id, "vanilla-essentials");
        let mut expected = written();
        for later in ["java", "description"] {
            expected.as_object_mut().unwrap().remove(later);
        }
        assert_eq!(file(&root, "vanilla-essentials.json"), expected);
        assert_eq!(one(root.path(), &saved.id).unwrap(), preset);
        assert_eq!(find(root.path()).unwrap().all, [saved]);
    }

    #[test]
    fn what_a_file_leaves_out_has_its_usual_value() {
        let entry = json!({ "source": "modrinth", "project": "AANobbMI" });
        let root = with(&[("a.json", &with_entry(&entry))]);

        let mut expected = Preset::new("A", LoaderKind::Fabric);
        expected.entries = vec![Entry::new(SourceId::Modrinth, "AANobbMI")];
        let preset = one(root.path(), "a").unwrap();
        assert_eq!(preset, expected);
        assert_eq!(preset.builds, Stage::Release);
        assert_eq!(preset.entries[0].kind, Kind::Mod);
    }

    #[test]
    fn a_change_keeps_the_name_of_the_file_and_what_nobody_knows() {
        let mut before = written();
        before["entries"][0]["later"] = json!([1, 2]);
        let root = with(&[("mine.json", &before.to_string())]);

        let changed = change(root.path(), "mine", |preset| {
            preset.name = "Other".into();
            preset.builds = Stage::Beta;
            preset.entries.truncate(1);
        });

        let mut expected = before;
        expected["name"] = json!("Other");
        expected["builds"] = json!("beta");
        expected["entries"].as_array_mut().unwrap().truncate(1);
        assert_eq!(file(&root, "mine.json"), expected);
        assert_eq!(one(root.path(), "mine").unwrap(), changed.unwrap());
        assert_eq!(fs::read_dir(root.path().join(FOLDER)).unwrap().count(), 1);
    }

    #[test]
    fn a_description_from_before_stays_in_the_file_whatever_it_is() {
        // They had 300 signs at most, and one that was written by hand can be anything.
        for description in [json!("For\nhouses"), json!("a".repeat(301)), json!([1])] {
            let mut before = written();
            before["description"] = description.clone();
            let root = with(&[("mine.json", &before.to_string())]);
            change_one(root.path(), "mine", PresetChange::Builds(Stage::Beta)).unwrap();
            let copy = duplicate(root.path(), "mine", "Copy").unwrap();
            assert_eq!(file(&root, "mine.json")["description"], description);
            assert_eq!(
                file(&root, &format!("{}.json", copy.id))["description"],
                description
            );
        }
    }

    #[test]
    fn a_new_preset_never_takes_the_file_of_another() {
        let root = with(&[("PvP.json", "not a preset")]);
        fs::create_dir(root.path().join(FOLDER).join("pvp-2.json")).unwrap();
        let new = |name: &str| {
            let made = create(root.path(), Preset::new(name, LoaderKind::Fabric));
            made.unwrap().id
        };

        // On Windows the two spellings are one file.
        let first = if cfg!(windows) { "pvp-3" } else { "pvp" };
        assert_eq!(new("PvP"), first);
        assert_eq!(new("PvP"), if cfg!(windows) { "pvp-4" } else { "pvp-3" });
        assert_eq!(new("世界"), "preset");
        assert_eq!(new("con"), "con-2");
        let old = fs::read_to_string(root.path().join(FOLDER).join("PvP.json"));
        assert_eq!(old.unwrap(), "not a preset");
    }

    #[test]
    fn a_new_preset_does_not_take_the_place_of_one_that_an_instance_still_names() {
        let root = with(&[]);
        let new = || create(root.path(), Preset::new("Heavy", LoaderKind::Fabric));
        let folder = root.path().join("instances").join("a");
        fs::create_dir_all(&folder).unwrap();
        let instance = json!({
            "schema": 1, "name": "A", "game": { "version": "1.1", "type": "release" }, "presets": ["Heavy"],
        });
        fs::write(folder.join("instance.json"), instance.to_string()).unwrap();
        assert_eq!(new().unwrap().id, "heavy-2");
        fs::remove_file(folder.join("instance.json")).unwrap();
        assert_eq!(new().unwrap().id, "heavy");
    }

    #[test]
    fn presets_made_at_the_same_time_get_files_of_their_own() {
        let root = with(&[]);
        for round in 1..=10 {
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        create(root.path(), Preset::new("A", LoaderKind::Fabric)).unwrap()
                    });
                }
            });
            assert_eq!(find(root.path()).unwrap().all.len(), 8 * round);
        }
    }

    #[test]
    fn two_changes_at_the_same_time_are_both_kept() {
        let root = with(&[]);
        create(root.path(), Preset::new("A", LoaderKind::Fabric)).unwrap();
        for round in 0..20 {
            let (text, memory) = (round.to_string(), 1024 + round);
            std::thread::scope(|scope| {
                scope.spawn(|| change(root.path(), "a", |one| one.name.clone_from(&text)).unwrap());
                scope.spawn(|| {
                    let wanted = PresetChange::Memory(Some(memory));
                    change_one(root.path(), "a", wanted).unwrap()
                });
            });
            let now = one(root.path(), "a").unwrap();
            assert_eq!(now.name, text);
            assert_eq!(now.java_settings().memory_mb, Some(memory));
        }
    }

    #[test]
    fn a_link_that_leads_nowhere_has_its_name_too() {
        let root = with(&[]);
        let elsewhere = tempfile::tempdir().unwrap();
        let link = root.path().join(FOLDER).join("a.json");
        store::link_to(elsewhere.path(), &link);
        drop(elsewhere);

        let made = create(root.path(), Preset::new("A", LoaderKind::Fabric));

        assert_eq!(made.unwrap().id, "a-2");
        assert!(fs::symlink_metadata(&link).is_ok());
    }

    #[test]
    fn a_new_preset_brings_back_the_folder_that_is_gone() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(find(root.path()).unwrap(), Presets::default());

        create(root.path(), Preset::new("A", LoaderKind::Fabric)).unwrap();

        assert_eq!(find(root.path()).unwrap().all[0].id, "a");
    }

    #[test]
    fn the_list_is_in_the_order_of_the_names_and_says_what_cannot_be_used() {
        let named =
            |name: &str| json!({ "schema": 1, "name": name, "loader": "fabric", "entries": [] });
        let root = with(&[
            ("1.json", &named("b").to_string()),
            ("2.json", &named("A").to_string()),
            ("no-name.json", &named(" \u{200b}\n").to_string()),
            ("two-lines.json", &named("c\nd\u{202e}").to_string()),
            ("broken.json", "{"),
            ("later.json", r#"{ "schema": 2 }"#),
            ("notes.txt", "no preset"),
            (".json", "no name"),
        ]);
        fs::create_dir(root.path().join(FOLDER).join("folder.json")).unwrap();

        let found = find(root.path()).unwrap();

        let all: Vec<_> = found
            .all
            .iter()
            .map(|one| (&*one.id, &*one.preset.name))
            .collect();
        let expected = [
            ("2", "A"),
            ("1", "b"),
            ("two-lines", "c d"),
            ("no-name", "no-name"),
        ];
        assert_eq!(all, expected);
        let unusable = found
            .unusable
            .iter()
            .map(|one| (&*one.id, one.problem.code));
        let expected = [
            ("broken", ErrorCode::DamagedFile),
            ("later", ErrorCode::NewerFile),
        ];
        assert_eq!(unusable.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn an_entry_that_could_lead_elsewhere_makes_the_file_a_damaged_one() {
        let sound = json!({ "source": "modrinth", "project": "AANobbMI", "slug": "sodium", "version": "Q5eO2uNw" });
        let root = with(&[("a.json", &with_entry(&sound))]);
        one(root.path(), "a").unwrap();

        for (field, value) in [
            ("source", "elsewhere"),
            ("project", ""),
            ("project", "../user"),
            ("project", "a?b"),
            ("version", "a/b"),
            ("version", ""),
            ("slug", "a b"),
            ("slug", "../a"),
            ("kind", "modpack"),
            ("kind", "else"),
        ] {
            let mut entry = sound.clone();
            entry[field] = json!(value);
            let content = with_entry(&entry);
            let path = root.path().join(FOLDER).join("a.json");
            fs::write(&path, &content).unwrap();

            let error = one(root.path(), "a").unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile, "{field} {value}");
            let error = change(root.path(), "a", |_| {}).unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile, "{field} {value}");
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
    }

    #[test]
    fn a_preset_that_no_read_would_take_is_not_written() {
        let entry = json!({ "source": "modrinth", "project": "AANobbMI" });
        let root = with(&[("a.json", &with_entry(&entry))]);
        let wrong = Entry {
            version: Some(String::new()),
            ..Entry::new(SourceId::Modrinth, "AANobbMI")
        };
        let mut preset = Preset::new("New", LoaderKind::Fabric);
        preset.entries = vec![wrong.clone()];

        let error = create(root.path(), preset).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(fs::read_dir(root.path().join(FOLDER)).unwrap().count(), 1);

        let before = file(&root, "a.json");
        let error = change(root.path(), "a", |preset| preset.entries = vec![wrong]).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(file(&root, "a.json"), before);
    }

    #[test]
    fn what_was_written_is_what_the_next_read_gives() {
        let root = with(&[]);
        let iris = Entry::new(SourceId::Modrinth, "YL57xq9U");
        let mut preset = Preset::new(" \n", LoaderKind::Fabric);
        preset.entries = vec![iris.clone(), iris.clone()];

        let saved = create(root.path(), preset).unwrap();
        assert_eq!((&*saved.id, &*saved.preset.name), ("preset", "preset"));
        assert_eq!(saved.preset.entries, [iris]);
        assert_eq!(one(root.path(), "preset").unwrap(), saved.preset);

        let changed = change(root.path(), "preset", |preset| {
            preset.name = "a ".repeat(50)
        });
        let changed = changed.unwrap();
        assert_eq!(changed.name.chars().count(), LONGEST_NAME - 1);
        assert_eq!(one(root.path(), "preset").unwrap(), changed);
    }

    #[test]
    fn a_project_that_is_there_twice_counts_once_but_a_mod_and_a_data_pack_are_two() {
        let mut preset = written();
        let iris = &preset["entries"][2];
        let again = json!({ "source": "modrinth", "project": iris["project"] });
        let as_a_pack =
            json!({ "source": "modrinth", "project": iris["project"], "kind": "datapack" });
        preset["entries"] = json!([iris, again, as_a_pack]);
        let root = with(&[("a.json", &preset.to_string())]);

        let entries = one(root.path(), "a").unwrap().entries;

        let entries: Vec<_> = entries.iter().map(|one| (one.kind, one.optional)).collect();
        assert_eq!(entries, [(Kind::Mod, true), (Kind::DataPack, false)]);
    }

    #[test]
    fn an_id_is_the_name_of_a_file_among_the_presets() {
        let root = with(&[]);
        let outside = with_entry(&json!({ "source": "modrinth", "project": "AANobbMI" }));
        fs::write(root.path().join("outside.json"), &outside).unwrap();
        for id in [
            "",
            "missing",
            "../outside",
            "..\\outside",
            "a:b",
            "nul",
            "a/b",
        ] {
            let error = one(root.path(), id).unwrap_err();
            assert_eq!(error, gone(id), "{id:?}");
            assert_eq!(change(root.path(), id, |_| {}).unwrap_err(), gone(id));
        }
        assert_eq!(find(root.path()).unwrap(), Presets::default());
    }

    fn seen(saved: Saved) -> PresetSeen {
        saved.into()
    }

    #[test]
    fn a_preset_has_so_many_entries_and_no_more() {
        let full = |count: usize| {
            let entry = |at| json!({ "source": "modrinth", "project": format!("mod{at:05}") });
            let entries: Vec<_> = (0..count).map(entry).collect();
            json!({ "schema": 1, "name": "A", "loader": "fabric", "entries": entries }).to_string()
        };
        let root = with(&[
            ("full.json", &full(MOST_ENTRIES)),
            ("more.json", &full(MOST_ENTRIES + 1)),
        ]);
        let found = find(root.path()).unwrap();
        assert_eq!(found.all[0].preset.entries.len(), MOST_ENTRIES);
        assert_eq!(found.unusable[0].id, "more");

        assert!(can_begin("A", MOST_ENTRIES).is_ok());
        assert!(can_begin("A", MOST_ENTRIES + 1).is_err());
        let another = Entry::new(SourceId::Modrinth, "AANobbMI");
        let refused = add(root.path(), "full", another.clone()).unwrap_err();
        assert!(refused.message.to_string().contains("1000"), "{refused:?}");
        let out = PresetChange::Remove {
            project: "mod00000".into(),
            kind: Kind::Mod,
        };
        change_one(root.path(), "full", out).unwrap();
        let entries = add(root.path(), "full", another).unwrap().preset.entries;
        assert_eq!(entries.last().unwrap().project, "AANobbMI");
    }

    #[test]
    fn a_preset_can_hold_java_settings_and_all_of_them_are_optional() {
        let mut before = written();
        before["java"]["later"] = json!(1);
        let root = with(&[("mine.json", &before.to_string())]);
        let change = |wanted| change_one(root.path(), "mine", wanted).map(|saved| seen(saved).java);
        let kept = || file(&root, "mine.json").get("java").cloned();

        let java = change(PresetChange::Collector(Some(Collector::Zgc))).unwrap();

        let expected = PresetJava {
            memory_mb: Some(4096),
            gc: Some(Collector::Zgc),
            options: "-XX:+AlwaysPreTouch".into(),
            count: 1,
            off: 0,
        };
        assert_eq!(java, expected);
        change(PresetChange::Memory(Some(6144))).unwrap();
        // A value can have a space.
        let line = r#""-Da b=1" -Xss4M -server"#;
        let java = change(PresetChange::JavaOptions(line.into())).unwrap();
        assert_eq!(
            (java.options.as_str(), java.count, java.off),
            (r#""-Da b=1" -Xss4M -server"#, 3, 1)
        );
        let expected = json!({
            "memoryMb": 6144, "gc": "zgc", "extraArgs": ["-Da b=1", "-Xss4M", "-server"], "later": 1,
        });
        assert_eq!(kept(), Some(expected));

        // Java wants the first of these before the second. That it is there once more changes nothing.
        let line = "-XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:+UnlockExperimentalVMOptions";
        let java = change(PresetChange::JavaOptions(line.into())).unwrap();
        assert_eq!((java.options.as_str(), java.count), (line, 3));

        // What cannot be kept is refused, and nothing changes. The line can have a token in it.
        for line in [
            "nothing --accessToken abc",
            &"-Da=1 ".repeat(MOST_OPTIONS + 1),
        ] {
            let refused = change(PresetChange::JavaOptions(line.into())).unwrap_err();
            assert_eq!(refused.code, ErrorCode::InvalidInput);
            assert!(!refused.to_string().contains("abc"), "{refused}");
        }
        assert_eq!(kept().unwrap()["extraArgs"].as_array().unwrap().len(), 3);

        change(PresetChange::Memory(None)).unwrap();
        change(PresetChange::Collector(None)).unwrap();
        let java = change(PresetChange::JavaOptions(" ".into())).unwrap();
        assert_eq!(java, PresetJava::default());
        assert_eq!(kept(), Some(json!({ "later": 1 })));
    }

    #[test]
    fn what_presets_say_about_java_comes_in_their_order_and_a_lost_one_says_nothing() {
        let java = |memory: u32| {
            json!({
                "schema": 1, "name": "A", "loader": "fabric", "entries": [], "java": { "memoryMb": memory },
            })
        };
        let many = json!({
            "schema": 1, "name": "A", "loader": "fabric", "entries": [],
            "java": { "extraArgs": vec!["-server"; MOST_OPTIONS + 1] },
        });
        let nothing =
            json!({ "schema": 1, "name": "A", "loader": "fabric", "entries": [], "java": null });
        let root = with(&[
            ("a.json", &java(1024).to_string()),
            ("b.json", &java(2048).to_string()),
            ("broken.json", "{"),
            ("many.json", &many.to_string()),
            ("nothing.json", &nothing.to_string()),
        ]);
        let ids = [
            "b", "gone", "broken", "many", "nothing", "../b", "a", "b", "B",
        ]
        .map(str::to_owned);

        let (said, faults) = java_of(root.path(), &ids);

        let said: Vec<_> = said
            .iter()
            .map(|(id, java)| (id.as_str(), java.memory_mb))
            .collect();
        assert_eq!(said, [("b", Some(2048)), ("a", Some(1024))]);
        assert_eq!(faults.len(), 2, "{faults:?}");
        assert_eq!(find(root.path()).unwrap().unusable.len(), 2);
    }

    #[test]
    fn a_preset_says_what_it_wants_of_fabric_and_whether_it_brings_anything() {
        let says = |kinds: &[Kind], memory_mb: Option<u32>| {
            let mut preset = Preset::new("A", LoaderKind::Fabric);
            KeptJava::change(&mut preset.java, |java| java.memory_mb = memory_mb);
            preset.entries = kinds
                .iter()
                .map(|&kind| Entry {
                    kind,
                    ..Entry::new(SourceId::Modrinth, "one")
                })
                .collect();
            let seen = seen(Saved {
                id: "a".into(),
                preset,
            });
            (seen.fabric, seen.brings)
        };
        let (pack, shader, data) = (Kind::ResourcePack, Kind::ShaderPack, Kind::DataPack);
        for (kinds, expected) in [
            (&[][..], (FabricFor::Nothing, false)),
            (&[data], (FabricFor::Nothing, false)),
            (&[data, pack], (FabricFor::Nothing, true)),
            (&[pack, shader], (FabricFor::Used, true)),
            (&[Kind::Mod], (FabricFor::Needed, true)),
            (&[shader, Kind::Mod], (FabricFor::Needed, true)),
        ] {
            assert_eq!(says(kinds, None), expected, "{kinds:?}");
        }
        for kinds in [&[][..], &[data]] {
            assert_eq!(says(kinds, Some(4096)), (FabricFor::Nothing, true));
        }
    }

    #[test]
    fn the_player_begins_a_preset_and_changes_it() {
        let root = with(&[]);
        let root_of = root.path();
        let made = begin(root_of, "  My mods ", vec![]).unwrap();
        assert_eq!((&*made.id, &*made.preset.name), ("my-mods", "My mods"));
        let change = |wanted| change_one(root_of, "my-mods", wanted).map(seen);

        change(PresetChange::Name("Building".into())).unwrap();
        change(PresetChange::Builds(Stage::Beta)).unwrap();
        let mut sodium = Entry::new(SourceId::Modrinth, "AANobbMI");
        sodium.slug = Some("sodium".into());
        add(root_of, "my-mods", sodium.clone()).unwrap();
        add(root_of, "my-mods", sodium).unwrap();
        let added = add(
            root_of,
            "my-mods",
            Entry::new(SourceId::Modrinth, "gvQqBUqZ"),
        );
        let entry = |project: &str, short: Option<&str>| EntrySeen {
            project: project.into(),
            kind: Kind::Mod,
            short: short.map(Into::into),
        };
        let expected = PresetSeen {
            id: "my-mods".into(),
            name: "Building".into(),
            builds: Stage::Beta,
            java: PresetJava::default(),
            entries: vec![entry("AANobbMI", Some("sodium")), entry("gvQqBUqZ", None)],
            fabric: FabricFor::Needed,
            brings: true,
        };
        assert_eq!(seen(added.unwrap()), expected);
        assert_eq!(PresetsSeen::from(find(root_of).unwrap()).all, [expected]);

        // A text that is too long is refused, and not cut.
        for wanted in [
            PresetChange::Name(" ".into()),
            PresetChange::Name("a".repeat(LONGEST_NAME + 1)),
        ] {
            let error = change(wanted).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput);
        }
        assert_eq!(file(&root, "my-mods.json")["name"], "Building");
        for name in ["", "\u{200b}"] {
            assert!(begin(root_of, name, vec![]).is_err());
            assert!(duplicate(root_of, "my-mods", name).is_err());
        }
        assert_eq!(find(root_of).unwrap().all.len(), 1);
    }

    #[test]
    fn a_mod_and_a_data_pack_of_the_same_project_are_taken_out_one_by_one() {
        let project = "OCf6QSF2";
        let mut written = written();
        written["entries"] = json!([
            { "source": "modrinth", "project": project },
            { "source": "modrinth", "project": project, "kind": "datapack" },
            { "source": "modrinth", "project": "AANobbMI" },
        ]);
        let root = with(&[("mine.json", &written.to_string())]);
        let without = |kind| {
            let project = project.to_owned();
            let changed = change_one(root.path(), "mine", PresetChange::Remove { project, kind });
            let entries = changed.unwrap().preset.entries.into_iter();
            entries
                .map(|one| (one.project, one.kind))
                .collect::<Vec<_>>()
        };
        let other = ("AANobbMI".to_owned(), Kind::Mod);
        let pack = (project.to_owned(), Kind::DataPack);
        assert_eq!(without(Kind::Mod), [pack, other.clone()]);
        assert_eq!(without(Kind::DataPack), [other]);
    }

    #[test]
    fn a_copy_has_all_that_the_file_says_and_the_other_stays() {
        let root = with(&[("mine.json", &written().to_string())]);
        let copy = duplicate(root.path(), "mine", "Mine copy").unwrap();
        assert_eq!(copy.id, "mine-copy");
        let mut expected = file(&root, "mine.json");
        expected["name"] = json!("Mine copy");
        assert_eq!(file(&root, "mine-copy.json"), expected);
        assert_eq!(file(&root, "mine.json")["name"], written()["name"]);
        let error = duplicate(root.path(), "nobody", "Mine").unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn a_deleted_preset_goes_into_the_recycle_bin_also_when_it_is_damaged() {
        let root = with(&[("mine.json", &written().to_string()), ("bad.json", "{")]);
        let bin: Recycler = Box::new(|file| fs::remove_file(file));
        let full: Recycler = Box::new(|_| Err(io::Error::other("the bin is full")));
        let error = delete(root.path(), "mine", &full).unwrap_err();
        assert_eq!(error.code, ErrorCode::Storage);
        for id in ["mine", "bad"] {
            assert!(
                root.path()
                    .join(FOLDER)
                    .join(format!("{id}.json"))
                    .is_file()
            );
            delete(root.path(), id, &bin).unwrap();
        }
        assert_eq!(find(root.path()).unwrap(), Presets::default());
        fs::write(root.path().join("settings.json"), "{}").unwrap();
        for id in ["mine", "../settings", ""] {
            let error = delete(root.path(), id, &bin).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput, "{id}");
        }
        assert!(root.path().join("settings.json").is_file());
    }
}
