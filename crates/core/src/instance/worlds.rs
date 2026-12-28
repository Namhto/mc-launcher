//! What the worlds of an instance are called. The player knows a world by the name that the game shows,
//! which is in its `level.dat`, a packed file in the format NBT. Its folder can be called something else.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use serde::Serialize;
use specta::Type;

use super::{FOLDER, GAME, WORLDS, find, has_level};
use crate::error::Result;

/// The worlds of one instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct WorldNames {
    /// The ID of the instance.
    pub instance: String,
    /// In the order of the alphabet.
    pub names: Vec<String>,
}

/// More than any `level.dat` holds, also with many mods. A file that unpacks without an end stops here.
const LARGEST: u64 = 64 * 1024 * 1024;

/// How deep lists and compounds can be inside each other. The game allows no more either.
const DEEPEST: u32 = 512;

/// As much of a name as anybody needs to know a world by. The rest is cut.
const LONGEST: usize = 100;

/// The worlds of every instance that has some.
pub(crate) fn world_names(root: &Path) -> Result<Vec<WorldNames>> {
    let with_worlds = find(root)?.all.into_iter().filter(|one| one.worlds > 0);
    Ok(with_worlds
        .map(|one| WorldNames {
            names: names_in(&root.join(FOLDER).join(&one.id).join(GAME).join(WORLDS)),
            instance: one.id,
        })
        .collect())
}

fn names_in(worlds: &Path) -> Vec<String> {
    let entries = fs::read_dir(worlds).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(has_level)
        .map(|world| {
            // A world that is being saved or is damaged has at least a folder.
            let of_folder = || world.file_name().to_string_lossy().into_owned();
            shown_name(&world.path().join("level.dat")).unwrap_or_else(of_folder)
        })
        .collect();
    names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    names
}

/// The name that the game shows for a world, when its file has one.
fn shown_name(level: &Path) -> Option<String> {
    let unpacked = GzDecoder::new(BufReader::new(File::open(level).ok()?)).take(LARGEST);
    let name = level_name(&mut BufReader::new(unpacked)).ok().flatten()?;
    // A sign of paragraph and the one after it say how the game draws the name.
    let mut signs = name.chars();
    let mut plain = String::new();
    while let Some(sign) = signs.next() {
        if sign == '§' {
            signs.next();
        } else if !sign.is_control() {
            plain.push(sign);
        }
    }
    let plain: String = plain.trim().chars().take(LONGEST).collect();
    (!plain.is_empty()).then_some(plain)
}

const END: u8 = 0;
const STRING: u8 = 8;
const LIST: u8 = 9;
const COMPOUND: u8 = 10;

/// Reads `Data.LevelName`. What comes before it is passed over, and what comes after it is not read.
fn level_name(from: &mut impl Read) -> io::Result<Option<String>> {
    if number::<1>(from)? != [COMPOUND] {
        return Ok(None);
    }
    text(from)?;
    let mut inside = false;
    loop {
        let [tag] = number(from)?;
        if tag == END {
            return Ok(None);
        }
        let name = text(from)?;
        match (inside, tag, name.as_str()) {
            (false, COMPOUND, "Data") => inside = true,
            (true, STRING, "LevelName") => return text(from).map(Some),
            _ => pass_over(from, tag, 0)?,
        }
    }
}

