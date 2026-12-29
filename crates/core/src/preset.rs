//! The presets: lists of projects that the player likes to have together. A preset names no version of the
//! game and holds no files, so one serves every version; what it means for one is worked out when it is
//! applied. Each is a file in `presets/`, and its name without the ending is the ID: nothing is kept about it
//! elsewhere, so the list is right whatever was done to the files meanwhile.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::content::modrinth::{is_id, is_slug};
use crate::content::{Kind, SourceId, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::ids::ids;
use crate::loader::LoaderKind;
use crate::meta::description::is_file_name;
use crate::signs::on_one_line;
use crate::store::{self, Document};
use crate::text::say;

/// Where the presets are, inside the data folder.
pub(crate) const FOLDER: &str = "presets";

const ENDING: &str = ".json";

/// The ID of a preset whose name has nothing that could go into one.
const UNNAMED: &str = "preset";

/// The content of the file of a preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    /// What the player calls it.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The loader that its mods are for.
    pub loader: LoaderKind,
    /// The least finished builds that are taken without a question.
    #[serde(default = "releases")]
    pub builds: Stage,
    pub entries: Vec<Entry>,
    /// What this launcher does not know, such as the settings of a later one. A change leaves it alone.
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusablePreset {
    /// The name of its file without the ending, which is all that is known about it.
    pub id: String,
    pub problem: Error,
}

/// What a look at the folder found, in the order of the names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Presets {
    pub all: Vec<Saved>,
    pub unusable: Vec<UnusablePreset>,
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
    /// One without entries, for the newest finished builds.
    pub fn new(name: impl Into<String>, loader: LoaderKind) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            loader,
            builds: releases(),
            entries: Vec::new(),
            rest: Map::new(),
        }
    }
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

    /// What is wrong with it. A preset can come from somebody else, and the IDs go into addresses.
    fn fault(&self) -> Option<String> {
        if !matches!(self.kind, Kind::Mod | Kind::DataPack) {
            return Some(format!("a preset has no {:?}", self.kind));
        }
        if !is_id(&self.project) {
            return Some(format!("{:?} is no ID of a project", self.project));
        }
        let version = self.version.as_ref().filter(|id| !is_id(id));
        let version = version.map(|id| format!("{id:?} is no ID of a version"));
        let slug = self.slug.as_ref().filter(|slug| !is_slug(slug));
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
        match one(root, &id) {
            Ok(preset) => found.all.push(Saved { id, preset }),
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
    let path = file_of(root, id)?;
    let mut preset: Preset = store::read(&path)?.ok_or_else(|| gone(id))?;
    if let Some(fault) = preset.entries.iter().find_map(Entry::fault) {
        return Err(store::damaged(&path, fault));
    }
    // A project that somebody wrote down twice is wanted once, as it stands there first.
    let mut seen = HashSet::new();
    let entries = &mut preset.entries;
    entries.retain(|one| seen.insert((one.source, one.kind, one.project.clone())));
    preset.name = on_one_line(&preset.name);
    preset.description = on_one_line(&preset.description);
    // Only a file that was changed by hand has no name.
    if preset.name.is_empty() {
        id.clone_into(&mut preset.name);
    }
    Ok(preset)
}

/// Saves a new preset under an ID that nothing else has. It blocks.
pub fn create(root: &Path, preset: Preset) -> Result<Saved> {
    let _alone = alone();
    let folder = root.join(FOLDER);
    // The player may have taken the folder away.
    fs::create_dir_all(&folder).map_err(|error| store::not_saved(&folder, error))?;
    for id in ids(&preset.name, UNNAMED) {
        let path = file_of(root, &id)?;
        // A link that leads nowhere has the name too.
        if fs::symlink_metadata(&path).is_err() {
            store::write(&path, &preset)?;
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
    store::write(&file_of(root, id)?, &preset)?;
    Ok(preset)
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
        preset.description = "Performance and small comforts".into();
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
        expected.as_object_mut().unwrap().remove("java");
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
            ("kind", "shaderpack"),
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
}
