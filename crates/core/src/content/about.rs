//! What a mod for Fabric says about itself, in the file `fabric.mod.json` of its archive.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::iter;
use std::path::Path;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use zip::ZipArchive;

use super::picture;
use super::version::Version;
use crate::signs::{is_unseen, on_one_line};

/// The file in the archive of a mod that describes it.
const ABOUT: &str = "fabric.mod.json";

/// The most bytes that a description is read to. One of the largest there are has some 20 kB.
pub(crate) const LARGEST: u64 = 1024 * 1024;

/// How many letters of a name, an ID or a version the player gets to see.
pub(crate) const LONGEST_NAME: usize = 60;

/// How many letters of what it does.
const LONGEST_LINE: usize = 120;

/// How many IDs a mod has at most, and how many bytes one has. The IDs of Fabric have 64 letters at most.
const MOST_IDS: usize = 100;
pub(crate) const LONGEST_ID: usize = 256;

/// The ID of the loader, among what a mod depends on.
pub(crate) const LOADER: &str = "fabricloader";

/// How much of the mods that are packed into a mod is read, and how deep they are packed. Fabric API has some 50
/// of them in one step, with 2 MB.
const MOST_INSIDE: u64 = 256 * 1024 * 1024;
const MOST_MODS_INSIDE: usize = 1000;
const DEEPEST: usize = 5;

/// The words of its authors, who can be anybody. What the player reads of it goes
/// through [`shown`] or [`on_one_line`].
#[derive(Deserialize)]
pub(crate) struct About {
    #[serde(default)]
    id: String,
    name: Option<String>,
    #[serde(default)]
    version: Value,
    #[serde(default)]
    description: Value,
    #[serde(default)]
    pub depends: Map<String, Value>,
    /// The mods that it does not run with, and in which versions.
    #[serde(default)]
    breaks: Value,
    /// The other IDs that it stands for.
    #[serde(default)]
    provides: Value,
    #[serde(default)]
    environment: Value,
    /// The mods that are packed into it.
    #[serde(default)]
    jars: Value,
    /// The path of its icon in the archive, or one for each of several widths.
    #[serde(default)]
    icon: Value,
    /// How many bytes the description has.
    #[serde(skip)]
    size: u64,
}

/// A mod has a description, and nobody can read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unreadable;

/// A mod that is packed into another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Packed {
    /// All IDs by which others know it.
    pub ids: Vec<String>,
    pub name: String,
    pub version: Option<Version>,
}

/// The mods that are packed into one.
#[derive(Debug, Default)]
pub(crate) struct Inside {
    pub mods: Vec<Packed>,
    /// Whether all of them could be read. The first that could not be ends the look.
    pub is_all: bool,
    read: u64,
    files: usize,
}

/// How wide an icon is drawn at most, in the pixels of a screen that shows everything twice as large.
const WIDTH_OF_AN_ICON: u32 = 72;

/// The icon in the archive of a mod. It can be anything that has the size of a picture.
pub(crate) fn icon_in(file: &Path) -> Option<Vec<u8>> {
    let mut archive = ZipArchive::new(File::open(file).ok()?).ok()?;
    let about = About::of(&mut archive)?.ok()?;
    let entry = archive.by_name(about.icon()?).ok()?;
    let mut content = Vec::new();
    // One byte more shows that it is too large.
    let read = entry
        .take(picture::LARGEST as u64 + 1)
        .read_to_end(&mut content);
    read.ok().map(|_| content)
}

impl About {
    /// Reads the description of a mod out of its archive, which comes from anybody.
    pub fn read(file: &Path) -> Option<Self> {
        Self::look(file)?.ok()
    }

    /// The same, and says when there is a description that cannot be read.
    pub fn look(file: &Path) -> Option<Result<Self, Unreadable>> {
        Self::of(&mut ZipArchive::new(File::open(file).ok()?).ok()?)
    }

    fn of(archive: &mut ZipArchive<impl Read + Seek>) -> Option<Result<Self, Unreadable>> {
        let mut content = Vec::new();
        let entry = archive.by_name(ABOUT).ok()?;
        if entry.take(LARGEST).read_to_end(&mut content).is_err() {
            return Some(Err(Unreadable));
        }
        let size = content.len() as u64;
        Some(from_json(content).map(|about| Self { size, ..about }))
    }

    /// The path of its icon: of several the smallest that is wide enough, or else the widest.
    fn icon(&self) -> Option<&str> {
        let Some(icons) = self.icon.as_object() else {
            return self.icon.as_str();
        };
        let icons = icons.iter();
        let icons = icons.filter_map(|(width, path)| Some((width.parse().ok()?, path.as_str()?)));
        let best = icons.min_by_key(|(width, _): &(u32, &str)| {
            let is_small = *width < WIDTH_OF_AN_ICON;
            let missing = WIDTH_OF_AN_ICON.saturating_sub(*width);
            (is_small, missing, *width)
        });
        best.map(|(_, path)| path)
    }

