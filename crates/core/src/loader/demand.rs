//! What the mods of an instance ask of Fabric's loader. Each mod says in its `fabric.mod.json` which
//! versions of the loader it runs with. Only what is too old for a mod is looked for here: the game itself
//! stops with an error when anything else does not fit.

use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use specta::Type;

use crate::content::about::{About, shown};
use crate::content::folder::is_on;
use crate::content::version::Version;

/// The name of the loader among what a mod depends on.
const LOADER: &str = "fabricloader";

/// The mods that ask for a newer loader than the instance has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LoaderTooOld {
    /// Their names, in the order of the alphabet.
    pub mods: Vec<String>,
    /// The oldest version of the loader that is new enough for all of them.
    pub needed: String,
}

/// Looks into the mods of a folder that are turned on. One that cannot be read says nothing, and neither
/// does a version that is written in a way nobody knows. It blocks.
pub(crate) fn too_old(mods: &Path, loader: &str) -> Option<LoaderTooOld> {
    let loader = Version::read(loader)?;
    let files = fs::read_dir(mods).ok()?.flatten().map(|entry| entry.path());
    let mut asking: Vec<(String, Version)> = files
        .filter(|file| is_on(file))
        .filter_map(|file| {
            let about = About::read(&file)?;
            let needed = least(about.depends.get(LOADER)?)?;
            (needed > loader).then(|| (name_of(&about, &file), needed))
        })
        .collect();
    asking.sort_by_cached_key(|(name, _)| name.to_lowercase());
    let needed = asking.iter().map(|(_, needed)| needed).max()?.to_string();
    let mods = asking.into_iter().map(|(name, _)| name).collect();
    Some(LoaderTooOld { mods, needed })
}

/// What the player reads for a mod, in a sentence with others.
fn name_of(about: &About, file: &Path) -> String {
    let file = file.file_name().unwrap_or_default().to_string_lossy();
    about.name().unwrap_or_else(|| shown(&file))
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

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::content::about::tests::a_mod;
    use crate::content::about::{LARGEST, LONGEST_NAME};
    use crate::content::version::LONGEST_VERSION;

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
    fn the_name_of_a_file_has_no_sign_that_nobody_sees() {
        let depends = json!({ LOADER: ">=0.20.0" });
        let nameless = a_mod(&json!({ "depends": depends }).to_string());
        let mods = folder(&[("la\u{202e}mps.jar", nameless)]);
        assert_eq!(
            too_old(mods.path(), "0.1.0"),
            found(&["lamps.jar"], "0.20.0")
        );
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
        assert_eq!(least(&json!("*")), Version::read("0"));
    }
}
