use std::cell::RefCell;

use tempfile::TempDir;
use zip::CompressionMethod;

use super::*;
use crate::world::level::tests::{compound, level_dat, packed, string, tag};

const LONG: u8 = 4;
const STRING: u8 = 8;
const COMPOUND: u8 = 10;

/// The folders of an instance with worlds and backups.
struct Bench {
    _folder: TempDir,
    places: Places,
}

impl Bench {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_owned();
        let places = Places {
            saves: root.join("saves"),
            backups: root.join("backups"),
            root,
        };
        Self {
            _folder: folder,
            places,
        }
    }

    /// A world with this seed and a file that says which state it is in.
    fn world(&self, folder: &str, name: &str, seed: i64, state: &str) -> PathBuf {
        let world = self.places.saves.join(folder);
        fs::create_dir_all(world.join("region")).unwrap();
        let name = tag(STRING, "LevelName", &string(name));
        fs::write(world.join("level.dat"), level_dat(&[name, seed_of(seed)])).unwrap();
        fs::write(world.join("region/r.0.0.mca"), state).unwrap();
        world
    }

    fn back_up(&self, folder: &str) -> Result<Text> {
        self.keep(folder, None)
    }

    fn keep(&self, folder: &str, most: Option<u8>) -> Result<Text> {
        self.places.back_up(folder, most, &progress(&|_| {}))
    }

    fn delete(&self, folder: &str) -> Result<Text> {
        self.places.delete(folder, None, &progress(&|_| {}))
    }

    fn restore(&self, file: &str, to: RestoreTo) -> Result<Text> {
        self.places.restore(file, to, None, &progress(&|_| {}))
    }

    fn backups(&self) -> Vec<WorldBackup> {
        self.places.backups().unwrap()
    }

    fn state(&self, folder: &str) -> String {
        fs::read_to_string(self.places.saves.join(folder).join("region/r.0.0.mca")).unwrap()
    }

    /// The folders of the worlds, in the order of the alphabet.
    fn worlds(&self) -> Vec<String> {
        names_in(&self.places.saves)
    }

    fn has_nothing_aside(&self) -> bool {
        names_in(&self.places.root.join(WORLDS)).is_empty()
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn seed_of(seed: i64) -> Vec<u8> {
    tag(LONG, "RandomSeed", &seed.to_be_bytes())
}

fn progress(percent: &dyn Fn(u8)) -> Progress<'_> {
    static NOBODY_STOPS: std::sync::LazyLock<CancellationToken> =
        std::sync::LazyLock::new(CancellationToken::new);
    Progress {
        percent,
        stop: &NOBODY_STOPS,
    }
}

/// An archive with these files and this comment.
fn archive(path: &Path, comment: &str, files: &[(&str, &str)]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut archive = ZipWriter::new(File::create(path).unwrap());
    for (name, content) in files {
        archive
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        archive.write_all(content.as_bytes()).unwrap();
    }
    archive.set_comment(comment).unwrap();
    archive.finish().unwrap();
}

/// What the launcher writes about a backup of this folder.
fn comment(folder: &str) -> String {
    format!(
        r#"{{"mcLauncherBackup":1,"folder":{},"name":"Oakridge","made":1000,"reason":"player"}}"#,
        serde_json::to_string(folder).unwrap()
    )
}

#[test]
fn a_backup_is_a_zip_with_the_folder_of_the_world_and_says_of_what_it_is() {
    let bench = Bench::new();
    let world = bench.world("World (1)", "Oakridge", 7, "first");
    fs::write(world.join("session.lock"), "").unwrap();
    fs::create_dir(world.join("playerdata")).unwrap();
    let heard = RefCell::new(Vec::new());

    let said = bench.places.back_up(
        "World (1)",
        None,
        &progress(&|percent| heard.borrow_mut().push(percent)),
    );

    assert_eq!(said.unwrap(), "The backup is ready");
    let all = bench.backups();
    let [backup] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(backup.world.as_deref(), Some("World (1)"));
    assert_eq!(backup.name, "Oakridge");
    assert_eq!(backup.reason, BackupReason::Player);
    assert!((now() / 1000 - backup.made).abs() < 60, "{backup:?}");
    // The name says of which world and when.
    let expected = format!("World (1), {}.zip", moment(backup.made));
    assert_eq!(backup.file, expected);
    let path = bench.places.place(&backup.file).unwrap();
    assert_eq!(backup.size, fs::metadata(&path).unwrap().len());
    let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
    let mut names: Vec<String> = (0..archive.len())
        .map(|at| archive.by_index(at).unwrap().name().unwrap().into_owned())
        .collect();
    names.sort();
    let expected = [
        "World (1)/level.dat",
        "World (1)/playerdata/",
        "World (1)/region/",
        "World (1)/region/r.0.0.mca",
    ];
    assert_eq!(names, expected);
    assert_eq!(heard.borrow().last(), Some(&99));
    assert!(heard.borrow().is_sorted(), "{heard:?}");
    assert!(bench.has_nothing_aside());
}

