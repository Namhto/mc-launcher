//! The list of the resource packs that the game uses, which it keeps in its own `options.txt`.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;

use crate::error::Result;
use crate::store::{replace, unreadable};

/// The file, in the folder of the game.
const FILE: &str = "options.txt";

/// Far more than it ever has. A player can get the folder of a game from somebody else.
const LARGEST: u64 = 1024 * 1024;

/// The lines with names of packs: those that are on, and those of them that are made for another version, which the
/// player has agreed to.
const LISTS: [&str; 2] = ["resourcePacks:", "incompatibleResourcePacks:"];

/// What stands before the name of a file since 1.13.
const OWN: &str = "file/";

/// Tells the game the new names of packs, so that they stay on and in their order. Each has its old name and its new
/// one. The game must not run, because it writes the file when it ends. It blocks.
pub(crate) fn rename_packs(game: &Path, names: &[(String, String)]) -> Result<()> {
    let path = game.join(FILE);
    let size = match fs::metadata(&path) {
        // The game has not run yet.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        about => about.map_err(|error| unreadable(&path, error))?.len(),
    };
    if size > LARGEST {
        return Err(unreadable(&path, "it is too large"));
    }
    let content = fs::read_to_string(&path).map_err(|error| unreadable(&path, error))?;
    let now: String = content
        .split_inclusive('\n')
        .map(|line| renamed(line, names).unwrap_or_else(|| line.to_owned()))
        .collect();
    if now == content {
        return Ok(());
    }
    replace(&path, now.as_bytes())
}

/// The line with the new names, or nothing when it has none of the old ones.
fn renamed(line: &str, names: &[(String, String)]) -> Option<String> {
    let (list, rest) = LISTS
        .iter()
        .find_map(|list| Some((list, line.strip_prefix(list)?)))?;
    let packs = rest.trim_end_matches(['\r', '\n']);
    let mut all: Vec<String> = serde_json::from_str(packs).ok()?;
    let before_all = all.clone();
    for pack in &mut all {
        let (before, name) = match pack.strip_prefix(OWN) {
            Some(name) => (OWN, name),
            None => ("", pack.as_str()),
        };
        if let Some((_, new)) = names.iter().find(|(old, _)| old == name) {
            *pack = format!("{before}{new}");
        }
    }
    let end = &rest[packs.len()..];
    (all != before_all).then(|| format!("{list}{}{end}", Value::from(all)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(content: &str) -> String {
        let game = tempfile::tempdir().unwrap();
        let path = game.path().join(FILE);
        fs::write(&path, content).unwrap();
        let names = [("Old's.zip", "New's.zip"), ("New's.zip", "Newest.zip")];
        let names = names.map(|(old, new)| (old.to_owned(), new.to_owned()));
        rename_packs(game.path(), &names).unwrap();
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn a_pack_stays_where_it_was_under_its_new_name() {
        // As the game writes it on Windows, with the signs that mean something on a page as numbers.
        let before = "lang:de_de\r\nresourcePacks:[\"vanilla\",\"file/Old\\u0027s.zip\",\"file/a.zip\"]\r\n\
            incompatibleResourcePacks:[\"file/Old\\u0027s.zip\"]\r\nfov:0.5\r\n";
        let expected = "lang:de_de\r\nresourcePacks:[\"vanilla\",\"file/New's.zip\",\"file/a.zip\"]\r\n\
            incompatibleResourcePacks:[\"file/New's.zip\"]\r\nfov:0.5\r\n";
        assert_eq!(after(before), expected);
        // Before 1.13 the names stand alone. A name that is free now can be that of another pack.
        let old = "resourcePacks:[\"New's.zip\",\"Old's.zip\"]";
        assert_eq!(after(old), "resourcePacks:[\"Newest.zip\",\"New's.zip\"]");
    }

    #[test]
    fn what_is_about_no_such_pack_stays_to_the_letter() {
        for content in [
            "",
            "resourcePacks:[ \"file/a.zip\" ]\n",
            "resourcePacks:no list\nlastServer:file/Old's.zip\n",
        ] {
            assert_eq!(after(content), content);
        }
        let nobody = tempfile::tempdir().unwrap();
        rename_packs(nobody.path(), &[]).unwrap();
        assert!(!nobody.path().join(FILE).exists());
    }

    #[test]
    fn a_file_with_strange_signs_is_left_alone() {
        let game = tempfile::tempdir().unwrap();
        fs::write(game.path().join(FILE), b"lang:\xff").unwrap();
        assert!(rename_packs(game.path(), &[]).is_err());
        assert_eq!(fs::read(game.path().join(FILE)).unwrap(), b"lang:\xff");
    }
}
