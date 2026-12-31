use tempfile::TempDir;

use super::level::tests::{compound, int, level_dat, string, tag, version};
use super::*;

const LONG: u8 = 4;
const STRING: u8 = 8;

/// A folder with worlds.
struct Saves(TempDir);

impl Saves {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn put(&self, path: &str, content: &[u8]) -> &Self {
        let path = self.0.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    /// The worlds as an instance of 1.21.4 sees them. `data_version` is what its client says.
    fn list_with(&self, data_version: Option<i64>) -> Vec<World> {
        list(self.0.path(), &opener("1.21.4", data_version, &releases())).unwrap()
    }

    fn list(&self) -> Vec<World> {
        self.list_with(Some(4189))
    }
}

fn releases() -> Releases {
    let all = ["1.8.9", "1.9", "1.21.4", "26.1"];
    all.into_iter().map(str::to_owned).zip(1..).collect()
}

fn opener<'a>(game: &'a str, data_version: Option<i64>, releases: &'a Releases) -> Opener<'a> {
    Opener {
        game,
        data_version,
        releases,
    }
}

fn named(name: &str) -> Vec<u8> {
    tag(STRING, "LevelName", &string(name))
}

fn played(seconds: i64) -> Vec<u8> {
    tag(LONG, "LastPlayed", &(seconds * 1000 + 999).to_be_bytes())
}

/// The `level.dat` of a world that 1.21.4 has saved, played at a moment in seconds since 1970.
pub(crate) fn whole(name: &str, seconds: i64) -> Vec<u8> {
    let saved = [int("DataVersion", 4189), version("1.21.4")];
    level_dat(
        &[
            &saved[..],
            &[named(name), played(seconds), int("GameType", 0)],
        ]
        .concat(),
    )
}

#[test]
fn a_world_is_what_its_file_and_its_folder_say() {
    let saves = Saves::new();
    let level = whole("Oakridge", 1_797_518_200);
    saves
        .put("World (1)/level.dat", &level)
        .put("World (1)/region/r.0.0.mca", &[0; 4000])
        .put(
            "World (1)/dimensions/minecraft/overworld/region/r.0.0.mca",
            &[0; 200],
        )
        .put("World (1)/icon.png", b"picture")
        .put("no world/notes.txt", b"")
        .put("a file", b"");

    let worlds = saves.list();

    let picture = worlds[0].picture.clone();
    assert!(picture.as_ref().unwrap().ends_with("-7"), "{picture:?}");
    let expected = World {
        shown_folder: "World (1)".to_owned(),
        folder: "World (1)".to_owned(),
        name: "Oakridge".to_owned(),
        mode: Some(WorldMode::Survival),
        last_played: Some(1_797_518_200),
        size: level.len() as u64 + 4207,
        saved_in: None,
        fault: None,
        picture,
    };
    assert_eq!(worlds, [expected]);
    assert_eq!(count(saves.0.path()), 1);
}

/// Both as the game writes them: the layout until 1.21.11, and the one from 26.1 on, which has the mode in the same
/// place and the rest of the settings in others.
#[test]
fn worlds_of_both_layouts_are_read() {
    let saves = Saves::new();
    let old = [
        tag(1, "hardcore", &[1]),
        int("DataVersion", 4189),
        int("GameType", 0),
        named("Old"),
        played(20),
    ];
    let hardcore = compound(&[tag(1, "hardcore", &[1])]);
    let new = [
        tag(10, "difficulty_settings", &hardcore),
        int("DataVersion", 4786),
        int("GameType", 0),
        named("New"),
        played(30),
        version("26.1"),
    ];
    saves
        .put("Old/level.dat", &level_dat(&old))
        .put("Old/region/r.0.0.mca", &[0; 10])
        .put("Old/playerdata/player.dat", b"")
        .put("New/level.dat", &level_dat(&new))
        .put(
            "New/dimensions/minecraft/overworld/region/r.0.0.mca",
            &[0; 10],
        )
        .put("New/players/data/player.dat", b"");

    let seen = saves.list().into_iter().map(|world| {
        let saved_in = world.saved_in.and_then(|saved| saved.version);
        (world.name, world.mode, world.last_played, saved_in)
    });
    let hardcore = Some(WorldMode::Hardcore);
    let expected = [
        (
            "New".to_owned(),
            hardcore,
            Some(30),
            Some("26.1".to_owned()),
        ),
        ("Old".to_owned(), hardcore, Some(20), None),
    ];
    assert_eq!(seen.collect::<Vec<_>>(), expected);
}

#[test]
fn the_world_played_last_is_the_first() {
    let saves = Saves::new();
    saves
        .put("a/level.dat", &whole("b", 10))
        .put("b/level.dat", &whole("A", 10))
        .put("c/level.dat", &whole("Late", 30))
        .put("d/level.dat", b"damaged")
        .put("e/level.dat", &whole("A", 10));
    let folders = saves.list().into_iter().map(|world| world.folder);
    assert_eq!(folders.collect::<Vec<_>>(), ["c", "b", "e", "a", "d"]);
}

#[test]
fn a_world_that_cannot_be_read_is_there_with_the_reason() {
    let saves = Saves::new();
    let whole = level_dat(&[named("Half"), int("GameType", 1), version("1.8")]);
    saves
        .put(
            "Damaged/level.dat",
            b"damaged, and longer than the head of a packed file",
        )
        .put("Damaged/region/r.0.0.mca", &[0; 10])
        .put("New World/level.dat", &whole[..whole.len() - 12])
        .put("Only the old one/level.dat_old", &whole);

    let seen = saves.list().into_iter().map(|world| {
        assert_eq!((world.last_played, world.saved_in), (None, None));
        (world.name, world.fault, world.size > 0)
    });
    let damaged = Some(WorldFault::Damaged);
    let expected = ["Damaged", "Half", "Only the old one"];
    let expected = expected.map(|name| (name.to_owned(), damaged, true));
    assert_eq!(seen.collect::<Vec<_>>(), expected);
    assert_eq!(count(saves.0.path()), 3);
}

/// As an antivirus program does it, or one that makes a backup.
#[cfg(windows)]
#[test]
fn a_file_that_another_program_holds_is_closed_and_not_damaged() {
    use std::os::windows::fs::OpenOptionsExt;

    let saves = Saves::new();
    saves.put("Held/level.dat", &whole("Mine", 10));
    let path = saves.0.path().join("Held/level.dat");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap();
    assert_eq!(saves.list()[0].fault, Some(WorldFault::Closed));
    drop(held);
    assert_eq!(saves.list()[0].fault, None);
}

#[test]
fn the_mode_is_known_by_its_number() {
    let mode = |number: i32| {
        let level = Level {
            mode: Some(number),
            ..Level::default()
        };
        mode_of(&level)
    };
    let known = [0, 1, 2, 3].map(|number| mode(number).unwrap());
    let expected = [
        WorldMode::Survival,
        WorldMode::Creative,
        WorldMode::Adventure,
        WorldMode::Spectator,
    ];
    assert_eq!(known, expected);
    assert_eq!((mode(4), mode(-1)), (None, None));
    assert_eq!(mode_of(&Level::default()), None);
}

#[test]
fn a_moment_that_no_calendar_has_is_none() {
    let saves = Saves::new();
    let at = |ms: i64| {
        let level = level_dat(&[tag(LONG, "LastPlayed", &ms.to_be_bytes())]);
        saves.put("a/level.dat", &level).list()[0].last_played
    };
    assert_eq!(at(1000), Some(1));
    assert_eq!(at(LAST_MOMENT * 1000), Some(LAST_MOMENT));
    for wrong in [0, -1000, i64::MIN, i64::MAX, (LAST_MOMENT + 1) * 1000] {
        assert_eq!(at(wrong), None, "{wrong}");
    }
}

/// What an opener says of a world with this number and this version.
fn compared(opener: &Opener, number: Option<i32>, name: Option<&str>) -> Option<SavedIn> {
    let level = Level {
        data_version: number,
        version: name.map(str::to_owned),
        ..Level::default()
    };
    opener.compare(&level)
}

fn saved(version: Option<&str>, age: Option<WorldAge>) -> Option<SavedIn> {
    let version = version.map(str::to_owned);
    Some(SavedIn { version, age })
}

#[test]
fn the_number_of_the_version_decides_when_both_are_known() {
    let releases = releases();
    let now = opener("1.21.4", Some(4189), &releases);
    let (newer, older) = (Some(WorldAge::Newer), Some(WorldAge::Older));
    // A version can go by another name in the worlds than in the list of Mojang.
    assert_eq!(compared(&now, Some(4189), Some("1.21.4 of mine")), None);
    assert_eq!(compared(&now, Some(4189), None), None);
    let snapshot = "25w02a";
    assert_eq!(
        compared(&now, Some(4298), Some(snapshot)),
        saved(Some(snapshot), newer)
    );
    assert_eq!(
        compared(&now, Some(4082), Some("1.21.3")),
        saved(Some("1.21.3"), older)
    );
    assert_eq!(compared(&now, Some(4298), None), saved(None, newer));
}

#[test]
fn without_the_numbers_the_dates_decide() {
    let releases = releases();
    let now = opener("1.21.4", None, &releases);
    let (newer, older) = (Some(WorldAge::Newer), Some(WorldAge::Older));
    assert_eq!(compared(&now, Some(4189), Some("1.21.4")), None);
    assert_eq!(
        compared(&now, None, Some("26.1")),
        saved(Some("26.1"), newer)
    );
    assert_eq!(compared(&now, None, Some("1.9")), saved(Some("1.9"), older));
    // Nobody knows when that was.
    assert_eq!(
        compared(&now, None, Some("20w14∞")),
        saved(Some("20w14∞"), None)
    );
    // The number of the client does not help without that of the world.
    let numbered = opener("1.21.4", Some(4189), &releases);
    assert_eq!(
        compared(&numbered, None, Some("1.9")),
        saved(Some("1.9"), older)
    );
}

#[test]
fn a_client_with_a_number_is_newer_than_every_world_without_one() {
    // The launcher has no list of the versions yet.
    let none = Releases::default();
    let of = |number| compared(&opener("1.21.4", number, &none), None, None);
    assert_eq!(of(Some(4189)), saved(None, Some(WorldAge::Older)));
    assert_eq!(of(None), None);
}

#[test]
fn a_folder_from_a_stranger_does_not_turn_its_name_around() {
    let saves = Saves::new();
    saves.put("Mine\u{202e}\u{200b}/level.dat", b"damaged");
    let world = &saves.list()[0];
    assert_eq!(
        (&*world.name, &*world.shown_folder, &*world.folder),
        ("Mine", "Mine", "Mine\u{202e}\u{200b}")
    );
    assert_eq!(names(saves.0.path()), ["Mine"]);
}

#[test]
fn the_size_leaves_out_what_a_link_leads_to() {
    let saves = Saves::new();
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("large"), [0; 4096]).unwrap();
    saves.put("a/level.dat", &whole("A", 10));
    let size = saves.list()[0].size;
    let world = saves.0.path().join("a");
    crate::store::link_to(elsewhere.path(), &world.join("elsewhere"));
    // This one would never end.
    crate::store::link_to(&world, &world.join("itself"));
    assert_eq!(saves.list()[0].size, size);
}

