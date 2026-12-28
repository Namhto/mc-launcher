//! What the mods of an instance ask of Fabric's loader. Each mod says in its `fabric.mod.json` which
//! versions of the loader it runs with. Only what is too old for a mod is looked for here: the game itself
//! stops with an error when anything else does not fit.

use std::fmt::{self, Display, Formatter};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use zip::ZipArchive;

use crate::instance::is_invisible;

/// The file in the archive of a mod that describes it.
const ABOUT: &str = "fabric.mod.json";

/// The name of the loader among what a mod depends on.
const LOADER: &str = "fabricloader";

/// The most bytes that a description is read to. One of the largest there are has some 20 kB.
const LARGEST: u64 = 1024 * 1024;

/// How many letters of the name of a mod the player gets to see.
const LONGEST_NAME: usize = 60;

/// The most signs that a version has. What is longer is none.
const LONGEST_VERSION: usize = 60;

/// The mods that ask for a newer loader than the instance has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LoaderTooOld {
    /// Their names, in the order of the alphabet.
    pub mods: Vec<String>,
    /// The oldest version of the loader that is new enough for all of them.
    pub needed: String,
}

/// What a mod says about itself.
#[derive(Deserialize)]
struct About {
    #[serde(default)]
    id: String,
    name: Option<String>,
    #[serde(default)]
    depends: Map<String, Value>,
}

/// Looks into the mods of a folder that are turned on. One that cannot be read says nothing, and neither
/// does a version that is written in a way nobody knows. It blocks.
pub(crate) fn too_old(mods: &Path, loader: &str) -> Option<LoaderTooOld> {
    let loader = Version::read(loader)?;
    let files = fs::read_dir(mods).ok()?.flatten().map(|entry| entry.path());
    let is_mod = |file: &Path| {
        let ending = file.extension().and_then(|ending| ending.to_str());
        ending.is_some_and(|ending| ending.eq_ignore_ascii_case("jar"))
    };
    let mut asking: Vec<(String, Version)> = files
        .filter(|file| is_mod(file))
        .filter_map(|file| {
            let about = about(&file)?;
            let needed = least(about.depends.get(LOADER)?)?;
            (needed > loader).then(|| (name_of(&about, &file), needed))
        })
        .collect();
    asking.sort_by_cached_key(|(name, _)| name.to_lowercase());
    let needed = asking.iter().map(|(_, needed)| needed).max()?.to_string();
    let mods = asking.into_iter().map(|(name, _)| name).collect();
    Some(LoaderTooOld { mods, needed })
}

/// Reads the description of a mod out of its archive, which comes from anybody.
fn about(file: &Path) -> Option<About> {
    let mut archive = ZipArchive::new(File::open(file).ok()?).ok()?;
    let mut content = Vec::new();
    let entry = archive.by_name(ABOUT).ok()?;
    entry.take(LARGEST).read_to_end(&mut content).ok()?;
    // Fabric reads a text that goes over several lines, which JSON does not have.
    for byte in &mut content {
        if byte.is_ascii_control() {
            *byte = b' ';
        }
    }
    serde_json::from_slice(&content).ok()
}

/// What the player reads for a mod.
fn name_of(about: &About, file: &Path) -> String {
    let file = file.file_name().unwrap_or_default().to_string_lossy();
    let names = [about.name.as_deref().unwrap_or_default(), &about.id, &file];
    let clean = |name: &str| -> String {
        let shown = name.chars();
        let shown = shown.filter(|sign| !sign.is_control() && !is_invisible(*sign));
        let shown: String = shown.collect();
        shown.trim().chars().take(LONGEST_NAME).collect()
    };
    let mut names = names.into_iter().map(clean);
    names.find(|name| !name.is_empty()).unwrap_or_default()
}

/// The oldest version that a mod can run with, when it says one. A list has several ways to fit, and one of
/// them is enough.
fn least(asked: &Value) -> Option<Version> {
    match asked {
        Value::String(asked) => least_of_all(asked),
        Value::Array(ways) => {
            let ways: Option<Vec<Version>> = ways
                .iter()
                .map(|way| way.as_str().and_then(least_of_all))
                .collect();
            ways?.into_iter().min()
        }
        _ => None,
    }
}

/// The same for conditions that have to hold together: ">=0.15.0 <0.17.0".
fn least_of_all(asked: &str) -> Option<Version> {
    asked.split_whitespace().filter_map(least_of_one).max()
}

fn least_of_one(condition: &str) -> Option<Version> {
    if condition.starts_with('<') {
        return None;
    }
    let version = Version::read(condition.trim_start_matches(['>', '=', '^', '~']))?;
    let is_above = condition.starts_with('>') && !condition.starts_with(">=");
    Some(if is_above { version.next() } else { version })
}

