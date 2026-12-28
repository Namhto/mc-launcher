//! What a mod for Fabric says about itself, in the file `fabric.mod.json` of its archive.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value};
use zip::ZipArchive;

use crate::signs::{is_unseen, on_one_line};

/// The file in the archive of a mod that describes it.
const ABOUT: &str = "fabric.mod.json";

/// The most bytes that a description is read to. One of the largest there are has some 20 kB.
pub(crate) const LARGEST: u64 = 1024 * 1024;

/// How many letters of a name, an ID or a version the player gets to see.
pub(crate) const LONGEST_NAME: usize = 60;

/// How many letters of what it does.
const LONGEST_LINE: usize = 120;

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
}

impl About {
    /// Reads the description of a mod out of its archive, which comes from anybody.
    pub fn read(file: &Path) -> Option<Self> {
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
        let text = self.description.as_str().unwrap_or_default();
        let text = on_one_line(text);
        match text.char_indices().nth(LONGEST_LINE) {
            Some((end, _)) => format!("{}…", text[..end].trim_end()),
            None => text,
        }
    }

    /// Its name, else its ID, when it says one of them.
    pub fn name(&self) -> Option<String> {
        let names = [shown(self.name.as_deref().unwrap_or_default()), self.id()];
        names.into_iter().find(|name| !name.is_empty())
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
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(ABOUT, SimpleFileOptions::default())
            .unwrap();
        archive.write_all(about.as_bytes()).unwrap();
        archive.finish().unwrap().into_inner()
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