#[test]
fn a_moment_is_written_in_signs_that_a_file_can_have() {
    let written = moment(1_797_518_200);

    let numbers: String = written.replace(|sign: char| sign.is_ascii_digit(), "0");
    assert_eq!(numbers, "0000-00-00 00.00.00");
    assert!(written.starts_with("2026-12-1"), "{written}");
}

#[test]
fn two_backups_of_one_moment_are_two_files() {
    let bench = Bench::new();
    let about = About {
        mc_launcher_backup: 1,
        folder: "World".to_owned(),
        name: "World".to_owned(),
        seed: None,
        state: None,
        made: 1000,
        reason: BackupReason::Player,
    };
    let first = bench.places.free_place(&about);
    archive(&first, "", &[]);

    let second = bench.places.free_place(&about);

    assert_ne!(first, second);
    assert!(second.to_string_lossy().ends_with(" (2).zip"), "{second:?}");
    let long = About {
        folder: "ä".repeat(255),
        ..about
    };
    let name = bench.places.free_place(&long);
    let name = name.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.chars().count() < 140, "{name}");
}

#[test]
fn a_world_that_is_open_is_not_backed_up() {
    let bench = Bench::new();
    let world = bench.world("World", "World", 7, "first");
    let lock = File::create(world.join("session.lock")).unwrap();
    // As the game holds it.
    lock.lock().unwrap();

    for refused in [bench.back_up("World"), bench.delete("World")] {
        let error = refused.unwrap_err();
        assert_eq!(error.code, ErrorCode::GameRunning, "{error}");
        assert_eq!(
            error.message,
            "The game has this world open. Close the game first, then try again."
        );
    }
    assert!(bench.backups().is_empty());
    assert_eq!(bench.worlds(), ["World"]);

    drop(lock);
    bench.back_up("World").unwrap();
    assert_eq!(bench.backups().len(), 1);
}

#[test]
fn a_backup_becomes_a_new_world_beside_the_others() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, "first");
    bench.back_up("World").unwrap();
    bench.world("World", "Oakridge", 7, "second");
    let file = bench.backups()[0].file.clone();

    let said = bench.restore(&file, RestoreTo::New).unwrap();
    bench.restore(&file, RestoreTo::New).unwrap();

    assert_eq!(said, "The world is back, beside the one that is there now");
    assert_eq!(bench.worlds(), ["World", "World (1)", "World (2)"]);
    assert_eq!(bench.state("World"), "second");
    assert_eq!(bench.state("World (1)"), "first");
    assert_eq!(bench.backups().len(), 1);
    assert!(bench.has_nothing_aside());
}

#[test]
fn a_backup_takes_the_place_of_the_world_which_gets_one_first() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, "first");
    bench.back_up("World").unwrap();
    let world = bench.world("World", "Oakridge", 7, "second");
    fs::write(world.join("new.dat"), "").unwrap();
    let file = bench.backups()[0].file.clone();

    bench.restore(&file, RestoreTo::Replace).unwrap();

    assert_eq!(bench.worlds(), ["World"]);
    assert_eq!(bench.state("World"), "first");
    assert!(!world.join("new.dat").exists());
    let backups = bench.backups();
    let reasons: Vec<_> = backups.iter().map(|one| one.reason).collect();
    assert_eq!(reasons, [BackupReason::BeforeRestore, BackupReason::Player]);
    assert!(bench.has_nothing_aside());

    // And so the player can go back again.
    bench.restore(&backups[0].file, RestoreTo::Replace).unwrap();
    assert_eq!(bench.state("World"), "second");
}