    /// The IDs by which others know it, as they are written, its own first. Without one of its own it has none.
    pub fn ids(&self) -> Vec<String> {
        let others = self.provides.as_array().into_iter().flatten();
        let ids = iter::once(self.id.as_str()).chain(others.filter_map(Value::as_str));
        let mut seen = HashSet::new();
        let ids = ids.filter(|id| id.len() <= LONGEST_ID && seen.insert(*id));
        match self.id.is_empty() || self.id.len() > LONGEST_ID {
            true => Vec::new(),
            false => ids.take(MOST_IDS).map(str::to_owned).collect(),
        }
    }

    /// What it does not run with, and in which versions.
    pub fn breaks(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.breaks.as_object().into_iter().flatten()
    }

    /// Whether the loader passes it over in the game of a player.
    pub fn is_for_a_server(&self) -> bool {
        self.environment.as_str() == Some("server")
    }

    /// Whether it is for what the player sees alone. No world has anything of it, or a server would need it too.
    pub fn is_for_a_player(&self) -> bool {
        self.environment.as_str() == Some("client")
    }

    /// The mods that are packed into this one, whose file it is. The loader loads them as well, when they are such
    /// that `runs`.
    pub fn inside(&self, file: &Path, runs: &dyn Fn(&Self) -> bool) -> Inside {
        let mut inside = Inside {
            is_all: true,
            ..Inside::default()
        };
        let archive = File::open(file).ok();
        match archive.and_then(|file| ZipArchive::new(file).ok()) {
            Some(mut archive) => self.look_inside(&mut archive, 1, runs, &mut inside),
            None => inside.is_all = false,
        }
        inside
    }

    fn look_inside(
        &self,
        archive: &mut ZipArchive<impl Read + Seek>,
        depth: usize,
        runs: &dyn Fn(&Self) -> bool,
        inside: &mut Inside,
    ) {
        let jars = self.jars.as_array().into_iter().flatten();
        // One that is named again is the same.
        let mut seen = HashSet::new();
        let jars = jars.filter_map(|jar| jar["file"].as_str());
        for name in jars.filter(|name| seen.insert(*name)) {
            inside.files += 1;
            if inside.files > MOST_MODS_INSIDE || depth > DEEPEST {
                inside.is_all = false;
                return;
            }
            let mut content = Vec::new();
            let room = MOST_INSIDE.saturating_sub(inside.read);
            let read = archive.by_name(name).ok().and_then(|entry| {
                let read = entry.take(room + 1).read_to_end(&mut content).ok()?;
                u64::try_from(read).ok()
            });
            let Some(read) = read.filter(|read| *read <= room) else {
                inside.is_all = false;
                return;
            };
            inside.read += read;
            let Ok(mut archive) = ZipArchive::new(Cursor::new(content)) else {
                inside.is_all = false;
                return;
            };
            match Self::of(&mut archive) {
                Some(Ok(about)) => {
                    inside.read += about.size;
                    // Without it those that are packed into it are not there either.
                    if runs(&about) {
                        inside.mods.push(Packed {
                            ids: about.ids(),
                            name: about.name().unwrap_or_default(),
                            version: Version::read(&about.version()),
                        });
                        about.look_inside(&mut archive, depth + 1, runs, inside);
                    }
                }
                Some(Err(Unreadable)) => inside.is_all = false,
                // A library that is no mod has none.
                None => {}
            }
            if !inside.is_all {
                return;
            }
        }
    }

    /// Its ID, for the player to read. It can be empty.
    pub fn id(&self) -> String {
        shown(&self.id)
    }

    /// Its version, in whatever form its authors write one. It can be empty.
    pub fn version(&self) -> String {
        shown(self.version.as_str().unwrap_or_default())
    }

    /// What it does, on one line. It can be empty.
    pub fn description(&self) -> String {
        line_of(self.description.as_str().unwrap_or_default())
    }

    /// Its name, else its ID, when it says one of them.
    pub fn name(&self) -> Option<String> {
        let names = [shown(self.name.as_deref().unwrap_or_default()), self.id()];
        names.into_iter().find(|name| !name.is_empty())
    }

    /// What the player reads for a mod, in a sentence with others. One without a name has that of its file.
    pub fn name_in(&self, file: &Path) -> String {
        let file = file.file_name().unwrap_or_default().to_string_lossy();
        self.name().unwrap_or_else(|| shown(&file))
    }
}

