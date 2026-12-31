//! The list of the resource packs that the game uses, which it keeps in its own `options.txt`.

use std::collections::HashMap;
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
    let packs = by_pack(Lists::of(&read(game)?).on).into_iter().rev();
    Ok(packs.filter_map(|mut pack| pack.remove(0).name).collect())
}

/// Turns these packs on. They win over all others, the first one over the rest of them. The game must not run, as
/// for each of these. It blocks.
pub(crate) fn turn_on(game: &Path, files: &[String]) -> Result<()> {
    change(game, |lists| {
        lists.forget(files);
        for file in files.iter().rev() {
            lists.on.extend(wanted(file));
            lists.agreed.push(Listed::of(file, ""));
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
        let mut packs = by_pack(lists.on.clone());
        let Some(at) = packs.iter().position(|pack| pack[0].is(file)) else {
            return;
        };
        let is_next = |pack: &[Listed]| pack[0].name.as_deref().is_some_and(&is_there);
        // The one that wins stands last.
        let next = match is_up {
            true => (at + 1..packs.len()).find(|&at| is_next(&packs[at])),
            false => (0..at).rev().find(|&at| is_next(&packs[at])),
        };
        if let Some(next) = next {
            let pack = packs.remove(at);
            packs.insert(next, pack);
            lists.on = packs.concat();
        }
    })
}

/// What stands in the list for a pack that the player wants, whatever version it is made for. `Lists::agreed` has the
/// first of the two.
///
/// Since 1.13 the game goes through the list and looks for each name among those that the player has agreed to. It
/// leaves out a pack for another version whose name is not there. When the name of a pack for its own version is
/// there, it takes the name away and leaves the pack out as well, so the second one is what turns that on. The two are
/// the same pack for it. A game before 1.13 knows no pack by the second name, and passes over it.
fn wanted(file: &str) -> [Listed; 2] {
    [Listed::of(file, ""), Listed::of(file, OWN)]
}

/// The packs in their order, each with all that stands there for it. The game goes by the first.
fn by_pack(on: Vec<Listed>) -> Vec<Vec<Listed>> {
    let mut places = HashMap::new();
    let mut packs: Vec<Vec<Listed>> = Vec::new();
    for one in on {
        let next = packs.len();
        let at = match &one.name {
            Some(name) => *places.entry(name.clone()).or_insert(next),
            None => next,
        };
        match packs.get_mut(at) {
            Some(pack) => pack.push(one),
            None => packs.push(vec![one]),
        }
    }
    packs
}

impl Listed {
    fn of(file: &str, mark: &str) -> Self {
        Self {
            text: written(&format!("{mark}{file}")),
            name: Some(file.to_owned()),
        }
    }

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
    content_of(&game.join(FILE))
}

/// What is in a file with settings, which may not be there yet.
pub(super) fn content_of(path: &Path) -> Result<Vec<u8>> {
    let size = match fs::metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        about => about.map_err(|error| unreadable(path, error))?.len(),
    };
    if size > LARGEST {
        return Err(unreadable(path, "it is too large"));
    }
    patiently(|| fs::read(path)).map_err(|error| unreadable(path, error))
}

