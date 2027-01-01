//! Reads the `level.dat` of a world, a packed file in the format NBT. It is a reader of our own, because the launcher
//! needs a few values out of a format that the libraries for it read as a whole. Everything else is passed over.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;

use crate::signs::{on_one_line, without_colours};

/// More than any `level.dat` holds, also with many mods. A file that unpacks without an end stops here.
pub(super) const LARGEST: u64 = 64 * 1024 * 1024;

/// How deep lists and compounds can be inside each other. The game allows no more either.
const DEEPEST: u32 = 512;

/// As much of a name as anybody needs to know a world by. The rest is cut.
const LONGEST: usize = 100;

/// What the file says, as far as it says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Level {
    /// The name that the game shows.
    pub name: Option<String>,
    /// The number of the game mode.
    pub mode: Option<i32>,
    pub is_hardcore: bool,
    /// In milliseconds since 1970.
    pub last_played: Option<i64>,
    /// The number of the version that saved it, which it has since 1.9, and the name of that version.
    pub data_version: Option<i32>,
    pub version: Option<String>,
    /// What the land is made from. From 26.1 on it is in a file of its own.
    pub seed: Option<i64>,
}

/// Reads the file. With an error comes what was read before it.
pub(super) fn read(file: &Path) -> (Level, io::Result<()>) {
    let mut level = Level::default();
    let done = File::open(file).and_then(|file| {
        let unpacked = GzDecoder::new(BufReader::new(file)).take(LARGEST);
        level.read_data(&mut BufReader::new(unpacked))
    });
    (level, done)
}

/// The file with the seed from 26.1 on, below the folder of the world.
const LAND: &str = "data/minecraft/world_gen_settings.dat";

/// The seed of a world, wherever its version has it.
pub(super) fn seed(world: &Path) -> Option<i64> {
    let level = read(&world.join(super::LEVEL)).0;
    level.seed.or_else(|| {
        let unpacked = GzDecoder::new(BufReader::new(File::open(world.join(LAND)).ok()?));
        let mut from = BufReader::new(unpacked.take(LARGEST));
        let mut seed = None;
        if number::<1>(&mut from).ok()? != [COMPOUND] {
            return None;
        }
        text(&mut from).ok()?;
        // What comes after the seed does not matter, and so neither does an error there.
        let _ = each(&mut from, 0, |from, tag, name| {
            let is_it = (tag, name) == (COMPOUND, "data");
            if is_it {
                each(from, 1, |from, tag, name| {
                    take_seed(from, tag, name, &mut seed)
                })?;
            }
            Ok(is_it)
        });
        seed
    })
}

/// Takes the seed, which has this name from 1.16 on.
fn take_seed(
    from: &mut impl Read,
    tag: u8,
    name: &str,
    seed: &mut Option<i64>,
) -> io::Result<bool> {
    let is_it = (tag, name) == (LONG, "seed");
    if is_it {
        *seed = Some(i64::from_be_bytes(number(from)?));
    }
    Ok(is_it)
}

const END: u8 = 0;
const BYTE: u8 = 1;
const INT: u8 = 3;
const LONG: u8 = 4;
const STRING: u8 = 8;
const LIST: u8 = 9;
const COMPOUND: u8 = 10;

impl Level {
    /// Reads the compound `Data`. What comes after it is not read.
    fn read_data(&mut self, from: &mut impl Read) -> io::Result<()> {
        if number::<1>(from)? != [COMPOUND] {
            return Err(io::ErrorKind::InvalidData.into());
        }
        text(from)?;
        loop {
            let [tag] = number(from)?;
            // It is no world without it.
            if tag == END {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if text(from)? == "Data" && tag == COMPOUND {
                return each(from, 0, |from, tag, name| self.take(from, tag, name));
            }
            pass_over(from, tag, 0)?;
        }
    }

    /// Takes a value of `Data`, and says whether it was one that is needed.
    fn take(&mut self, from: &mut impl Read, tag: u8, name: &str) -> io::Result<bool> {
        match (tag, name) {
            (STRING, "LevelName") => self.name = shown(&text(from)?),
            (INT, "GameType") => self.mode = Some(i32::from_be_bytes(number(from)?)),
            (LONG, "LastPlayed") => self.last_played = Some(i64::from_be_bytes(number(from)?)),
            (INT, "DataVersion") => self.data_version = Some(i32::from_be_bytes(number(from)?)),
            (BYTE, "hardcore") => self.is_hardcore = number(from)? != [0],
            (LONG, "RandomSeed") => self.seed = Some(i64::from_be_bytes(number(from)?)),
            // Where it was from 1.16 on.
            (COMPOUND, "WorldGenSettings") => each(from, 1, |from, tag, name| {
                take_seed(from, tag, name, &mut self.seed)
            })?,
            // Where it is from 26.1 on.
            (COMPOUND, "difficulty_settings") => each(from, 1, |from, tag, name| {
                let is_it = (tag, name) == (BYTE, "hardcore");
                if is_it {
                    self.is_hardcore = number(from)? != [0];
                }
                Ok(is_it)
            })?,
            (COMPOUND, "Version") => each(from, 1, |from, tag, name| {
                let is_it = (tag, name) == (STRING, "Name");
                if is_it {
                    self.version = shown(&text(from)?);
                }
                Ok(is_it)
            })?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// A name as the player reads it, when there is anything to read. The file can come from anybody.
fn shown(name: &str) -> Option<String> {
    let plain = on_one_line(&without_colours(name));
    let plain: String = plain.chars().take(LONGEST).collect();
    (!plain.is_empty()).then_some(plain)
}

/// Goes through the values of a compound. `take` reads the one that it is given and says so, or leaves it.
fn each<R: Read>(
    from: &mut R,
    depth: u32,
    mut take: impl FnMut(&mut R, u8, &str) -> io::Result<bool>,
) -> io::Result<()> {
    loop {
        let [tag] = number(from)?;
        if tag == END {
            return Ok(());
        }
        let name = text(from)?;
        if !take(from, tag, &name)? {
            pass_over(from, tag, depth)?;
        }
    }
}

fn pass_over(from: &mut impl Read, tag: u8, depth: u32) -> io::Result<()> {
    if depth > DEEPEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let bytes = match tag {
        BYTE => 1,
        2 => 2,
        INT | 5 => 4,
        LONG | 6 => 8,
        7 => length(from)?,
        STRING => u64::from(u16::from_be_bytes(number(from)?)),
        LIST => {
            let [tag] = number(from)?;
            let items = length(from)?;
            // Only an empty list is one of nothing.
            for _ in 0..if tag == END { 0 } else { items } {
                pass_over(from, tag, depth + 1)?;
            }
            0
        }
        COMPOUND => {
            each(from, depth + 1, |_, _, _| Ok(false))?;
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
pub(super) mod tests;