/// A version as Fabric writes them: numbers with points between them, "-beta.1" for one that comes before
/// the version, and "+build.3" for a build, which says nothing about what is newer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    /// Without the zeros at the end: 0.15 and 0.15.0 are the same.
    numbers: Vec<u64>,
    /// The version itself is newer than all that come before it.
    is_out: bool,
    before: Vec<Part>,
}

/// A part of what stands behind the hyphen. A number is older than a word.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

impl Version {
    /// Anything else than a version is none: the player reads it, and anybody can have written it.
    fn read(text: &str) -> Option<Self> {
        let fits = |sign: char| sign.is_ascii_alphanumeric() || ".-+_*".contains(sign);
        if text.len() > LONGEST_VERSION || !text.chars().all(fits) {
            return None;
        }
        let text = text.split('+').next()?;
        let (numbers, before) = match text.split_once('-') {
            Some((numbers, before)) => (numbers, Some(before)),
            None => (text, None),
        };
        let number = |part: &str| match part {
            // Any number will do.
            "x" | "X" | "*" => Some(0),
            _ => part.parse().ok(),
        };
        let numbers: Vec<u64> = numbers.split('.').map(number).collect::<Option<_>>()?;
        let parts = before.unwrap_or_default().split('.');
        let part = |part: &str| match part.parse() {
            Ok(number) => Part::Number(number),
            Err(_) => Part::Word(part.to_owned()),
        };
        Some(Self::of(
            numbers,
            before.is_none(),
            parts.filter(|part| !part.is_empty()).map(part).collect(),
        ))
    }

    fn of(mut numbers: Vec<u64>, is_out: bool, before: Vec<Part>) -> Self {
        while numbers.last() == Some(&0) {
            numbers.pop();
        }
        Self {
            numbers,
            is_out,
            before,
        }
    }

    /// The oldest one that is newer. For one that comes before a version it is the version itself, which can be
    /// too much: nobody writes that they need more than a beta, and the player gets a version that is there.
    fn next(self) -> Self {
        let mut numbers = self.numbers;
        numbers.resize(numbers.len().max(3), 0);
        if self.is_out
            && let Some(last) = numbers.last_mut()
        {
            *last = last.saturating_add(1);
        }
        Self::of(numbers, true, Vec::new())
    }
}

