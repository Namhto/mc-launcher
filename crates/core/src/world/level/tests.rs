use std::fs;
use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;

use super::*;

/// A value with its tag and its name.
pub(in crate::world) fn tag(tag: u8, name: &str, value: &[u8]) -> Vec<u8> {
    [&[tag], &string(name)[..], value].concat()
}

pub(in crate::world) fn string(text: &str) -> Vec<u8> {
    let length = u16::try_from(text.len()).unwrap();
    [&length.to_be_bytes(), text.as_bytes()].concat()
}

pub(in crate::world) fn compound(values: &[Vec<u8>]) -> Vec<u8> {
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

pub(in crate::world) fn packed(content: &[u8]) -> Vec<u8> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::fast());
    packer.write_all(content).unwrap();
    packer.finish().unwrap()
}

fn read_from(content: &[u8]) -> (Level, io::Result<()>) {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), content).unwrap();
    read(file.path())
}

fn name_of(content: &[u8]) -> Option<String> {
    read_from(content).0.name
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
        Some("Red castle")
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

/// The packed file of a world with these values.
pub(in crate::world) fn level_dat(data: &[Vec<u8>]) -> Vec<u8> {
    packed(&level(data))
}

pub(in crate::world) fn int(name: &str, value: i32) -> Vec<u8> {
    tag(INT, name, &value.to_be_bytes())
}

/// A version as a world names it.
pub(in crate::world) fn version(name: &str) -> Vec<u8> {
    let about = [
        int("Id", 4189),
        tag(STRING, "Series", &string("main")),
        tag(STRING, "Name", &string(name)),
        tag(BYTE, "Snapshot", &[0]),
    ];
    tag(COMPOUND, "Version", &compound(&about))
}

/// The values that every version writes, behind others that nobody asks for.
fn usual() -> Vec<Vec<u8>> {
    let mut data = before();
    // Its own values are below.
    data.retain(|value| !value.windows(11).any(|part| part == b"DataVersion"));
    data.retain(|value| !value.windows(8).any(|part| part == b"hardcore"));
    data.extend([
        tag(LONG, "LastPlayed", &1_797_518_200_123_i64.to_be_bytes()),
        int("GameType", 1),
        tag(LONG, "RandomSeed", &(-77_i64).to_be_bytes()),
        int("DataVersion", 4189),
        version("1.21.4"),
        tag(STRING, "LevelName", &string("Old village")),
    ]);
    data
}

#[test]
fn a_world_says_how_it_is_played_and_which_version_saved_it() {
    let (level, done) = read_from(&level_dat(&usual()));
    done.unwrap();
    let expected = Level {
        name: Some("Old village".to_owned()),
        mode: Some(1),
        is_hardcore: false,
        last_played: Some(1_797_518_200_123),
        data_version: Some(4189),
        version: Some("1.21.4".to_owned()),
        seed: Some(-77),
    };
    assert_eq!(level, expected);
}

/// Version 26.1 put it into a compound of its own.
#[test]
fn hardcore_is_found_in_both_places() {
    let is_hardcore = |value: Vec<u8>| {
        let (level, done) = read_from(&level_dat(&[usual(), vec![value]].concat()));
        done.unwrap();
        assert_eq!(level.version.as_deref(), Some("1.21.4"));
        level.is_hardcore
    };
    let difficulty = |value: u8| {
        let settings = [
            tag(STRING, "difficulty", &string("hard")),
            tag(BYTE, "hardcore", &[value]),
            tag(BYTE, "locked", &[1]),
        ];
        tag(COMPOUND, "difficulty_settings", &compound(&settings))
    };
    assert!(is_hardcore(tag(BYTE, "hardcore", &[1])));
    assert!(!is_hardcore(tag(BYTE, "hardcore", &[0])));
    assert!(is_hardcore(difficulty(1)));
    assert!(!is_hardcore(difficulty(0)));
    // Somewhere else it is about something else.
    let player = compound(&[tag(BYTE, "hardcore", &[1])]);
    assert!(!is_hardcore(tag(COMPOUND, "Player", &player)));
}

#[test]
fn what_was_read_before_the_damage_is_kept() {
    let whole = level(&[usual(), vec![int("Behind", 7)]].concat());
    let behind = whole.windows(6).position(|part| part == b"Behind").unwrap();
    let (level, done) = read_from(&packed(&whole[..behind]));
    assert_eq!(done.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    assert_eq!(level.name.as_deref(), Some("Old village"));
    assert_eq!(level.mode, Some(1));
}

#[test]
fn a_file_without_the_values_of_a_world_is_damaged() {
    for content in [
        compound(&[]),
        tag(COMPOUND, "", &compound(&[])),
        tag(
            COMPOUND,
            "",
            &compound(&[tag(STRING, "Data", &string("a"))]),
        ),
        tag(LIST, "", &[0; 5]),
    ] {
        read_from(&packed(&content)).1.unwrap_err();
    }
}