#[test]
fn a_world_that_is_open_keeps_its_place() {
    let bench = Bench::new();
    let world = bench.world("World", "Oakridge", 7, "first");
    bench.back_up("World").unwrap();
    let file = bench.backups()[0].file.clone();
    bench.world("World", "Oakridge", 7, "second");
    let lock = File::create(world.join("session.lock")).unwrap();
    lock.lock().unwrap();

    let error = bench.restore(&file, RestoreTo::Replace).unwrap_err();

    assert_eq!(error.code, ErrorCode::GameRunning);
    drop(lock);
    assert_eq!(bench.state("World"), "second");
    assert_eq!(bench.backups().len(), 1);
    assert!(bench.has_nothing_aside());
}

#[test]
fn a_deleted_world_has_a_backup_and_comes_back_from_it() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, "first");
    bench.world("Other", "Other", 8, "other");
    bench.back_up("World").unwrap();

    bench.delete("World").unwrap();

    assert_eq!(bench.worlds(), ["Other"]);
    assert!(bench.has_nothing_aside());
    let backups = bench.backups();
    assert!(backups.iter().all(|one| one.world.is_none()), "{backups:?}");
    assert_eq!(backups[0].reason, BackupReason::BeforeDelete);
    assert_eq!(backups[0].name, "Oakridge");

    // Another world that got the same folder is not the one of the backups.
    bench.world("World", "New", 9, "new");
    assert!(bench.backups().iter().all(|one| one.world.is_none()));
    // So nothing takes its place either.
    bench.restore(&backups[0].file, RestoreTo::Replace).unwrap();
    assert_eq!(bench.worlds(), ["Other", "World", "World (1)"]);
    assert_eq!(bench.state("World"), "new");
    assert_eq!(bench.state("World (1)"), "first");
    fs::remove_dir_all(bench.places.saves.join("World")).unwrap();

    let said = bench.restore(&backups[0].file, RestoreTo::New).unwrap();
    assert_eq!(said, "The world is back");
    assert_eq!(bench.state("World"), "first");
    let backups = bench.backups();
    assert!(backups.iter().all(|one| one.world.is_some()), "{backups:?}");
}

#[cfg(windows)]
#[test]
fn a_world_that_cannot_go_stays_and_no_backup_says_that_it_was_deleted() {
    use std::os::windows::fs::OpenOptionsExt;

    let bench = Bench::new();
    let world = bench.world("World", "Oakridge", 7, "first");
    // It lets others read the file and keeps the folder where it is.
    let mut only_read = File::options();
    let used = only_read.read(true).share_mode(1);
    let used = used.open(world.join("region/r.0.0.mca")).unwrap();

    let error = bench.delete("World").unwrap_err();

    assert_eq!(error.code, ErrorCode::Storage);
    assert!(error.message.contains("could not delete the world"));
    drop(used);
    assert_eq!(bench.state("World"), "first");
    assert!(bench.backups().is_empty());
}

#[test]
fn only_so_many_backups_of_a_world_are_kept() {
    let bench = Bench::new();
    bench.world("Other", "Other", 8, "other");
    bench.back_up("Other").unwrap();
    for state in ["one", "two", "three"] {
        bench.world("World", "Oakridge", 7, state);
        bench.back_up("World").unwrap();
    }
    let of_world = || -> Vec<String> {
        let all = bench.backups().into_iter();
        let of_it = all.filter(|one| one.name == "Oakridge");
        of_it.map(|one| one.file).collect()
    };
    let before = of_world();
    assert_eq!(before.len(), 3);

    bench.world("World", "Oakridge", 7, "four");
    bench.keep("World", Some(2)).unwrap();

    let after = of_world();
    assert_eq!(after.len(), 2);
    assert_eq!(after[1], before[0]);
    assert_eq!(bench.backups().len(), 3);

    // The one that a world came from stays, though there are more now.
    let done = bench
        .places
        .restore(&before[0], RestoreTo::Replace, Some(1), &progress(&|_| {}));
    done.unwrap();
    assert_eq!(bench.state("World"), "three");
    let left = of_world();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.contains(&before[0]));

    // Even a limit of none keeps the newest.
    bench.keep("World", Some(0)).unwrap();
    assert_eq!(of_world().len(), 1);
}