fn pass_over(from: &mut impl Read, tag: u8, depth: u32) -> io::Result<()> {
    if depth > DEEPEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let bytes = match tag {
        1 => 1,
        2 => 2,
        3 | 5 => 4,
        4 | 6 => 8,
        7 => length(from)?,
        STRING => u64::from(u16::from_be_bytes(number(from)?)),
        LIST => {
            let [each] = number(from)?;
            let items = length(from)?;
            // Only an empty list is one of nothing.
            for _ in 0..if each == END { 0 } else { items } {
                pass_over(from, each, depth + 1)?;
            }
            0
        }
        COMPOUND => {
            loop {
                let [each] = number(from)?;
                if each == END {
                    break;
                }
                text(from)?;
                pass_over(from, each, depth + 1)?;
            }
            0
        }
        11 => length(from)? * 4,
        12 => length(from)? * 8,
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    let passed = io::copy(&mut from.take(bytes), &mut io::sink())?;
    if passed < bytes {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

fn number<const BYTES: usize>(from: &mut impl Read) -> io::Result<[u8; BYTES]> {
    let mut bytes = [0; BYTES];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn length(from: &mut impl Read) -> io::Result<u64> {
    // The game takes a length below zero for none.
    Ok(u64::try_from(i32::from_be_bytes(number(from)?)).unwrap_or(0))
}

/// A text in the way Java writes one: a sign outside the first 65536 is two of three bytes each.
fn text(from: &mut impl Read) -> io::Result<String> {
    let mut bytes = vec![0; usize::from(u16::from_be_bytes(number(from)?))];
    from.read_exact(&mut bytes)?;
    let mut rest = bytes.iter().map(|byte| u16::from(*byte));
    let mut units = Vec::new();
    while let Some(first) = rest.next() {
        let mut more = || rest.next().unwrap_or(0) & 0x3f;
        units.push(match first {
            0..0x80 => first,
            0x80..0xe0 => (first & 0x1f) << 6 | more(),
            _ => (first & 0x0f) << 12 | more() << 6 | more(),
        });
    }
    Ok(String::from_utf16_lossy(&units))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    /// A value with its tag and its name.
    fn tag(tag: u8, name: &str, value: &[u8]) -> Vec<u8> {
        [&[tag], &string(name)[..], value].concat()
    }

    fn string(text: &str) -> Vec<u8> {
        let length = u16::try_from(text.len()).unwrap();
        [&length.to_be_bytes(), text.as_bytes()].concat()
    }

    fn compound(values: &[Vec<u8>]) -> Vec<u8> {
        [&values.concat()[..], &[END]].concat()
    }

    /// The content of a `level.dat` with these values in its `Data`.
    fn level(data: &[Vec<u8>]) -> Vec<u8> {
        let mods = tag(
            COMPOUND,
            "fml",
            &compound(&[tag(STRING, "LevelName", &string("Not this one"))]),
        );
        tag(
            COMPOUND,
            "",
            &compound(&[mods, tag(COMPOUND, "Data", &compound(data))]),
        )
    }

    fn packed(content: &[u8]) -> Vec<u8> {
        let mut packer = GzEncoder::new(Vec::new(), Compression::fast());
        packer.write_all(content).unwrap();
        packer.finish().unwrap()
    }

    fn name_of(content: &[u8]) -> Option<String> {
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), content).unwrap();
        shown_name(file.path())
    }

    /// One value of every kind, as they stand before the name.
    fn before() -> Vec<Vec<u8>> {
        let two = 2_i32.to_be_bytes();
        let names = [&[STRING][..], &two, &string("LevelName"), &string("b")].concat();
        let deep = [
            &[LIST][..],
            &two,
            &[END, 0, 0, 0, 0],
            &[COMPOUND],
            &two,
            &[END, END],
        ]
        .concat();
        vec![
            tag(1, "hardcore", &[1]),
            tag(2, "short", &[0; 2]),
            tag(3, "DataVersion", &[0; 4]),
            tag(4, "Time", &[0; 8]),
            tag(5, "float", &[0; 4]),
            tag(6, "BorderSize", &[0; 8]),
            tag(7, "bytes", &[&two[..], &[STRING; 2]].concat()),
            tag(LIST, "names", &names),
            tag(LIST, "lists", &deep),
            tag(
                LIST,
                "below none",
                &[&[1][..], &(-1_i32).to_be_bytes()].concat(),
            ),
            tag(
                COMPOUND,
                "Player",
                &compound(&[tag(STRING, "LevelName", &string("nor this"))]),
            ),
            tag(11, "UUID", &[&two[..], &[0; 8]].concat()),
            tag(12, "longs", &[&two[..], &[0; 16]].concat()),
        ]
    }

    #[test]
    fn a_world_is_called_what_the_game_shows() {
        let named = |name: &[u8]| {
            let length = u16::try_from(name.len()).unwrap().to_be_bytes();
            let name = tag(STRING, "LevelName", &[&length, name].concat());
            name_of(&packed(&level(&[before(), vec![name]].concat())))
        };
        assert_eq!(named(b"Old village").as_deref(), Some("Old village"));
        assert_eq!(named("Été 世界".as_bytes()).as_deref(), Some("Été 世界"));
        // As Java writes a sign beyond the first 65536.
        let face = b"A \xed\xa0\xbd\xed\xb8\x80";
        assert_eq!(named(face).as_deref(), Some("A \u{1f600}"));
        assert_eq!(
            named(" §cRed§r\tcastle ".as_bytes()).as_deref(),
            Some("Redcastle")
        );
        assert_eq!(named(&[b'a'; 500]).unwrap().len(), LONGEST);
        assert_eq!(named(b" "), None);
    }

    #[test]
    fn a_file_without_a_name_or_that_is_damaged_has_none() {
        let whole = level(
            &[
                before(),
                vec![tag(STRING, "LevelName", &string("Old village"))],
            ]
            .concat(),
        );
        assert_eq!(name_of(&packed(&level(&before()))), None);
        assert_eq!(name_of(&whole), None, "not packed");
        assert_eq!(name_of(b""), None);
        let end = whole
            .windows(11)
            .position(|part| part == b"Old village")
            .unwrap();
        for length in 0..end + 11 {
            assert_eq!(
                name_of(&packed(&whole[..length])),
                None,
                "cut after {length}"
            );
        }
        // Lists in lists without an end, and a list that says it is longer than the file.
        let deep = [&[LIST, 0, 1, b'a'][..], &[LIST, 0, 0, 0, 1].repeat(100_000)].concat();
        let long = [&[LIST, 0, 1, b'a', 7][..], &i32::MAX.to_be_bytes()].concat();
        for damaged in [deep, long, vec![99, 0, 0]] {
            let start = [&[COMPOUND, 0, 0][..], &damaged].concat();
            assert_eq!(name_of(&packed(&start)), None);
        }
    }

    #[test]
    fn a_file_that_unpacks_to_more_than_a_world_needs_is_given_up() {
        let name = tag(STRING, "LevelName", &string("Far behind"));
        let behind = |bytes: u64| {
            let zeros = vec![0; usize::try_from(bytes).unwrap()];
            let length = i32::try_from(bytes).unwrap().to_be_bytes();
            let much = tag(7, "bytes", &[&length[..], &zeros].concat());
            name_of(&packed(&level(&[much, name.clone()])))
        };
        assert_eq!(behind(LARGEST / 2).as_deref(), Some("Far behind"));
        assert_eq!(behind(LARGEST), None);
    }

    #[test]
    fn every_instance_with_worlds_has_their_names_in_order() {
        let root = tempfile::tempdir().unwrap();
        let put = |path: &str, content: &[u8]| {
            let path = root.path().join("instances").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        };
        let about =
            br#"{ "schema": 1, "name": "A", "game": { "version": "1.1", "type": "release" } }"#;
        put("one/instance.json", about);
        put("none/instance.json", about);
        put(
            "one/.minecraft/saves/World (1)/level.dat",
            &packed(&level(&[tag(STRING, "LevelName", &string("old village"))])),
        );
        put("one/.minecraft/saves/Oakridge/level.dat", b"damaged");
        put(
            "one/.minecraft/saves/Zoo/level.dat",
            &packed(&level(&[tag(STRING, "LevelName", &string("Castle"))])),
        );
        put("one/.minecraft/saves/no world/notes.txt", b"");

        let names = ["Castle", "Oakridge", "old village"]
            .map(str::to_owned)
            .to_vec();
        let instance = "one".to_owned();
        assert_eq!(
            world_names(root.path()).unwrap(),
            [WorldNames { instance, names }]
        );
    }
}
