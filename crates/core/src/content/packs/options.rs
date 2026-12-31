//! The list of the resource packs that the game uses, which it keeps in its own `options.txt`.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;

use crate::error::Result;
use crate::store::{patiently, replace, unreadable};

/// The file, in the folder of the game.
const FILE: &str = "options.txt";

/// Far more than it ever has. A player can get the folder of a game from somebody else.
const LARGEST: u64 = 1024 * 1024;

/// The lines with names of packs: those that are on, and those of them that are made for another version, which the
/// player has agreed to.
const LISTS: [&str; 2] = ["resourcePacks:", "incompatibleResourcePacks:"];

/// What stands before the name of a file since 1.13.
const OWN: &str = "file/";

/// The version of the data that the first game with this has, which is 1.13. A game writes its own into the file.
const SINCE: u32 = 1519;
const VERSION: &[u8] = b"version:";

/// One pack in a list.
#[derive(Clone, PartialEq)]
struct Listed {
    /// As it stands in the file, with both of its marks.
    text: Vec<u8>,
    /// The name of its file. A pack that is part of the game has a name as well, and no file.
    name: Option<String>,
}

/// The two lists, each from the pack that every other one covers to the one that wins.
#[derive(Clone, Default, PartialEq)]
struct Lists {
    on: Vec<Listed>,
    agreed: Vec<Listed>,
}

/// The names of the files that are on, beginning with the pack that wins. A game that runs changes this. It blocks.
pub(crate) fn packs_on(game: &Path) -> Result<Vec<String>> {
    let lists = Lists::of(&read(game)?);
    let mut names = Vec::new();
    for name in lists.on.into_iter().filter_map(|one| one.name) {
        // The game goes by the first one.
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.reverse();
    Ok(names)
}

/// Turns these packs on. They win over all others, the first one over the rest of them. The game must not run, as
/// for each of these. It blocks.
pub(crate) fn turn_on(game: &Path, files: &[String]) -> Result<()> {
    let content = read(game)?;
    let has_mark = Lists::of(&content).has_mark() || version_of(&content) >= Some(SINCE);
    change(game, |lists| {
        lists.forget(files);
        for file in files.iter().rev() {
            let name = match has_mark {
                true => format!("{OWN}{file}"),
                // Every later game finds it by this as well, and writes it down with the mark.
                false => file.clone(),
            };
            let one = Listed {
                text: written(&name),
                name: Some(file.clone()),
            };
            // Else the game would turn off one that is made for another version. Of the rest it forgets this.
            lists.agreed.push(one.clone());
            lists.on.push(one);
        }
    })
}

/// Turns these packs off, so that nothing is left of them. It blocks.
pub(crate) fn turn_off(game: &Path, files: &[String]) -> Result<()> {
    change(game, |lists| lists.forget(files))
}

/// Lets a pack change places with the next one that is there, above it or below it. It blocks.
pub(crate) fn move_pack(
    game: &Path,
    file: &str,
    is_up: bool,
    is_there: impl Fn(&str) -> bool,
) -> Result<()> {
    change(game, |lists| {
        let on = &mut lists.on;
        let Some(at) = on.iter().position(|one| one.is(file)) else {
            return;
        };
        let is_next = |one: &Listed| {
            one.name
                .as_deref()
                .is_some_and(|name| name != file && is_there(name))
        };
        // The one that wins stands last.
        let next = match is_up {
            true => (at + 1..on.len()).find(|&at| is_next(&on[at])),
            false => (0..at).rev().find(|&at| is_next(&on[at])),
        };
        if let Some(next) = next {
            let one = on.remove(at);
            on.insert(next, one);
        }
    })
}

impl Listed {
    fn is(&self, file: &str) -> bool {
        self.name.as_deref() == Some(file)
    }
}

impl Lists {
    fn of(content: &[u8]) -> Self {
        let mut lists = Self::default();
        for line in content.split(|byte| *byte == b'\n') {
            let [on, agreed] = LISTS.map(|list| line.strip_prefix(list.as_bytes()));
            // The game goes by the last line of a name.
            if let Some(line) = on {
                lists.on = listed(line);
            } else if let Some(line) = agreed {
                lists.agreed = listed(line);
            }
        }
        lists
    }

    /// Whether the game that has written this puts something before the names of files.
    fn has_mark(&self) -> bool {
        let marks = [OWN.as_bytes(), b"vanilla\""];
        let has_one = |one: &Listed| marks.iter().any(|mark| one.text[1..].starts_with(mark));
        self.on.iter().chain(&self.agreed).any(has_one)
    }

    fn forget(&mut self, files: &[String]) {
        for list in [&mut self.on, &mut self.agreed] {
            list.retain(|one| !files.iter().any(|file| one.is(file)));
        }
    }

    /// The file with these lists in it. All else stays to the letter.
    fn put_into(&self, content: &[u8]) -> Vec<u8> {
        let mut now = Vec::new();
        let mut left = vec![(LISTS[0], &self.on), (LISTS[1], &self.agreed)];
        let is_list = |line: &[u8]| LISTS.iter().any(|list| line.starts_with(list.as_bytes()));
        for line in content.split_inclusive(|byte| *byte == b'\n') {
            if !is_list(line) {
                now.extend(line);
                continue;
            }
            let of_it = |(list, _): &(&str, _)| line.starts_with(list.as_bytes());
            let Some(at) = left.iter().position(of_it) else {
                continue;
            };
            let (list, packs) = left.remove(at);
            now.extend(line_of(list, packs));
            let end = line.iter().rposition(|byte| !matches!(byte, b'\r' | b'\n'));
            now.extend(&line[end.map_or(0, |end| end + 1)..]);
        }
        for (list, packs) in left.into_iter().filter(|(_, packs)| !packs.is_empty()) {
            if now.last().is_some_and(|last| *last != b'\n') {
                now.push(b'\n');
            }
            now.extend(line_of(list, packs));
            now.push(b'\n');
        }
        now
    }
}

fn line_of(list: &str, packs: &[Listed]) -> Vec<u8> {
    let packs: Vec<&[u8]> = packs.iter().map(|one| one.text.as_slice()).collect();
    [list.as_bytes(), b"[", &packs.join(&b','), b"]"].concat()
}

/// The packs in what stands behind the name of a list.
fn listed(mut rest: &[u8]) -> Vec<Listed> {
    let mut packs = Vec::new();
    while let Some(begin) = rest.iter().position(|byte| *byte == b'"') {
        let text = &rest[begin..];
        let Some(length) = length_of(text) else {
            break;
        };
        let (text, after) = text.split_at(length);
        let name = read_text(text);
        packs.push(Listed {
            text: text.to_vec(),
            name: name.map(|name| name.strip_prefix(OWN).unwrap_or(&name).to_owned()),
        });
        rest = after;
    }
    packs
}

fn version_of(content: &[u8]) -> Option<u32> {
    let mut lines = content.split(|byte| *byte == b'\n');
    let number = lines.find_map(|line| line.strip_prefix(VERSION))?;
    std::str::from_utf8(number).ok()?.trim().parse().ok()
}

/// Two that change the file at the same time would lose what one of them has done.
fn alone() -> MutexGuard<'static, ()> {
    static ONE_WRITER: Mutex<()> = Mutex::new(());
    ONE_WRITER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn change(game: &Path, change: impl FnOnce(&mut Lists)) -> Result<()> {
    let _alone = alone();
    let content = read(game)?;
    let before = Lists::of(&content);
    let mut now = before.clone();
    change(&mut now);
    if now == before {
        return Ok(());
    }
    replace(&game.join(FILE), &now.put_into(&content))
}

/// What is in the file, which is not there before the first game. Old versions write it in the charset of the
/// computer, so it is not always UTF-8.
fn read(game: &Path) -> Result<Vec<u8>> {
    let path = game.join(FILE);
    let size = match fs::metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        about => about.map_err(|error| unreadable(&path, error))?.len(),
    };
    if size > LARGEST {
        return Err(unreadable(&path, "it is too large"));
    }
    patiently(|| fs::read(&path)).map_err(|error| unreadable(&path, error))
}

