use std::fs::{self, File};
use std::path::PathBuf;

use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::error::ErrorCode;
use crate::meta::versions::Releases;
use crate::store::link_to;
use crate::world::backup::RestoreTo;
use crate::world::level::tests::{int, level_dat, version};
use crate::world::tests::whole;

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

    fn world(&self, folder: &str, level: &[u8]) -> PathBuf {
        let world = self.places.saves.join(folder);
        fs::create_dir_all(world.join("region")).unwrap();
        fs::write(world.join("level.dat"), level).unwrap();
        fs::write(world.join("region/r.0.0.mca"), "the land").unwrap();
        world
    }

    /// The worlds at risk when 1.21.4 is started.
    fn at_risk(&self, are_mods_gone: bool) -> Vec<(String, BackupReason)> {
        let found = self.found(are_mods_gone).into_iter();
        found.map(|one| (one.folder, one.reason)).collect()
    }

    fn found(&self, are_mods_gone: bool) -> Vec<AtRisk> {
        let opener = Opener {
            game: "1.21.4",
            data_version: Some(4189),
            releases: &Releases::default(),
        };
        self.places.at_risk(&opener, are_mods_gone).unwrap()
    }

    fn back_up_all(&self, most: Option<u8>) -> Result<bool> {
        let stop = CancellationToken::new();
        let all = self.found(true);
        self.places.back_up_all(&all, most, &progress(&stop))
    }

    /// The name of the world and the reason of each backup, in the order of the names.
    fn backups(&self) -> Vec<(String, BackupReason)> {
        let all = self.places.backups().unwrap().into_iter();
        let mut all: Vec<_> = all.map(|one| (one.world.unwrap(), one.reason)).collect();
        all.sort_by(|one, other| one.0.cmp(&other.0));
        all
    }
}

fn progress(stop: &CancellationToken) -> Progress<'_> {
    Progress {
        percent: &|_| {},
        stop,
    }
}

/// The `level.dat` of a world that 1.21 has saved.
fn older() -> Vec<u8> {
    level_dat(&[int("DataVersion", 3953), version("1.21")])
}

fn of(folder: &str, reason: BackupReason) -> (String, BackupReason) {
    (folder.to_owned(), reason)
}

#[test]
fn a_world_of_another_version_is_at_risk_and_every_one_when_mods_are_gone() {
    let bench = Bench::new();
    assert_eq!(bench.at_risk(true), []);
    bench.world("Here", &whole("Here", 1000));
    bench.world("Older", &older());
    let newer = [int("DataVersion", 9999), version("26.4")];
    bench.world("Newer", &level_dat(&newer));
    // The game would offer the file from before.
    let damaged = bench.world("Half", b"");
    fs::write(damaged.join("level.dat_old"), older()).unwrap();
    // Nobody knows who saved it.
    bench.world("Damaged", b"no level");

    let other = BackupReason::BeforeOtherVersion;
    let versions = [of("Half", other), of("Newer", other), of("Older", other)];
    assert_eq!(bench.at_risk(false), versions);
    let gone = BackupReason::BeforeModsGone;
    let all = [
        of("Damaged", gone),
        of("Half", other),
        of("Here", gone),
        of("Newer", other),
        of("Older", other),
    ];
    assert_eq!(bench.at_risk(true), all);
}

#[test]
fn one_backup_of_a_state_is_enough_whoever_made_it() {
    let bench = Bench::new();
    let here = bench.world("Here", &whole("Here", 1000));
    let old = bench.world("Older", &older());
    // This one has only the file from before.
    fs::rename(old.join("level.dat"), old.join("level.dat_old")).unwrap();

    assert!(!bench.back_up_all(None).unwrap());

    let made = [
        of("Here", BackupReason::BeforeModsGone),
        of("Older", BackupReason::BeforeOtherVersion),
    ];
    assert_eq!(bench.backups(), made);
    assert_eq!(bench.at_risk(true), []);

    // The player has played in it since.
    fs::write(here.join("level.dat"), whole("Here", 2000)).unwrap();
    assert_eq!(bench.at_risk(true), made[..1]);
    let stop = CancellationToken::new();
    bench
        .places
        .back_up("Here", None, &progress(&stop))
        .unwrap();
    assert_eq!(bench.at_risk(true), []);

    // A world with the same state in another folder has none.
    bench.world("Twin", &older());
    assert_eq!(bench.at_risk(false).len(), 1);

    // What comes out of a backup has one.
    let all = bench.places.backups().unwrap();
    let of_here = all.iter().rfind(|one| one.world.as_deref() == Some("Here"));
    let file = &of_here.unwrap().file;
    let restored = bench
        .places
        .restore(file, RestoreTo::Replace, None, &progress(&stop));
    restored.unwrap();
    assert_eq!(
        fs::read(here.join("level.dat")).unwrap(),
        whole("Here", 1000)
    );
    assert!(
        !bench
            .at_risk(true)
            .iter()
            .any(|(folder, _)| folder == "Here")
    );
}