/// Reads the JSON of anybody as widely as Fabric and the game do.
pub(super) fn from_json<T: DeserializeOwned>(
    mut content: Vec<u8>,
) -> std::result::Result<T, Unreadable> {
    // They read a text that goes over several lines, which JSON does not have.
    for byte in &mut content {
        if byte.is_ascii_control() {
            *byte = b' ';
        }
    }
    // So do they one that begins with a byte order mark.
    let content = content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&content);
    serde_json::from_slice(content).map_err(|_| Unreadable)
}

/// What something does, on one line that is not too long.
pub(super) fn line_of(text: &str) -> String {
    let text = on_one_line(text);
    match text.char_indices().nth(LONGEST_LINE) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}

/// The whole text without the signs that nobody can see.
pub(crate) fn seen(text: &str) -> String {
    let seen: String = text.chars().filter(|sign| !is_unseen(*sign)).collect();
    seen.trim().to_owned()
}

/// A short text without the signs that nobody can see.
pub(crate) fn shown(text: &str) -> String {
    seen(text).chars().take(LONGEST_NAME).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::io::{Cursor, Write};

    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;

    /// A mod with this description.
    pub fn a_mod(about: &str) -> Vec<u8> {
        a_mod_with(about, &[])
    }

    /// A mod with this description, and with more files.
    pub fn a_mod_with(about: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in [&[(ABOUT, about.as_bytes())], files].concat() {
            let options = SimpleFileOptions::default();
            archive.start_file(name, options).unwrap();
            archive.write_all(content).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn the_icon_of_a_mod_is_the_one_that_fits_best() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jar");
        let files: [(&str, &[u8]); 4] = [
            ("16.png", b"small"),
            ("64.png", b"nearly"),
            ("assets/128.png", b"enough"),
            ("512.png", b"large"),
        ];
        for (says, expected) in [
            (r#""assets/128.png""#, Some("enough")),
            (
                r#"{ "512": "512.png", "128": "assets/128.png", "16": "16.png" }"#,
                Some("enough"),
            ),
            (r#"{ "16": "16.png", "64": "64.png" }"#, Some("nearly")),
            (r#"{ "wide": "512.png", "16": 7 }"#, None),
            (r#""gone.png""#, None),
            (r#""../../a.png""#, None),
            ("null", None),
            ("7", None),
        ] {
            let about = format!(r#"{{ "id": "lamps", "icon": {says} }}"#);
            fs::write(&file, a_mod_with(&about, &files)).unwrap();
            let icon = icon_in(&file);
            assert_eq!(icon.as_deref(), expected.map(str::as_bytes), "{says}");
        }
        assert_eq!(icon_in(&folder.path().join("none.jar")), None);
    }

    #[test]
    fn of_a_huge_icon_no_more_is_read_than_shows_that_it_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jar");
        let huge = vec![0; 4 * picture::LARGEST];
        let about = r#"{ "id": "lamps", "icon": "a.png" }"#;
        fs::write(&file, a_mod_with(about, &[("a.png", &huge)])).unwrap();
        assert_eq!(icon_in(&file).unwrap().len(), picture::LARGEST + 1);
    }

    #[test]
    fn what_a_mod_does_is_one_line() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jar");
        let long = "ab ".repeat(LONGEST_LINE);
        let cut = format!("{}ab…", "ab ".repeat(LONGEST_LINE / 3 - 1));
        for (says, expected) in [
            (r#""Lamps\n  for\tyou\u202e. ""#, "Lamps for you."),
            (&format!("\"{long}\""), &cut),
            ("7", ""),
            ("null", ""),
        ] {
            let about = format!(r#"{{ "id": "lamps", "description": {says} }}"#);
            fs::write(&file, a_mod(&about)).unwrap();
            assert_eq!(About::read(&file).unwrap().description(), expected);
        }
    }

    #[test]
    fn a_mod_says_what_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.jar.disabled");
        let long = "1".repeat(LONGEST_NAME + 1);
        for (about, id, version, name) in [
            (
                r#"{ "id": "lamps", "version": "1.4.0", "name": "Lamps" }"#,
                "lamps",
                "1.4.0",
                "Lamps",
            ),
            (
                r#"{ "id": "la\u202emps", "version": 7 }"#,
                "lamps",
                "",
                "lamps",
            ),
            (r#"{ "version": " 1.0\n" }"#, "", "1.0", ""),
            (&format!(r#"{{ "version": "{long}" }}"#), "", &long[1..], ""),
        ] {
            fs::write(&file, a_mod(about)).unwrap();
            let about = About::read(&file).unwrap();
            let found = (
                about.id(),
                about.version(),
                about.name().unwrap_or_default(),
            );
            assert_eq!(found, (id.into(), version.into(), name.into()));
        }
        fs::write(&file, "no archive").unwrap();
        assert!(About::read(&file).is_none());
    }
}