#[test]
fn the_new_backup_stays_though_older_ones_have_a_later_date() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, "first");
    // The clock was ahead when these were made.
    let later = now() + 86_400_000;
    for number in 0..3 {
        let about = comment("World").replace(
            "\"made\":",
            &format!("\"made\":{},\"was\":", later + number),
        );
        let path = bench.places.backups.join(format!("later {number}.zip"));
        archive(&path, &about, &[("World/level.dat", "")]);
    }
    assert_eq!(bench.backups().len(), 3);

    let deleted = bench.places.delete("World", Some(3), &progress(&|_| {}));

    deleted.unwrap();
    let all = bench.backups();
    let new = all
        .iter()
        .find(|one| one.reason == BackupReason::BeforeDelete);
    assert_eq!(all.len(), 3);
    bench.restore(&new.unwrap().file, RestoreTo::New).unwrap();
    assert_eq!(bench.state("World"), "first");
}

#[test]
fn all_that_goes_into_a_backup_comes_out_again() {
    let bench = Bench::new();
    // Windows of today takes these names, and once they were devices.
    let folder = "aux.old";
    bench.world(folder, "Oakridge", 7, "first");
    let odd = bench
        .places
        .saves
        .join(folder)
        .join("datapacks/con.d/aux.mcfunction");
    fs::create_dir_all(odd.parent().unwrap()).unwrap();
    fs::write(&odd, "say hello").unwrap();

    bench
        .places
        .delete(folder, None, &progress(&|_| {}))
        .unwrap();

    assert!(!odd.exists());
    let file = bench.backups()[0].file.clone();
    bench.restore(&file, RestoreTo::New).unwrap();
    assert_eq!(fs::read_to_string(&odd).unwrap(), "say hello");
}

#[test]
fn a_new_world_in_the_same_folder_leaves_the_backups_of_the_deleted_one() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, "first");
    bench.delete("World").unwrap();
    bench.world("World", "Oakridge", 9, "another");

    for _ in 0..2 {
        bench.keep("World", Some(1)).unwrap();
    }

    let reasons: Vec<BackupReason> = bench.backups().iter().map(|one| one.reason).collect();
    assert_eq!(reasons, [BackupReason::Player, BackupReason::BeforeDelete]);
}

#[test]
fn a_world_comes_back_when_the_new_one_does_not_go() {
    let bench = Bench::new();
    let world = bench.world("World", "Oakridge", 7, "first");
    let aside = bench.places.root.join("aside");
    fs::create_dir(&aside).unwrap();

    let swapped = swap(&aside.join("new"), &world, &aside.join("old"));

    swapped.unwrap_err();
    assert_eq!(bench.state("World"), "first");
    assert!(names_in(&aside).is_empty());
}

/// A world that is deleted has nothing else than its backup.
#[cfg(windows)]
#[test]
fn a_world_that_could_not_be_restored_is_not_deleted() {
    for odd in ["prn", "with a dot.", "with a space "] {
        let bench = Bench::new();
        let world = bench.world("World", "Oakridge", 7, "first");
        // In this form of a path Windows takes every name as it stands.
        let world = fs::canonicalize(world).unwrap();
        fs::write(world.join(odd), "mine").unwrap();

        let error = bench.delete("World").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput, "{odd:?}: {error}");
        assert_eq!(bench.state("World"), "first");
        assert_eq!(fs::read_to_string(world.join(odd)).unwrap(), "mine");
        assert!(bench.backups().is_empty() && bench.has_nothing_aside());
    }
}

