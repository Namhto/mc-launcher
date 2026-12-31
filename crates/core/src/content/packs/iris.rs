//! Which shader pack Iris uses. It keeps that in a file of its own, as Java writes properties, and what the player has
//! set for a pack in a file beside the pack.

use std::fs;
use std::path::Path;

use super::options::content_of;
use crate::error::Result;
use crate::store::{patiently, replace};

/// The file, in the folder of the game.
const FILE: &str = "config/iris.properties";

/// What stands before the name of the pack.
const CHOSEN: &str = "shaderPack";

/// Tells Iris the new names of packs, so that the one in use stays in use and each keeps its settings. Each has its old
/// name and its new one. An error says that Iris still has the old name. The game must not run. It blocks.
pub(super) fn rename_packs(game: &Path, packs: &Path, names: &[(String, String)]) -> Result<()> {
    for (old, new) in names {
        let [from, to] = [old, new].map(|name| packs.join(format!("{name}.txt")));
        if from.is_file() && !to.exists() {
            // Without them the pack looks as its author has it, and the file is still there.
            let _ = patiently(|| fs::rename(&from, &to));
        }
    }
    let path = game.join(FILE);
    let content = content_of(&path)?;
    let mut now = Vec::new();
    for line in content.split_inclusive(|byte| *byte == b'\n') {
        let old = chosen(line);
        let renamed = names.iter().find(|(name, _)| old.as_ref() == Some(name));
        let Some((_, new)) = renamed else {
            now.extend(line);
            continue;
        };
        now.extend(format!("{CHOSEN}={}", written(new)).bytes());
        now.extend(&line[line.trim_ascii_end().len()..]);
    }
    match now == content {
        true => Ok(()),
        false => replace(&path, &now),
    }
}

/// The name of the pack in a line that has one.
fn chosen(line: &[u8]) -> Option<String> {
    // Java reads the file in this way, whatever is in it.
    let line: String = line.iter().map(|byte| char::from(*byte)).collect();
    let line = line.trim_end_matches(['\r', '\n']);
    let blank = [' ', '\t'];
    let rest = line.trim_start_matches(blank).strip_prefix(CHOSEN)?;
    let name = rest.trim_start_matches(blank).strip_prefix(['=', ':'])?;
    read(name.trim_start_matches(blank))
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
        rename_packs(game.path(), game.path(), &names).unwrap();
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
        rename_packs(folder.path(), folder.path(), &names).unwrap();
        assert!(!at("a.txt").exists());
        assert_eq!(fs::read_to_string(at("b.txt")).unwrap(), "a.txt");
        assert_eq!(fs::read_to_string(at("d.txt")).unwrap(), "d.txt");
        assert!(!at(FILE).exists());
    }
}
