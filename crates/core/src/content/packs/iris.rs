//! Which shader pack Iris uses. It keeps that in a file of its own, as Java writes properties, and what the player has
//! set for a pack in a file beside the pack.

use std::fs;
use std::path::Path;

use super::options::content_of;
use crate::error::Result;
use crate::store::{make_room, patiently, replace};

/// The file, in the folder of the game.
const FILE: &str = "config/iris.properties";

/// What stands before the name of the pack, and before the word whether shaders are on at all.
const CHOSEN: &str = "shaderPack";
const ARE_ON: &str = "enableShaders";

/// The name of the pack that Iris uses, when shaders are on. A game that runs can change it. It blocks.
pub(super) fn pack_on(game: &Path) -> Result<Option<String>> {
    let content = content_of(&game.join(FILE))?;
    // Java takes the last line of each, and Iris takes every other word than this one for a yes.
    let last = |key| lines(&content).filter_map(|line| value(line, key)).last();
    let is_off = last(ARE_ON).is_some_and(|word| word == "false");
    let chosen = last(CHOSEN).filter(|name| !name.is_empty() && name != "(internal)");
    Ok(chosen.filter(|_| !is_off))
}

/// Lets Iris use this pack from now on. The game must not run, as for the next one. It blocks.
pub(super) fn turn_on(game: &Path, file: &str) -> Result<()> {
    set(game, &[(CHOSEN, &written(file)), (ARE_ON, "true")])
}

/// Turns shaders off when Iris uses this pack. It stays the one that the key for shaders in the game brings back. It
/// blocks.
pub(super) fn turn_off(game: &Path, file: &str) -> Result<()> {
    match pack_on(game)?.as_deref() == Some(file) {
        true => set(game, &[(ARE_ON, "false")]),
        false => Ok(()),
    }
}

/// Writes these values, and leaves all else as it is.
fn set(game: &Path, values: &[(&str, &str)]) -> Result<()> {
    let path = game.join(FILE);
    let content = content_of(&path)?;
    let mut now = Vec::new();
    for line in lines(&content) {
        match values.iter().find(|(key, _)| value(line, key).is_some()) {
            Some((key, to)) => now.extend(with_value(line, key, to)),
            None => now.extend(line),
        }
    }
    for (key, to) in values {
        if lines(&now).any(|line| value(line, key).is_some()) {
            continue;
        }
        if !now.is_empty() && !now.ends_with(b"\n") {
            now.push(b'\n');
        }
        now.extend(format!("{key}={to}\n").bytes());
    }
    if now == content {
        return Ok(());
    }
    make_room(&path)?;
    replace(&path, &now)
}

fn lines(content: &[u8]) -> impl Iterator<Item = &[u8]> {
    content.split_inclusive(|byte| *byte == b'\n')
}

/// A line with another value, which ends as it did.
fn with_value(line: &[u8], key: &str, value: &str) -> Vec<u8> {
    let mut now = format!("{key}={value}").into_bytes();
    now.extend(&line[line.trim_ascii_end().len()..]);
    now
}

/// Tells Iris the new names of packs, so that the one in use stays in use and each keeps its settings. Each has its old
/// name and its new one. An error says that Iris still has the old name, and `log` gets a line for settings that stay
/// where they are. The game must not run. It blocks.
pub(super) fn rename_packs(
    game: &Path,
    packs: &Path,
    names: &[(String, String)],
    log: impl Fn(String),
) -> Result<()> {
    for (old, new) in names {
        let [from, to] = [old, new].map(|name| packs.join(format!("{name}.txt")));
        if from.is_file() && !to.exists() {
            // Without them the pack looks as its author has it, and the file is still there.
            if let Err(error) = patiently(|| fs::rename(&from, &to)) {
                log(format!("{} stays as it is: {error}", from.display()));
            }
        }
    }
    let path = game.join(FILE);
    let content = content_of(&path)?;
    let mut now = Vec::new();
    for line in lines(&content) {
        let old = value(line, CHOSEN);
        match names.iter().find(|(name, _)| old.as_ref() == Some(name)) {
            Some((_, new)) => now.extend(with_value(line, CHOSEN, &written(new))),
            None => now.extend(line),
        }
    }
    match now == content {
        true => Ok(()),
        false => replace(&path, &now),
    }
}

/// What a line says for a key, when it is about it.
fn value(line: &[u8], key: &str) -> Option<String> {
    // Java reads the file in this way, whatever is in it.
    let line: String = line.iter().map(|byte| char::from(*byte)).collect();
    let line = line.trim_end_matches(['\r', '\n']);
    let blank = [' ', '\t'];
    let rest = line.trim_start_matches(blank).strip_prefix(key)?;
    let value = rest.trim_start_matches(blank).strip_prefix(['=', ':'])?;
    read(value.trim_start_matches(blank))
}

/// What a text says that stands there with its marks.
fn read(text: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut signs = text.chars();
    while let Some(sign) = signs.next() {
        let sign = match sign {
            '\\' => signs.next()?,
            sign => {
                parts.extend(sign.encode_utf16(&mut [0; 2]).iter());
                continue;
            }
        };
        if sign == 'u' {
            let number: String = signs.by_ref().take(4).collect();
            parts.push(u16::from_str_radix(&number, 16).ok()?);
        } else {
            parts.extend(sign.encode_utf16(&mut [0; 2]).iter());
        }
    }
    String::from_utf16(&parts).ok()
}