#[test]
fn a_backup_of_a_newer_launcher_is_not_listed() {
    let bench = Bench::new();
    let level = [("World/level.dat", "")];
    let newer = comment("World").replace(r#""mcLauncherBackup":1"#, r#""mcLauncherBackup":2"#);
    archive(&bench.places.backups.join("newer.zip"), &newer, &level);
    archive(
        &bench.places.backups.join("known.zip"),
        &comment("World"),
        &level,
    );

    let files: Vec<String> = bench.backups().into_iter().map(|one| one.file).collect();

    assert_eq!(files, ["known.zip"]);
}

#[test]
fn work_that_is_stopped_leaves_nothing_behind() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, "first");
    bench.back_up("World").unwrap();
    let file = bench.backups()[0].file.clone();
    let stop = CancellationToken::new();
    stop.cancel();
    let stopped = Progress {
        percent: &|_| {},
        stop: &stop,
    };

    let all = [
        bench.places.back_up("World", None, &stopped),
        bench.places.delete("World", None, &stopped),
        bench.places.restore(&file, RestoreTo::New, None, &stopped),
        bench
            .places
            .restore(&file, RestoreTo::Replace, None, &stopped),
    ];

    for one in all {
        assert_eq!(one.unwrap_err().code, ErrorCode::Cancelled);
    }
    assert_eq!(bench.worlds(), ["World"]);
    assert_eq!(bench.backups().len(), 1);
    assert!(bench.has_nothing_aside());
}

#[test]
fn a_zip_of_somebody_else_is_no_backup() {
    let bench = Bench::new();
    let backups = &bench.places.backups;
    assert!(bench.backups().is_empty());
    archive(&backups.join("theirs.zip"), "", &[("a", "b")]);
    archive(&backups.join("other.zip"), "{\"folder\":\"World\"}", &[]);
    archive(&backups.join("no zip.txt"), &comment("World"), &[]);
    for (number, folder) in ["..", "a/b", "a\\b", "C:", "", "NUL", "a."]
        .iter()
        .enumerate()
    {
        archive(
            &backups.join(format!("{number}.zip")),
            &comment(folder),
            &[],
        );
    }
    fs::write(backups.join("broken.zip"), "no archive").unwrap();
    fs::create_dir(backups.join("folder.zip")).unwrap();

    assert_eq!(bench.backups(), []);
    for file in [
        "theirs.zip",
        "broken.zip",
        "gone.zip",
        "../backups/theirs.zip",
        "",
    ] {
        let error = bench.restore(file, RestoreTo::New).unwrap_err();
        assert_eq!(
            error.message, "This backup is not there any more.",
            "{file}"
        );
    }
}

#[test]
fn a_backup_of_a_newer_launcher_with_another_reason_is_one() {
    let bench = Bench::new();
    let comment = comment("World").replace("\"player\"", "\"fullMoon\",\"more\":1");
    archive(&bench.places.backups.join("one.zip"), &comment, &[]);

    assert_eq!(bench.backups()[0].reason, BackupReason::Other);
}

#[test]
fn an_archive_does_not_lead_out_of_the_world() {
    let bench = Bench::new();
    let path = bench.places.backups.join("theirs.zip");
    let level = ("World/level.dat", "");
    for bad in [
        "../out.txt",
        "World/../../out.txt",
        "/out.txt",
        "C:/out.txt",
        "World/level.dat:hidden",
        "World/NUL",
        "Other/out.txt",
    ] {
        archive(&path, &comment("World"), &[level, (bad, "out")]);

        let error = bench.restore("theirs.zip", RestoreTo::New).unwrap_err();

        assert_eq!(error.code, ErrorCode::DamagedFile, "{bad}: {error}");
        assert_eq!(
            error.message,
            "This backup is damaged, so nothing was restored."
        );
        assert!(bench.worlds().is_empty());
        assert_eq!(names_in(&bench.places.root), ["backups", "cache"]);
        assert!(bench.has_nothing_aside());
    }
    archive(&path, &comment("World"), &[("World/notes.txt", "")]);
    let error = bench.restore("theirs.zip", RestoreTo::New).unwrap_err();
    assert!(error.detail.contains("no world in it"), "{error}");
}

#[test]
fn a_backup_with_a_damaged_file_restores_nothing() {
    let bench = Bench::new();
    bench.world("World", "Oakridge", 7, &"a state ".repeat(100));
    bench.back_up("World").unwrap();
    let file = bench.backups()[0].file.clone();
    let path = bench.places.backups.join(&file);
    let mut bytes = fs::read(&path).unwrap();
    let start = b"World/region/r.0.0.mca";
    let at = bytes
        .windows(start.len())
        .position(|part| part == start)
        .unwrap();
    // The content of the file comes after its name.
    for byte in &mut bytes[at + start.len()..][..8] {
        *byte ^= 0x55;
    }
    fs::write(&path, bytes).unwrap();

    let error = bench.restore(&file, RestoreTo::Replace).unwrap_err();

    assert_eq!(error.code, ErrorCode::DamagedFile, "{error}");
    assert_eq!(bench.backups().len(), 1);
    assert!(bench.state("World").starts_with("a state"));
}