/// Tells the game the new names of packs, so that they stay on and in their order. Each has its old name and its new
/// one, which can be the same: the new file can be for another version. The game must not run, because it writes the
/// file when it ends. It blocks.
pub(crate) fn rename_packs(game: &Path, names: &[(String, String)]) -> Result<()> {
    let new_name = |one: &Listed| {
        let name = names.iter().find(|(old, _)| one.is(old));
        name.map(|(_, new)| new)
    };
    change(game, |lists| {
        let is_free =
            |one: &Listed| new_name(one).is_some() || !names.iter().any(|(_, new)| one.is(new));
        // A name that comes now belongs to no pack that is gone.
        lists.on.retain(is_free);
        lists
            .agreed
            .retain(|one| is_free(one) && new_name(one).is_none());
        let mut on = Vec::new();
        for pack in by_pack(std::mem::take(&mut lists.on)) {
            match new_name(&pack[0]) {
                Some(new) => {
                    on.extend(wanted(new));
                    lists.agreed.push(Listed::of(new, ""));
                }
                None => on.extend(pack),
            }
        }
        lists.on = on;
    })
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
            incompatibleResourcePacks:[\"file/Old\\u0027s.zip\",\"file/a.zip\"]\r\nfov:0.5\r\n";
        // The new file can be made for another version than the one before.
        let expected = "lang:de_de\r\nresourcePacks:[\"vanilla\",\"New's.zip\",\"file/New's.zip\",\"file/a.zip\"]\r\n\
            incompatibleResourcePacks:[\"file/a.zip\",\"New's.zip\"]\r\nfov:0.5\r\n";
        assert_eq!(after(before), expected);
        // A name that is free now can be that of another pack, and a pack that is gone has none.
        let old = "resourcePacks:[\"Newest.zip\",\"a.zip\",\"New's.zip\",\"Old's.zip\"]";
        assert_eq!(on(&after(old)), ["New's.zip", "Newest.zip", "a.zip"]);
        // One that is off stays off.
        assert_eq!(on(&after("resourcePacks:[\"a.zip\"]\n")), ["a.zip"]);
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
        let expected = "version:4600\r\nresourcePacks:[\"vanilla\",\"fabric\",\"a.zip\",\"file/a.zip\",\"\\u00a76New.zip\",\"file/\\u00a76New.zip\"]\r\n\
            incompatibleResourcePacks:[\"a.zip\",\"\\u00a76New.zip\"]\r\nlastServer:\r\nfov:0.5";
        let after = changed(before, |game| turn_on(game, &two).unwrap());
        assert_eq!(after, expected);
        assert_eq!(on(&after)[..2], two);
        let one = files(&["a.zip"]);
        let line =
            "resourcePacks:[\"a.zip\",\"file/a.zip\"]\nincompatibleResourcePacks:[\"a.zip\"]\n";
        let old = changed("lang:en_US", |game| turn_on(game, &one).unwrap());
        assert_eq!(old, format!("lang:en_US\n{line}"));
        // Before the first game there is no file.
        let nobody = tempfile::tempdir().unwrap();
        turn_on(nobody.path(), &one).unwrap();
        let written = fs::read_to_string(nobody.path().join(FILE)).unwrap();
        assert_eq!(written, line);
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
        // Both names of a pack go along, and a pack passes over both of another.
        let two = files(&["b.zip", "a.zip"]);
        let both = changed("", |game| turn_on(game, &two).unwrap());
        let up = changed(&both, |game| {
            move_pack(game, "a.zip", true, |_| true).unwrap()
        });
        assert!(
            up.starts_with("resourcePacks:[\"b.zip\",\"file/b.zip\",\"a.zip\",\"file/a.zip\"]"),
            "{up}"
        );
        // Nothing is above the first one or below the last one, and one that is off has no place.
        for (file, is_up) in [("c.zip", true), ("a.zip", false), ("off.zip", true)] {
            assert!(moved(file, is_up).1, "{file}");
        }
    }

    /// What a game since 1.13 does with its file as it starts, in which only these packs are for its own version: the
    /// packs that it uses, the one that wins last, and the file as it writes it then.
    fn started(content: &str, own: &[&str]) -> (String, String) {
        let mut lists = Lists::of(content.as_bytes());
        let mut used: Vec<String> = Vec::new();
        lists.on.retain(|one| {
            let name = one.name.clone().unwrap();
            let agreed = lists.agreed.iter().position(|other| other.text == one.text);
            match (own.contains(&name.as_str()), agreed) {
                (false, None) => return false,
                (true, Some(at)) => drop(lists.agreed.remove(at)),
                _ if !used.contains(&name) => used.push(name),
                _ => {}
            }
            true
        });
        let now = lists.put_into(content.as_bytes());
        (used.join(" "), String::from_utf8(now).unwrap())
    }

    #[test]
    fn the_game_uses_what_is_on_whatever_version_it_is_made_for() {
        let own = ["own.zip", "new.zip"];
        let on = |content: &str| {
            changed(content, |game| {
                turn_on(game, &files(&["own.zip", "other.zip"])).unwrap()
            })
        };
        let mut content = on("");
        for _ in 0..3 {
            let (used, after) = started(&content, &own);
            assert_eq!(used, "other.zip own.zip", "{content}");
            content = after;
        }
        // Whatever the version of the newer file, also when it has the same name.
        let renamed = |old: &str, new: &str| {
            let names = [(old.to_owned(), new.to_owned())];
            let after = changed(&on(""), |game| rename_packs(game, &names).unwrap());
            started(&after, &own).0
        };
        assert_eq!(renamed("other.zip", "new.zip"), "new.zip own.zip");
        assert_eq!(renamed("own.zip", "late.zip"), "other.zip late.zip");
        let written =
            "resourcePacks:[\"file/own.zip\"]\nincompatibleResourcePacks:[\"file/own.zip\"]\n";
        let names = [("own.zip".to_owned(), "own.zip".to_owned())];
        let after = changed(written, |game| rename_packs(game, &names).unwrap());
        assert_eq!(started(&after, &own).0, "own.zip");
    }

    #[test]
    fn a_file_with_very_many_names_is_read_at_once() {
        let names: Vec<String> = (0..90_000).map(|at| format!("\"{at}\"")).collect();
        // It takes a tenth of a second, and most of a minute when each name is compared with all others.
        let before = std::time::Instant::now();
        assert_eq!(
            on(&format!("resourcePacks:[{}]", names.join(","))).len(),
            90_000
        );
        assert!(before.elapsed().as_secs() < 20);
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
            let line = |packs: &[u8]| {
                let parts = [
                    b"resourcePacks:[\"",
                    sign,
                    b"a.zip\",",
                    packs,
                    b"]\nlastServer:\xff\n",
                ];
                parts.concat()
            };
            fs::write(&path, line(&[b"\"", sign, b"6Old.zip\""].concat())).unwrap();
            rename_packs(game.path(), &names).unwrap();
            let new = r"\u00a76New \u2603\ud83d\ude00.zip";
            let mut expected = line(format!("\"{new}\",\"file/{new}\"").as_bytes());
            expected.extend(format!("incompatibleResourcePacks:[\"{new}\"]\n").bytes());
            assert_eq!(fs::read(&path).unwrap(), expected);
        }
    }
}