#[test]
fn the_backups_keep_to_the_limit_of_the_player() {
    let bench = Bench::new();
    for day in 1..=3 {
        bench.world("Here", &whole("Here", day * 1000));
        bench.back_up_all(Some(2)).unwrap();
    }

    assert_eq!(bench.backups().len(), 2);
    assert_eq!(bench.at_risk(true), []);
}

#[test]
fn a_world_that_gets_no_backup_is_named_and_the_others_keep_theirs() {
    let bench = Bench::new();
    bench.world("A", &older());
    let open = bench.world("B", &older());
    let lock = File::create(open.join("session.lock")).unwrap();
    lock.lock().unwrap();
    link_to(
        &bench.places.root,
        &bench.world("C", &older()).join("linked"),
    );

    let error = bench.back_up_all(None).unwrap_err();

    assert_eq!(error.code, ErrorCode::GameRunning);
    let why = "B: The game has this world open. Close the game first, then try again.";
    assert_eq!(error.message, why);
    let made = ["A", "C"].map(|name| of(name, BackupReason::BeforeOtherVersion));
    assert_eq!(bench.backups(), made);
    drop(lock);
    assert_eq!(bench.at_risk(false).len(), 1);

    // More than one is said, and so are links that no backup has.
    let of_d = whole("The castle", 1000);
    let of_others = older();
    let more = ["B", "E", "F", "G", "H"].map(|folder| (folder, &of_others));
    let locked = more.into_iter().chain([("D", &of_d)]);
    let lock = |(folder, level): (&str, &Vec<u8>)| {
        let lock = File::create(bench.world(folder, level).join("session.lock")).unwrap();
        lock.lock().unwrap();
        lock
    };
    let locks: Vec<File> = locked.map(lock).collect();
    let error = bench.back_up_all(None).unwrap_err();
    let several = format!("{why} Also without a backup: The castle, E, F and 2 more.");
    assert_eq!(error.message, several.as_str());
    // The log has the reason of each.
    assert!(error.detail.contains("; \"D\": ") && error.detail.contains("; \"H\": "));
    drop(locks);
    for folder in ["D", "E", "F", "G", "H"] {
        fs::remove_dir_all(bench.places.saves.join(folder)).unwrap();
    }
    bench.world("C", &whole("C", 2000));
    assert!(bench.back_up_all(None).unwrap());
    let made = bench.backups().len();
    fs::write(bench.places.saves.join("A/level.dat"), "a new day").unwrap();

    let stop = CancellationToken::new();
    stop.cancel();
    let all = bench.found(true);
    assert!(!all.is_empty());
    let stopped = bench.places.back_up_all(&all, None, &progress(&stop));
    assert_eq!(stopped.unwrap_err().code, ErrorCode::Cancelled);
    assert_eq!(bench.backups().len(), made);
}

#[test]
fn nobody_waits_for_a_file_that_no_game_writes() {
    let bench = Bench::new();
    let world = bench.world("Huge", &older());
    let level = File::options().write(true).open(world.join("level.dat"));
    level.unwrap().set_len(level::LARGEST + 1).unwrap();

    assert_eq!(state_of(&world), None);
    assert_eq!(bench.at_risk(true).len(), 1);
    // A backup that knows no state is not taken for one of this state.
    bench.back_up_all(None).unwrap();
    assert_eq!(bench.at_risk(true).len(), 1);
}