#[test]
fn a_file_that_is_larger_than_it_says_restores_nothing() {
    let bench = Bench::new();
    let path = bench.places.backups.join("theirs.zip");
    let content = "x".repeat(12_345);
    archive(&path, &comment("World"), &[("World/level.dat", &content)]);
    let mut bytes = fs::read(&path).unwrap();
    let says = 12_345_u32.to_le_bytes();
    let mut places = 0;
    for at in 0..bytes.len() - says.len() {
        if bytes[at..].starts_with(&says) {
            bytes[at..][..says.len()].copy_from_slice(&100_u32.to_le_bytes());
            places += 1;
        }
    }
    // One before the file, and one in the list at the end.
    assert_eq!(places, 2);
    fs::write(&path, bytes).unwrap();

    let error = bench.restore("theirs.zip", RestoreTo::New).unwrap_err();

    assert_eq!(error.code, ErrorCode::DamagedFile, "{error}");
    assert!(bench.worlds().is_empty() && bench.has_nothing_aside());
}

/// One that unpacks all the same has another checksum.
#[test]
fn a_backup_with_one_other_byte_restores_nothing() {
    let bench = Bench::new();
    let content = "World/level.dat";
    let path = bench.places.backups.join("theirs.zip");
    fs::create_dir_all(&bench.places.backups).unwrap();
    let mut stored = ZipWriter::new(File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    stored.start_file(content, options).unwrap();
    stored.write_all(b"as it was").unwrap();
    stored.set_comment(comment("World")).unwrap();
    stored.finish().unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let at = bytes
        .windows(9)
        .position(|part| part == b"as it was")
        .unwrap();
    bytes[at] = b'i';
    fs::write(&path, bytes).unwrap();

    let error = bench.restore("theirs.zip", RestoreTo::New).unwrap_err();

    assert_eq!(error.code, ErrorCode::DamagedFile, "{error}");
    assert!(bench.worlds().is_empty() && bench.has_nothing_aside());
}

#[test]
fn a_link_is_left_out_and_said() {
    let bench = Bench::new();
    let world = bench.world("World", "Oakridge", 7, "first");
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("mine.txt"), "").unwrap();
    crate::store::link_to(elsewhere.path(), &world.join("datapacks"));

    let said = bench.back_up("World").unwrap();

    assert!(said.contains("Shortcuts to other folders"));
    bench.delete("World").unwrap();
    // What is behind the link is not of the world.
    assert!(elsewhere.path().join("mine.txt").exists());
}

#[test]
fn the_seed_is_found_wherever_a_version_has_it() {
    let bench = Bench::new();
    let world = bench.world("World", "Oakridge", 7, "");
    assert_eq!(level::seed(&world), Some(7));

    let settings = compound(&[tag(LONG, "seed", &8_i64.to_be_bytes())]);
    let inside = tag(COMPOUND, "WorldGenSettings", &settings);
    fs::write(world.join("level.dat"), level_dat(&[inside])).unwrap();
    assert_eq!(level::seed(&world), Some(8));

    fs::write(world.join("level.dat"), level_dat(&[])).unwrap();
    assert_eq!(level::seed(&world), None);
    let data = compound(&[tag(LONG, "seed", &9_i64.to_be_bytes())]);
    let whole = tag(COMPOUND, "", &compound(&[tag(COMPOUND, "data", &data)]));
    fs::create_dir_all(world.join("data/minecraft")).unwrap();
    let file = world.join("data/minecraft/world_gen_settings.dat");
    fs::write(&file, packed(&whole)).unwrap();
    assert_eq!(level::seed(&world), Some(9));

    // A file that makes no sense says nothing.
    fs::write(&file, "damaged").unwrap();
    assert_eq!(level::seed(&world), None);
}