impl Display for Version {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let mut numbers = self.numbers.clone();
        numbers.resize(numbers.len().max(3), 0);
        let numbers: Vec<String> = numbers.iter().map(u64::to_string).collect();
        write!(out, "{}", numbers.join("."))?;
        for (at, part) in self.before.iter().enumerate() {
            let sign = if at == 0 { '-' } else { '.' };
            match part {
                Part::Number(number) => write!(out, "{sign}{number}")?,
                Part::Word(word) => write!(out, "{sign}{word}")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use serde_json::json;
    use tempfile::TempDir;
    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;

    /// A mod with this description.
    fn a_mod(about: &str) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(ABOUT, SimpleFileOptions::default())
            .unwrap();
        archive.write_all(about.as_bytes()).unwrap();
        archive.finish().unwrap().into_inner()
    }

    fn asks(name: &str, loader: Value) -> Vec<u8> {
        let depends = json!({ "minecraft": "*", LOADER: loader });
        a_mod(&json!({ "id": name.to_lowercase(), "name": name, "depends": depends }).to_string())
    }

    fn folder(files: &[(&str, Vec<u8>)]) -> TempDir {
        let folder = TempDir::new().unwrap();
        for (name, content) in files {
            fs::write(folder.path().join(name), content).unwrap();
        }
        folder
    }

    fn found(mods: &[&str], needed: &str) -> Option<LoaderTooOld> {
        Some(LoaderTooOld {
            mods: mods.iter().map(ToString::to_string).collect(),
            needed: needed.to_owned(),
        })
    }

    #[test]
    fn the_mods_that_need_a_newer_loader_are_named() {
        let mods = folder(&[
            ("a.jar", asks("Zoom", json!(">=0.17.0"))),
            ("b.JAR", asks("Capes", json!(">=0.16.9"))),
            ("c.jar", asks("Lamps", json!(">=0.16.0"))),
            ("d.jar.disabled", asks("Off", json!(">=0.20.0"))),
            ("e.txt", asks("Text", json!(">=0.20.0"))),
        ]);
        let too_old = |loader| too_old(mods.path(), loader);
        assert_eq!(too_old("0.16.0"), found(&["Capes", "Zoom"], "0.17.0"));
        assert_eq!(too_old("0.16.10+build.4"), found(&["Zoom"], "0.17.0"));
        assert_eq!(too_old("0.17.0"), None);
        assert_eq!(too_old("a version of another kind"), None);
        assert_eq!(super::too_old(&mods.path().join("none"), "0.1.0"), None);
    }

    #[test]
    fn what_cannot_be_read_says_nothing() {
        let without = a_mod(r#"{ "id": "without" }"#);
        let odd = a_mod(r#"{ "id": "odd", "depends": { "fabricloader": 7 } }"#);
        let mods = folder(&[
            ("no-archive.jar", b"no archive".to_vec()),
            ("no-json.jar", a_mod("{")),
            ("without.jar", without),
            ("odd.jar", odd),
        ]);
        fs::create_dir(mods.path().join("folder.jar")).unwrap();
        assert_eq!(too_old(mods.path(), "0.1.0"), None);
    }

    #[test]
    fn no_more_of_a_description_is_read_than_a_mod_can_need() {
        let depends = r#""depends": { "fabricloader": ">=0.17.0" }"#;
        let filled = |spaces| format!(r#"{{ "name": "Zoom", {depends}{} }}"#, " ".repeat(spaces));
        let room = usize::try_from(LARGEST).unwrap() - filled(0).len();
        for (spaces, expected) in [(room, found(&["Zoom"], "0.17.0")), (room + 1, None)] {
            let mods = folder(&[("a.jar", a_mod(&filled(spaces)))]);
            assert_eq!(too_old(mods.path(), "0.16.0"), expected);
        }
    }

    #[test]
    fn a_mod_without_a_name_has_its_id_or_the_one_of_its_file() {
        let depends = r#""depends": { "fabricloader": ">=0.17.0" }"#;
        let long = "x".repeat(LONGEST_NAME + 1);
        for (about, name) in [
            (format!(r#"{{ "id": "lamps", {depends} }}"#), "lamps"),
            (format!(r#"{{ "name": " ", {depends} }}"#), "a.jar"),
            (
                format!(r#"{{ "id": "lamps", "name": "\u200b", {depends} }}"#),
                "lamps",
            ),
            // Over two lines, as some mods have it, and with a sign that no screen shows.
            (
                format!("{{ \"name\": \"Two\nli\\u202Enes\\u0007\", {depends} }}"),
                "Two lines",
            ),
            (format!(r#"{{ "name": "{long}", {depends} }}"#), &long[1..]),
        ] {
            let mods = folder(&[("a.jar", a_mod(&about))]);
            assert_eq!(too_old(mods.path(), "0.16.0"), found(&[name], "0.17.0"));
        }
    }

    #[test]
    fn every_way_to_ask_is_understood() {
        for (asked, needed) in [
            (json!(">=0.15.0"), Some("0.15.0")),
            (json!("0.15"), Some("0.15.0")),
            (json!("=0.15.2+build.7"), Some("0.15.2")),
            (json!("~0.15.1"), Some("0.15.1")),
            (json!("^0.15.1"), Some("0.15.1")),
            (json!("0.15.x"), Some("0.15.0")),
            (json!(">0.15"), Some("0.15.1")),
            (json!(">0.15.9-beta.2"), Some("0.15.9")),
            (json!(">=0.15.0-beta.2"), Some("0.15.0-beta.2")),
            (json!(">=0.14.0 >=0.15.3 <0.17.0"), Some("0.15.3")),
            (json!([">=0.16.0", "0.15.7"]), Some("0.15.7")),
            // Either way is enough, and one of them takes every version.
            (json!([">=0.16.0", "<0.12.0"]), None),
            (json!("<=0.15.0"), None),
            (json!("latest"), None),
            (json!(">=0.17.0-\u{202e}beta"), None),
            (
                json!(format!(">=0.17.0-{}", "x".repeat(LONGEST_VERSION))),
                None,
            ),
            (json!([]), None),
            (json!(null), None),
        ] {
            let least = least(&asked).map(|version| version.to_string());
            assert_eq!(least.as_deref(), needed, "{asked}");
        }
        assert_eq!(least(&json!("*")).unwrap().numbers, [0_u64; 0]);
    }

    #[test]
    fn versions_have_an_order() {
        let order = [
            "0.4.0+build.121",
            "0.9.3",
            "0.15.0-",
            "0.15.0-1",
            "0.15.0-beta.2",
            "0.15.0-beta.10",
            "0.15.0",
            "0.15.0.1",
            "0.15.1",
            "1",
        ];
        let read: Vec<Version> = order.iter().filter_map(|one| Version::read(one)).collect();
        assert_eq!(read.len(), order.len());
        assert!(read.is_sorted_by(|one, next| one < next));
        assert_eq!(Version::read("0.15"), Version::read("0.15.0+build.1"));
    }
}
