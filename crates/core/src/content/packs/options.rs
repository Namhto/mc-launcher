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
    // Old versions write it in the charset of the computer, so it is not always UTF-8.
    let content = fs::read(&path).map_err(|error| unreadable(&path, error))?;
    let lines = content.split_inclusive(|byte| *byte == b'\n');
    let now: Vec<u8> = lines.flat_map(|line| renamed(line, names)).collect();
    if now == content {
        return Ok(());
    }
    replace(&path, &now)
}

/// The line with the new names. All else in it stays to the letter.
fn renamed(line: &[u8], names: &[(String, String)]) -> Vec<u8> {
    let list = LISTS.iter().find(|list| line.starts_with(list.as_bytes()));
    let Some(list) = list else {
        return line.to_vec();
    };
    let (start, mut rest) = line.split_at(list.len());
    let mut now = start.to_vec();
    while let Some(begin) = rest.iter().position(|byte| *byte == b'"') {
        let (before, text) = rest.split_at(begin);
        let Some(length) = length_of(text) else {
            break;
        };
        let (text, after) = text.split_at(length);
        now.extend(before);
        now.extend(new_name(text, names).unwrap_or_else(|| text.to_vec()));
        rest = after;
    }
    now.extend(rest);
    now
}

/// How long a text is that begins here, with both of its marks.
fn length_of(text: &[u8]) -> Option<usize> {
    let mut at = 1;
    loop {
        match text.get(at)? {
            b'"' => return Some(at + 1),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
}

/// The text for a pack that has another name now.
fn new_name(text: &[u8], names: &[(String, String)]) -> Option<Vec<u8>> {
    // An old version has it in the charset of the computer. The sign for colours is this byte in the most common one.
    let read = match std::str::from_utf8(text) {
        Ok(text) => text.to_owned(),
        Err(_) => text.iter().map(|byte| char::from(*byte)).collect(),
    };
    let pack: String = serde_json::from_str(&read).ok()?;
    let (before, name) = match pack.strip_prefix(OWN) {
        Some(name) => (OWN, name),
        None => ("", pack.as_str()),
    };
    let (_, new) = names.iter().find(|(old, _)| old == name)?;
    let written = Value::from(format!("{before}{new}")).to_string();
    // As a number every sign is right, however the game reads the file.
    let mut plain = String::new();
    for sign in written.chars() {
        match sign.is_ascii() {
            true => plain.push(sign),
            false => {
                let parts = sign.encode_utf16(&mut [0; 2]).to_vec();
                plain.extend(parts.iter().map(|part| format!("\\u{part:04x}")));
            }
        }
    }
    Some(plain.into_bytes())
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
            "resourcePacks:[\"half\\\"\n",
            "resourcePacks:no list\nlastServer:file/Old's.zip\n",
        ] {
            assert_eq!(after(content), content);
        }
        let nobody = tempfile::tempdir().unwrap();
        rename_packs(nobody.path(), &[]).unwrap();
        assert!(!nobody.path().join(FILE).exists());
    }

    #[test]
    fn a_file_that_is_no_utf_8_is_changed_as_well() {
        let game = tempfile::tempdir().unwrap();
        let path = game.path().join(FILE);
        let names = [("§6Old.zip".to_owned(), "§6New ☃😀.zip".to_owned())];
        // As 1.8.9 writes it on Windows, and as a later version does.
        for sign in [&b"\xa7"[..], "§".as_bytes()] {
            let line = |pack: &[u8]| {
                let parts = [
                    b"resourcePacks:[\"",
                    sign,
                    b"a.zip\",\"",
                    pack,
                    b"\"]\nlastServer:\xff\n",
                ];
                parts.concat()
            };
            fs::write(&path, line(&[sign, b"6Old.zip"].concat())).unwrap();
            rename_packs(game.path(), &names).unwrap();
            let expected = line(br"\u00a76New \u2603\ud83d\ude00.zip");
            assert_eq!(fs::read(&path).unwrap(), expected);
        }
    }
}