/// Tells the game the new names of packs, so that they stay on and in their order. Each has its old name and its new
/// one. The game must not run, because it writes the file when it ends. It blocks.
pub(crate) fn rename_packs(game: &Path, names: &[(String, String)]) -> Result<()> {
    let _alone = alone();
    let content = read(game)?;
    let lines = content.split_inclusive(|byte| *byte == b'\n');
    let now: Vec<u8> = lines.flat_map(|line| renamed(line, names)).collect();
    if now == content {
        return Ok(());
    }
    replace(&game.join(FILE), &now)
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
    let pack = read_text(text)?;
    let (before, name) = match pack.strip_prefix(OWN) {
        Some(name) => (OWN, name),
        None => ("", pack.as_str()),
    };
    let (_, new) = names.iter().find(|(old, _)| old == name)?;
    Some(written(&format!("{before}{new}")))
}

/// What a text says that stands there with its marks.
fn read_text(text: &[u8]) -> Option<String> {
    // An old version has it in the charset of the computer. The sign for colours is this byte in the most common one.
    let read = match std::str::from_utf8(text) {
        Ok(text) => text.to_owned(),
        Err(_) => text.iter().map(|byte| char::from(*byte)).collect(),
    };
    serde_json::from_str(&read).ok()
}

/// The text for the name of a pack. As a number every sign is right, however the game reads the file.
fn written(name: &str) -> Vec<u8> {
    let written = Value::from(name).to_string();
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
    plain.into_bytes()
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

    /// What the file is after a change, which the game reads again.
    fn changed(content: &str, change: impl Fn(&Path)) -> String {
        let game = tempfile::tempdir().unwrap();
        let path = game.path().join(FILE);
        fs::write(&path, content).unwrap();
        change(game.path());
        fs::read_to_string(path).unwrap()
    }

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn on(content: &str) -> Vec<String> {
        let game = tempfile::tempdir().unwrap();
        fs::write(game.path().join(FILE), content).unwrap();
        packs_on(game.path()).unwrap()
    }

    #[test]
    fn the_pack_that_wins_stands_last_in_the_file() {
        let new = "version:4600\r\nresourcePacks:[\"vanilla\",\"file/b.zip\",\"file/It\\u0027s.zip\",\"file/b.zip\"]\r\nfov:0.5\r\n";
        assert_eq!(on(new), ["It's.zip", "b.zip", "vanilla"]);
        assert_eq!(
            on("resourcePacks:[\"b.zip\",\"a.zip\"]"),
            ["a.zip", "b.zip"]
        );
        // As in the game, the last line counts.
        let twice = "resourcePacks:[\"a.zip\"]\nresourcePacks:[\"b.zip\"]\n";
        assert_eq!(on(twice), ["b.zip"]);
        for none in [
            "",
            "resourcePacks:[]",
            "resourcePacks:what",
            "resourcePacks:[\"half",
        ] {
            assert!(on(none).is_empty(), "{none}");
        }
        let nobody = tempfile::tempdir().unwrap();
        assert!(packs_on(nobody.path()).unwrap().is_empty());
        fs::create_dir(nobody.path().join(FILE)).unwrap();
        packs_on(nobody.path()).unwrap_err();
    }

    #[test]
    fn what_is_turned_on_wins_and_all_else_stays_to_the_letter() {
        let before = "version:4600\r\nresourcePacks:[\"vanilla\",\"file/a.zip\", \"fabric\"]\r\n\
            incompatibleResourcePacks:[]\r\nlastServer:\r\nfov:0.5";
        let two = files(&["§6New.zip", "a.zip"]);
        let expected = "version:4600\r\nresourcePacks:[\"vanilla\",\"fabric\",\"file/a.zip\",\"file/\\u00a76New.zip\"]\r\n\
            incompatibleResourcePacks:[\"file/a.zip\",\"file/\\u00a76New.zip\"]\r\nlastServer:\r\nfov:0.5";
        let after = changed(before, |game| turn_on(game, &two).unwrap());
        assert_eq!(after, expected);
        assert_eq!(on(&after)[..2], two);
        // The mark is there since 1.13, also when no pack is on yet.
        let one = files(&["a.zip"]);
        let line = |content: &str| changed(content, |game| turn_on(game, &one).unwrap());
        let with = "\nresourcePacks:[\"file/a.zip\"]\nincompatibleResourcePacks:[\"file/a.zip\"]\n";
        let without = with.replace("file/", "");
        assert_eq!(line("version:1519"), format!("version:1519{with}"));
        assert_eq!(line("version:1343"), format!("version:1343{without}"));
        assert_eq!(line("lang:en_US\n"), format!("lang:en_US{without}"));
        // Before the first game there is no file.
        let nobody = tempfile::tempdir().unwrap();
        turn_on(nobody.path(), &one).unwrap();
        let written = fs::read_to_string(nobody.path().join(FILE)).unwrap();
        assert_eq!(written, without[1..]);
    }

    #[test]
    fn nothing_is_left_of_a_pack_that_is_turned_off() {
        let before = "resourcePacks:[\"vanilla\",\"file/a.zip\",\"file/b.zip\",\"file/a.zip\"]\n\
            incompatibleResourcePacks:[\"file/a.zip\"]\nresourcePacks:[\"file/a.zip\",\"file/c.zip\"]\n";
        let off = |name| changed(before, |game| turn_off(game, &files(&[name])).unwrap());
        // The game goes by the last line, so that is what is left.
        assert_eq!(
            off("a.zip"),
            "resourcePacks:[\"file/c.zip\"]\nincompatibleResourcePacks:[]\n"
        );
        assert_eq!(off("other.zip"), before);
        let nobody = tempfile::tempdir().unwrap();
        turn_off(nobody.path(), &files(&["a.zip"])).unwrap();
        assert!(!nobody.path().join(FILE).exists());
    }

    #[test]
    fn a_pack_changes_places_with_the_next_one_that_the_player_sees() {
        let before = "resourcePacks:[\"vanilla\",\"file/a.zip\",\"fabric\",\"file/gone.zip\",\"file/b.zip\",\"file/c.zip\"]";
        let moved = |file: &str, is_up| {
            let there = files(&["a.zip", "b.zip", "c.zip", "off.zip"]);
            let is_there = |name: &str| there.contains(&name.to_owned());
            let after = changed(before, |game| {
                move_pack(game, file, is_up, is_there).unwrap()
            });
            let mut names = on(&after);
            names.retain(|name| is_there(name));
            (names.join(" "), after == before)
        };
        assert_eq!(moved("a.zip", true), ("c.zip a.zip b.zip".into(), false));
        assert_eq!(moved("b.zip", false), ("c.zip a.zip b.zip".into(), false));
        assert_eq!(moved("b.zip", true), ("b.zip c.zip a.zip".into(), false));
        // Nothing is above the first one or below the last one, and one that is off has no place.
        for (file, is_up) in [("c.zip", true), ("a.zip", false), ("off.zip", true)] {
            assert!(moved(file, is_up).1, "{file}");
        }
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