#[test]
fn a_world_that_names_no_version_is_from_before_1_9() {
    let releases = releases();
    let age = Some(WorldAge::Older);
    let of = |game| compared(&opener(game, None, &releases), None, None);
    assert_eq!(of("1.21.4"), saved(None, age));
    assert_eq!(of("1.9"), saved(None, age));
    // That one may well have saved it.
    assert_eq!(of("1.8.9"), None);
    assert_eq!(of("a version of somebody"), None);
    // Without the list of versions there is nothing to tell.
    let nothing = Releases::default();
    assert_eq!(
        compared(&opener("1.21.4", None, &nothing), None, None),
        None
    );
}

#[test]
fn without_the_folder_there_are_no_worlds() {
    let saves = Saves::new();
    let releases = releases();
    let opener = opener("1.21.4", None, &releases);
    let missing = saves.0.path().join("saves");
    assert_eq!(list(&missing, &opener).unwrap(), []);
    assert_eq!(count(&missing), 0);
    fs::write(&missing, "a file").unwrap();
    let error = list(&missing, &opener).unwrap_err();
    assert_eq!(error.code, ErrorCode::Storage);
}

#[test]
fn a_world_is_found_by_the_name_of_its_folder_alone() {
    let saves = Saves::new();
    saves
        .put("saves/Mine/level.dat", b"")
        .put("saves/Mine/icon.png", b"picture")
        .put("saves/Notes/notes.txt", b"")
        .put("Outside/level.dat", b"");
    let folder = saves.0.path().join("saves");
    let mine = one(&folder, "Mine").unwrap();
    assert_eq!(mine, folder.join("Mine"));
    let outside = saves.0.path().join("Outside");
    for wrong in [
        "",
        ".",
        "..",
        "../Outside",
        "Mine/.",
        "Notes",
        "Gone",
        outside.to_str().unwrap(),
    ] {
        let error = one(&folder, wrong).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{wrong:?}");
    }
    assert_eq!(picture_of(&mine, 100).unwrap(), b"picture");
    assert_eq!(picture_of(&mine, 3).unwrap(), b"pic");
    assert_eq!(picture_of(&outside, 100), None);
}