/// The text for the name of a pack, as Java writes it.
fn written(name: &str) -> String {
    let mut text = String::new();
    for (at, part) in name.encode_utf16().enumerate() {
        match u8::try_from(part).ok().map(char::from) {
            Some(sign @ ('\\' | '=' | ':' | '#' | '!')) => text.extend(['\\', sign]),
            Some(' ') if at == 0 => text.push_str("\\ "),
            Some(sign @ ' '..='~') => text.push(sign),
            _ => text.push_str(&format!("\\u{part:04X}")),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the file says after these new names, from a line of Iris.
    fn after(line: &str, names: &[(&str, &str)]) -> String {
        let game = tempfile::tempdir().unwrap();
        fs::create_dir(game.path().join("config")).unwrap();
        fs::write(game.path().join(FILE), line).unwrap();
        let names = names
            .iter()
            .map(|(old, new)| ((*old).to_owned(), (*new).to_owned()));
        let names: Vec<_> = names.collect();
        rename_packs(game.path(), game.path(), &names, |_| ()).unwrap();
        fs::read_to_string(game.path().join(FILE)).unwrap()
    }

    #[test]
    fn the_pack_in_use_stays_in_use_and_all_else_stays_to_the_letter() {
        let file = "#Iris\r\nenableShaders=true\r\nshaderPack=Stone 1.zip\r\ncolorSpace=SRGB\r\n";
        let names = [("Other.zip", "Other 2.zip"), ("Stone 1.zip", "Stone 2.zip")];
        assert_eq!(after(file, &names), file.replace("Stone 1", "Stone 2"));
        for other in [
            "",
            "shaderPack=\n",
            "shaderPacks=Stone 1.zip\n",
            "#shaderPack=Stone 1.zip",
        ] {
            assert_eq!(after(other, &names), other);
        }
    }

    /// What the file says after a pack was turned on, or off, and which one is in use then.
    fn turned(content: Option<&str>, file: &str, is_on: bool) -> (Option<String>, Option<String>) {
        let game = tempfile::tempdir().unwrap();
        let path = game.path().join(FILE);
        if let Some(content) = content {
            fs::create_dir(game.path().join("config")).unwrap();
            fs::write(&path, content).unwrap();
        }
        match is_on {
            true => turn_on(game.path(), file).unwrap(),
            false => turn_off(game.path(), file).unwrap(),
        }
        let on = pack_on(game.path()).unwrap();
        (fs::read_to_string(&path).ok(), on)
    }

    #[test]
    fn a_pack_is_turned_on_and_off_and_all_else_stays_to_the_letter() {
        let is = |content: &str, on: Option<&str>| (Some(content.to_owned()), on.map(String::from));
        let file = "#Iris\r\nenableShaders=false\r\nshaderPack=A.zip\r\ncolorSpace=SRGB\r\n";
        let on = file.replace("false", "true");
        assert_eq!(turned(Some(file), "A.zip", true), is(&on, Some("A.zip")));
        let other = on.replace("A.zip", "\\u00C4 1.zip");
        assert_eq!(
            turned(Some(&on), "Ä 1.zip", true),
            is(&other, Some("Ä 1.zip"))
        );
        assert_eq!(turned(Some(&on), "A.zip", false), is(file, None));
        // It is another one that is on.
        assert_eq!(turned(Some(&on), "B.zip", false), is(&on, Some("A.zip")));
        // Iris has written nothing yet, or only a part.
        let both = "shaderPack=A.zip\nenableShaders=true\n";
        assert_eq!(turned(None, "A.zip", true), is(both, Some("A.zip")));
        assert_eq!(turned(None, "A.zip", false), (None, None));
        assert_eq!(
            turned(Some("shaderPack="), "A.zip", true),
            is(both, Some("A.zip"))
        );
    }

    #[test]
    fn the_pack_in_use_is_read_as_iris_does() {
        let game = tempfile::tempdir().unwrap();
        fs::create_dir(game.path().join("config")).unwrap();
        let on = |content: &str| {
            fs::write(game.path().join(FILE), content).unwrap();
            pack_on(game.path()).unwrap()
        };
        for none in [
            "",
            "shaderPack=",
            "shaderPack=(internal)",
            "shaderPack=A\nenableShaders=false",
        ] {
            assert_eq!(on(none), None, "{none}");
        }
        assert_eq!(on("shaderPack=A\nenableShaders=no").as_deref(), Some("A"));
        // The last one counts.
        assert_eq!(on("shaderPack=A\nshaderPack=B\n").as_deref(), Some("B"));
    }

    #[test]
    fn a_name_is_read_and_written_as_java_does() {
        let names = [("§6 Sün=1!.zip", " §6 Mönd:2#\\😀.zip")];
        assert_eq!(
            after(" shaderPack : \\u00A76 S\\u00fcn\\=1\\!.zip\n", &names),
            "shaderPack=\\ \\u00A76 M\\u00F6nd\\:2\\#\\\\\\uD83D\\uDE00.zip\n"
        );
        assert_eq!(after("shaderPack=\\u12", &names), "shaderPack=\\u12");
    }

    #[test]
    fn the_settings_of_a_pack_go_along_and_never_take_the_place_of_others() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        let names = [("a", "b"), ("c", "d")].map(|(old, new)| (old.to_owned(), new.to_owned()));
        for name in ["a.txt", "c.txt", "d.txt"] {
            fs::write(at(name), name).unwrap();
        }
        rename_packs(folder.path(), folder.path(), &names, |_| ()).unwrap();
        assert!(!at("a.txt").exists());
        assert_eq!(fs::read_to_string(at("b.txt")).unwrap(), "a.txt");
        assert_eq!(fs::read_to_string(at("d.txt")).unwrap(), "d.txt");
        assert!(!at(FILE).exists());
    }
}
