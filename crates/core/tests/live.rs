//! The live scenarios of the gold set that need no window (`docs/process/e2e-gold-set.md`). They ask
//! the real services, so they are ignored on an ordinary check; `bash tools/check.sh --live` runs them.
//!
//! A scenario that cannot reach its service prints a line with "NOT RUN" and ends: that is neither
//! passed nor failed, and the check says so.

mod common;

use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use common::{Asked, Mojang, computers};
use mc_launcher_core::error::ErrorCode;
use mc_launcher_core::meta::{Computer, Kind, Remote, Resolved};
use mc_launcher_core::net::Expected;
use mc_launcher_core::task::{Task, TaskState};

/// G1-2, as far as it goes: the game and its libraries. The assets come with E4-4, the Java with E4-5 and
/// the instance with E5-2.
#[test]
#[ignore = "asks Mojang: bash tools/check.sh --live"]
fn g1_2_any_release_installs() {
    let mojang = Mojang::new();
    for (id, has_natives) in [
        ("26.4.1", false),
        ("1.21.11", false),
        ("1.20.1", false),
        ("1.16.5", true),
        ("1.8.9", true),
        // The one with the largest native code.
        ("1.7.10", true),
    ] {
        let first = install(&mojang, id);
        if let TaskState::Failed(error) = &first.state
            && matches!(error.code, ErrorCode::Network | ErrorCode::Unavailable)
        {
            return println!("NOT RUN: G1-2: {error}");
        }
        assert_eq!(first.state, TaskState::Finished, "{id}");
        assert_ne!(first.total_bytes, None, "{id}");

        let resolved = match mojang.describe(id) {
            Asked::Answered(described) => described.description.resolve(&Computer::this(), &[]),
            Asked::NotReached(error) => return println!("NOT RUN: G1-2: {error}"),
        };
        let resolved = resolved.unwrap_or_else(|error| panic!("{id}: {error}"));
        let files = every_file_is_right(&resolved, mojang.core.data().root());

        // Nothing is fetched the second time.
        let second = install(&mojang, id);
        assert_eq!(second.state, TaskState::Finished, "{id}");
        assert_eq!(second.total_bytes, None, "{id}");

        let natives = mojang.core.unpack_natives(&resolved);
        let natives = mojang.runtime.block_on(natives);
        let natives = natives.unwrap_or_else(|error| panic!("{id}: {error}"));
        let mut unpacked: Vec<String> = fs::read_dir(natives)
            .expect("the folder of the launch")
            .map(|entry| entry.expect("an entry").file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        unpacked.sort();
        assert_eq!(unpacked.is_empty(), !has_natives, "{id}: {unpacked:?}");
        assert!(!unpacked.contains(&"META-INF".to_owned()), "{id}");
        if cfg!(windows) && has_natives {
            for library in ["lwjgl.dll", "OpenAL32.dll"] {
                assert!(unpacked.contains(&library.to_owned()), "{id}: {unpacked:?}");
            }
        }
        println!(
            "G1-2: {id}: {files} files of {} MB, {} files of native code",
            first.total_bytes.unwrap_or(0) / 1_000_000,
            unpacked.len()
        );
    }
}

fn install(mojang: &Mojang, id: &str) -> Task {
    let number = mojang
        .core
        .install_version(id, id)
        .expect("the task starts");
    loop {
        let mut tasks = mojang.core.tasks().list().into_iter();
        let task = tasks.find(|task| task.id == number).expect("the task");
        if task.ended.is_some() {
            return task;
        }
        sleep(Duration::from_millis(50));
    }
}

/// Reads the game and its libraries in the places that `data-model.md` gives them, and says how many
/// files they are.
fn every_file_is_right(resolved: &Resolved, data: &Path) -> usize {
    let is_right = |path: String, file: &Remote| {
        let sha1 = file.sha1.as_deref().expect("Mojang gives a hash");
        let expected = Expected::sha1(file.size.expect("Mojang gives a size"), sha1);
        let fits = expected.expect("a hash").fits(&data.join(&path));
        assert!(fits.expect("the file can be read"), "{path}");
    };
    let id = &resolved.id;
    is_right(
        format!("shared/versions/{id}/{id}.jar"),
        &resolved.client.file,
    );
    let libraries = resolved.libraries.iter();
    let libraries = libraries.map(|library| (&library.path, &library.file));
    let natives = resolved.natives.iter();
    let natives = natives.map(|native| (&native.path, &native.file));
    let mut files = 1;
    for (path, file) in libraries.chain(natives) {
        is_right(format!("shared/libraries/{path}"), file);
        files += 1;
    }
    files
}

/// G1-8. Mojang changed the format of the descriptions in 26.1 and may do so again. A snapshot shows
/// it weeks before the release does.
#[test]
#[ignore = "asks Mojang: bash tools/check.sh --live"]
fn g1_8_the_newest_snapshot_still_parses() {
    let mojang = Mojang::new();
    let versions = match mojang.versions() {
        Asked::Answered(versions) => versions,
        Asked::NotReached(error) => return println!("NOT RUN: G1-8: {error}"),
    };
    // The newest first.
    let snapshots = versions.versions.iter();
    let snapshot = snapshots
        .filter(|version| version.kind == Kind::Snapshot)
        .map(|version| &version.id)
        .next();
    let snapshot = snapshot.expect("Mojang lists snapshots");
    // The release as well: on the day it comes out it is newer than any snapshot.
    let mut newest = vec![snapshot];
    if *snapshot != versions.latest {
        newest.push(&versions.latest);
    }

    for id in newest {
        let described = match mojang.describe(id) {
            Asked::Answered(described) => described,
            Asked::NotReached(error) => return println!("NOT RUN: G1-8: {error}"),
        };

        assert!(
            described.not_understood.is_empty(),
            "the description of {id} has places that the launcher does not understand: {:#?}",
            described.not_understood
        );
        for computer in computers() {
            let resolved = described.description.resolve(&computer, &[]);
            let resolved = resolved.unwrap_or_else(|error| panic!("{id} on {computer:?}: {error}"));
            assert_eq!(resolved.id, *id);
            assert!(!resolved.main_class.is_empty(), "{id}");
            assert!(resolved.libraries.len() > 10, "{id} on {computer:?}");
            assert!(resolved.jvm.contains(&"${classpath}".to_owned()), "{id}");
            assert!(resolved.game.contains(&"--version".to_owned()), "{id}");
        }
        println!("G1-8: everything in the description of {id} is understood");
    }
}
