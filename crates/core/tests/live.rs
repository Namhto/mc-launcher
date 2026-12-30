//! The live scenarios of the gold set that need no window (`docs/process/e2e-gold-set.md`). They ask
//! the real services, so they are ignored on an ordinary check; `bash tools/check.sh --live` runs them.
//!
//! A scenario that cannot reach its service prints a line with "NOT RUN" and ends: that is neither
//! passed nor failed, and the check says so.

mod common;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{Asked, Mojang, asked, computers};
use mc_launcher_core::Core;
use mc_launcher_core::content::{Fits, Kind as ContentKind, Order, Search, SourceId, Stage};
use mc_launcher_core::error::{Error, ErrorCode};
use mc_launcher_core::instance::{Game, NewInstance};
use mc_launcher_core::loader::LoaderKind;
use mc_launcher_core::loader::fabric::{FabricVersions, LoaderVersion, LoaderVersions, Support};
use mc_launcher_core::meta::{Computer, Kind, Remote, Resolved};
use mc_launcher_core::net::{Expected, Fetched};
use mc_launcher_core::preset::plan::Gives;
use mc_launcher_core::task::{Task, TaskState};
use serde_json::{Value, json};
use sha2::{Digest, Sha512};

/// G1-2: a new instance gets the game, its libraries, its assets and its Java.
#[test]
#[ignore = "asks Mojang: bash tools/check.sh --live"]
fn g1_2_any_release_installs() {
    let mojang = Mojang::new();
    if let Err(error) = stop_a_large_install(&mojang, "26.4.1") {
        return println!("NOT RUN: G1-2: {error}");
    }
    for (id, has_natives, java, assets) in [
        ("26.4.1", false, "25.", "shared/assets"),
        ("1.21.11", false, "21.", "shared/assets"),
        ("1.20.1", false, "17.", "shared/assets"),
        // One generation of Java for this version alone, and another name for that of 1.20.1.
        ("1.17.1", true, "16.", "shared/assets"),
        ("1.18.2", true, "17.", "shared/assets"),
        ("1.16.5", true, "1.8.", "shared/assets"),
        ("1.8.9", true, "1.8.", "shared/assets"),
        ("1.7.10", true, "1.8.", "shared/assets"),
        // The two old ways to find the assets.
        ("1.7.2", true, "1.8.", "shared/assets/virtual/legacy"),
        ("1.5.2", true, "1.8.", "game/resources"),
    ] {
        let began = Instant::now();
        let (instance, first) = install_for_an_instance(&mojang, id);
        if let Err(error) = went_well(&first) {
            return println!("NOT RUN: G1-2: {error}");
        }
        assert_eq!(first.state, TaskState::Finished, "{id}");
        assert_eq!(names_in(&instance), [".minecraft", "instance.json"], "{id}");
        assert!(names_in(&instance.join(".minecraft")).is_empty(), "{id}");
        let kept = fs::read(instance.join("instance.json")).expect("the file of the instance");
        let kept: Value = serde_json::from_slice(&kept).expect("it is JSON");
        assert_eq!(kept["game"]["version"], *id);

        let resolved = match mojang.describe(id) {
            Asked::Answered(described) => described.description.resolve(&Computer::this(), &[]),
            Asked::NotReached(error) => return println!("NOT RUN: G1-2: {error}"),
        };
        let resolved = resolved.unwrap_or_else(|error| panic!("{id}: {error}"));
        let data = mojang.core.data().root();
        let files = every_file_is_right(&resolved, data);
        let objects = every_asset_is_right(&resolved, data);

        let program = mojang.core.java_of(&resolved);
        let program = mojang.runtime.block_on(program);
        let program = program.unwrap_or_else(|error| panic!("{id}: {error}"));
        let version = version_of(&program);
        assert!(version.starts_with(java), "{id} runs on Java {version}");

        // Nothing is fetched the second time.
        let second = install(&mojang, id);
        assert_eq!(second.state, TaskState::Finished, "{id}");
        assert_eq!(second.total_bytes, None, "{id}");

        let game = data.join("game");
        let laid_out = mojang.core.lay_out_assets(&resolved, &game);
        let laid_out = mojang.runtime.block_on(laid_out);
        let laid_out = laid_out.unwrap_or_else(|error| panic!("{id}: {error}"));
        assert_eq!(laid_out, data.join(assets), "{id}");
        if assets != "shared/assets" {
            // As the index of each names it.
            assert!(laid_out.join("icons/icon_16x16.png").is_file(), "{id}");
        }

        let instance = instance.file_name().and_then(OsStr::to_str);
        let instance = instance.expect("the ID of the instance");
        let natives = mojang.core.unpack_natives(&resolved, instance);
        let natives = mojang.runtime.block_on(natives);
        let natives = natives.unwrap_or_else(|error| panic!("{id}: {error}"));
        let unpacked = names_in(&natives);
        assert_eq!(unpacked.is_empty(), !has_natives, "{id}: {unpacked:?}");
        assert!(!unpacked.contains(&"META-INF".to_owned()), "{id}");
        if cfg!(windows) && has_natives {
            for library in ["lwjgl.dll", "OpenAL32.dll"] {
                assert!(unpacked.contains(&library.to_owned()), "{id}: {unpacked:?}");
            }
        }
        println!(
            "G1-2: {id}: Java {version}, {files} files and {objects} assets, {} MB fetched, {} files of native code, {} s",
            first.total_bytes.unwrap_or(0) / 1_000_000,
            unpacked.len(),
            began.elapsed().as_secs()
        );
    }
}

/// G1-6 with Verify files in the place of Play. `e2e/live/g1-6-repair.test.ts` has the part with Play.
#[test]
#[ignore = "asks Mojang: bash tools/check.sh --live"]
fn g1_6_a_damaged_file_is_repaired() {
    let mojang = Mojang::new();
    // The smallest of those that have every kind of file.
    let id = "1.5.2";
    let first = install(&mojang, id);
    if let Err(error) = went_well(&first) {
        return println!("NOT RUN: G1-6: {error}");
    }
    let shared = mojang.core.data().root().join("shared");
    let description = shared.join(format!("versions/{id}/{id}.json"));
    let game = shared.join(format!("versions/{id}/{id}.jar"));
    let report = mojang.core.diagnostics();
    let java = report.lines().nth(2).expect("a line on Java");
    assert!(
        java.starts_with("Java: ") && !java.contains("none") && !java.contains(','),
        "{java}"
    );
    let index = shared.join("assets/indexes/pre-1.6.json");
    let was = [&description, &game, &index].map(|file| fs::read(file).expect("an installed file"));

    fs::remove_file(&game).expect("the game is removed");
    fs::write(&description, &was[0][..was[0].len() / 2]).expect("the description is cut");
    fs::remove_file(mojang.core.data().root().join("cache/versions.json")).expect("the list");
    fs::remove_file(&index).expect("the index is removed");
    let repaired = verify(&mojang, id);
    if let Err(error) = went_well(&repaired) {
        return println!("NOT RUN: G1-6: {error}");
    }

    assert_eq!(repaired.state, TaskState::Finished);
    assert_eq!(
        repaired.total_bytes,
        Some(was[1].len() as u64),
        "the game alone"
    );
    let is = [&description, &game, &index].map(|file| fs::read(file).expect("a repaired file"));
    assert!(is == was, "the files are as they were");
    println!("G1-6: {id}: {}", repaired.stage);

    let again = verify(&mojang, id);
    assert_eq!(again.state, TaskState::Finished);
    assert_eq!(again.total_bytes, None);
}

/// Starts a Java and reads what it says about itself: `openjdk version "25.0.5" 2026-10-20 LTS`.
fn version_of(java: &Path) -> String {
    let said = Command::new(java).arg("-version").output();
    let said = said.unwrap_or_else(|error| panic!("{}: {error}", java.display()));
    let said = String::from_utf8_lossy(&said.stderr).into_owned();
    let version = said.split('"').nth(1);
    version
        .unwrap_or_else(|| panic!("no version: {said}"))
        .to_owned()
}

/// Cancels an install of hundreds of megabytes when a part of it is there. The install after it goes on
/// from what arrived.
fn stop_a_large_install(mojang: &Mojang, id: &str) -> Result<(), String> {
    let number = begin(mojang, id);
    let mut percents = BTreeSet::new();
    let whole = loop {
        let task = task(mojang, number);
        went_well(&task)?;
        assert_eq!(
            task.state,
            TaskState::Running,
            "it is stopped long before its end"
        );
        percents.extend(task.percent);
        if task.done_bytes > Some(300_000_000) {
            break task.total_bytes.expect("the size of all files");
        }
        sleep(Duration::from_millis(50));
    };
    assert!(whole > 485_000_000, "{whole}");
    assert!(percents.len() > 5, "it shows how far it is: {percents:?}");

    mojang.core.tasks().cancel(number);
    let stopped = Instant::now();
    assert_eq!(ended(mojang, number).state, TaskState::Cancelled);
    assert!(stopped.elapsed() < Duration::from_secs(10));
    let unfinished = mojang.core.data().root().join("cache/downloads");
    let unfinished = fs::read_dir(unfinished).expect("the folder of the unfinished files");
    assert_eq!(unfinished.count(), 0);

    // What is left to fetch is known as soon as the files that are there were checked.
    let number = begin(mojang, id);
    let left = loop {
        let task = task(mojang, number);
        went_well(&task)?;
        if let Some(left) = task.total_bytes {
            break left;
        }
        sleep(Duration::from_millis(50));
    };
    // The files that were on their way are gone, eight at most, and the largest are of 40 and 80 MB.
    assert!(
        left + 100_000_000 < whole,
        "{left} of {whole} bytes are left"
    );
    went_well(&ended(mojang, number))?;
    println!(
        "G1-2: {id}: stopped at 300 MB, then {} of {} MB were left",
        left / 1_000_000,
        whole / 1_000_000
    );
    Ok(())
}

/// The error is that Mojang gave no answer, which says nothing about the launcher. Any other failure of a
/// task is a panic.
fn went_well(task: &Task) -> Result<(), String> {
    match &task.state {
        TaskState::Failed(error)
            if matches!(error.code, ErrorCode::Network | ErrorCode::Unavailable) =>
        {
            Err(error.to_string())
        }
        TaskState::Failed(error) => panic!("{}: {error}", task.title),
        _ => Ok(()),
    }
}

/// Creates a vanilla instance and waits until its game is there. Gives the folder of the instance too.
fn install_for_an_instance(mojang: &Mojang, id: &str) -> (PathBuf, Task) {
    let wanted = NewInstance {
        name: format!("Vanilla {id}"),
        game: Game {
            version: id.to_owned(),
            kind: Kind::Release,
        },
        loader: None,
        folder: None,
        memory_mb: None,
    };
    let made = mojang.core.create_instance(wanted);
    let made = made.expect("the instance is made");
    let tasks = mojang.core.tasks().list();
    let number = tasks.last().expect("its download has begun").id;
    let folder = mojang.core.data().root().join("instances").join(made.id);
    (folder, ended(mojang, number))
}

/// The names of what is in a folder, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("the folder is there")
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn install(mojang: &Mojang, id: &str) -> Task {
    ended(mojang, begin(mojang, id))
}

fn verify(mojang: &Mojang, id: &str) -> Task {
    let started = mojang.core.verify_files(id, id);
    ended(mojang, started.expect("the task starts"))
}

fn begin(mojang: &Mojang, id: &str) -> u32 {
    let started = mojang.core.install_version(id, id);
    started.expect("the task starts")
}

fn task(mojang: &Mojang, number: u32) -> Task {
    let mut tasks = mojang.core.tasks().list().into_iter();
    tasks.find(|task| task.id == number).expect("the task")
}

fn ended(mojang: &Mojang, number: u32) -> Task {
    loop {
        let task = task(mojang, number);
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
        is_right(
            &data.join(path),
            file.size.expect("Mojang gives a size"),
            sha1,
        );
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

fn is_right(file: &Path, size: u64, sha1: &str) {
    let expected = Expected::sha1(size, sha1).expect("a hash");
    let fits = expected.fits(file).expect("the file can be read");
    assert!(fits, "{}", file.display());
}

/// The same for the assets that the index names, and says how many names it has.
fn every_asset_is_right(resolved: &Resolved, data: &Path) -> usize {
    let index = &resolved.asset_index;
    let file = data.join(format!("shared/assets/indexes/{}.json", index.id));
    let index = fs::read(file).expect("the index");
    let index: Value = serde_json::from_slice(&index).expect("the index is JSON");
    let objects = index["objects"]
        .as_object()
        .expect("the list of the assets");
    for object in objects.values() {
        let hash = object["hash"].as_str().expect("a hash");
        let place = format!("shared/assets/objects/{}/{hash}", &hash[..2]);
        is_right(
            &data.join(place),
            object["size"].as_u64().expect("a size"),
            hash,
        );
    }
    objects.len()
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

/// G2-7. The launcher asks Fabric for two short lists in place of a long one for each version of the
/// game, so it matters that they say the same.
#[test]
#[ignore = "asks Fabric: bash tools/check.sh --live"]
fn g2_7_fabric_says_what_it_supports() {
    const GAME: &str = "1.21.11";
    let mojang = Mojang::new();
    let (core, runtime) = (&mojang.core, &mojang.runtime);
    macro_rules! answer {
        ($asked:expr) => {
            match asked(runtime.block_on($asked)) {
                Asked::Answered(answer) => answer,
                Asked::NotReached(error) => return println!("NOT RUN: G2-7: {error}"),
            }
        };
    }
    let loaders_of = |found: FabricVersions| match (found.support, found.problem) {
        (Support::Supported(loaders), None) => loaders,
        other => panic!("{other:?}"),
    };

    let LoaderVersions {
        usual: stable,
        all: loaders,
    } = &loaders_of(answer!(core.fabric_versions(GAME)));
    let is_stable = |loader: &LoaderVersion| loader.stable && loader.version == *stable;
    assert!(loaders.iter().any(is_stable), "Fabric recommends a loader");

    let address = format!("https://meta.fabricmc.net/v2/versions/loader/{GAME}");
    let net = core.net().expect("the network");
    let of_the_game = answer!(net.get_list(&address, None, Duration::from_secs(30)));
    let Fetched::New { body, .. } = of_the_game else {
        panic!("nothing was sent that it could be the same as");
    };
    let of_the_game: Value = serde_json::from_slice(&body).expect("it is JSON");
    let of_the_game = of_the_game.as_array().expect("it is a list").iter();
    let mut of_the_game: Vec<_> = of_the_game
        .map(|one| {
            (
                one["loader"]["version"].as_str(),
                one["loader"]["stable"].as_bool(),
            )
        })
        .collect();
    let listed = loaders.iter();
    let listed: Vec<_> = listed
        .map(|one| (Some(&*one.version), Some(one.stable)))
        .collect();
    // The first loaders of all come last and are left out.
    let left_out = of_the_game.split_off(listed.len());
    assert_eq!(listed, of_the_game);
    let of_0_3_or_before =
        |version: &str| (0..4).any(|minor| version.starts_with(&format!("0.{minor}.")));
    assert!(
        left_out
            .iter()
            .all(|(version, _)| version.is_some_and(of_0_3_or_before)),
        "{left_out:?}"
    );

    // Fabric begins with 1.14.
    let old = answer!(core.fabric_versions("1.8.9"));
    assert_eq!((old.support, old.problem), (Support::NotSupported, None));

    let profile = answer!(core.fabric_profile(GAME, stable));
    assert_eq!(profile.inherits_from(), Some(GAME));
    let kept = format!("cache/fabric/{}.json", profile.id());
    assert!(core.data().root().join(kept).is_file());
    // A name with spaces, which is in the name of a library as well.
    let spaces = "1.14 Pre-Release 5";
    let profile = answer!(core.fabric_profile(spaces, stable));
    assert_eq!(profile.inherits_from(), Some(spaces));
    println!(
        "G2-7: Fabric Loader {stable} is the stable one of {}",
        loaders.len()
    );
}

/// G2-12. Modrinth still answers in the form that the launcher reads, for every kind of project.
#[test]
#[ignore = "asks Modrinth: bash tools/check.sh --live"]
fn g2_12_modrinth_says_what_it_has() {
    const GAME: &str = "1.21.11";
    let mojang = Mojang::new();
    let modrinth = mojang.core.content(SourceId::Modrinth);
    let modrinth = modrinth.expect("the network");
    macro_rules! answer {
        ($asked:expr) => {
            match asked(mojang.runtime.block_on($asked)) {
                Asked::Answered(answer) => answer,
                Asked::NotReached(error) => return println!("NOT RUN: G2-12: {error}"),
            }
        };
    }
    let fits = |kind| Fits {
        kind,
        game: Some(GAME.to_owned()),
        loader: Some(LoaderKind::Fabric),
    };
    let search = |kind, words: &str| Search {
        words: words.to_owned(),
        fits: fits(kind),
        categories: Vec::new(),
        without: Vec::new(),
        among: Vec::new(),
        order: Order::Downloads,
        skip: 0,
        take: 10,
    };

    for kind in [
        ContentKind::Mod,
        ContentKind::Modpack,
        ContentKind::ResourcePack,
        ContentKind::ShaderPack,
        ContentKind::DataPack,
    ] {
        let found = answer!(modrinth.search(&search(kind, "")));
        assert_eq!(found.projects.len(), 10, "a full page of {kind:?}");
        assert!(found.total > 10, "{kind:?}: {}", found.total);
        // The icons of the most used ones are such that the launcher draws them.
        let ids = found.projects.iter().map(|one| one.id.clone()).collect();
        let icons = answer!(mojang.core.fetch_icons(ids));
        for (project, icon) in found.projects.iter().zip(icons) {
            assert_eq!(icon.is_some(), project.icon.is_some(), "{}", project.name);
        }
        let first = &found.projects[0];
        let builds = answer!(modrinth.builds(&first.id, &fits(kind))).expect("it is there");
        assert!(!builds.is_empty(), "{kind:?}: {} has a build", first.name);
        assert!(builds.iter().all(|build| build.project == first.id));
    }

    let found = answer!(modrinth.search(&search(ContentKind::Mod, "sodium")));
    let sodium = found.projects.iter().find(|one| one.slug == "sodium");
    let sodium = sodium.expect("Sodium is found");
    let details = answer!(modrinth.project(&sodium.id)).expect("it is there");
    assert_eq!(details.project.name, sodium.name);
    assert!(details.games.iter().any(|game| game == GAME));

    // What the player has stays out, also when that is a lot, and it can be counted.
    let all = search(ContentKind::Mod, "sodium");
    let mut others = all.clone();
    others.without = vec![sodium.id.clone()];
    others
        .without
        .extend((0..999).map(|at| format!("none{at:04}")));
    let left = answer!(modrinth.search(&others));
    assert!(left.projects.iter().all(|one| one.id != sodium.id));
    assert_eq!(left.total, found.total - 1);
    let mut them = all;
    them.among = others.without;
    let them = answer!(modrinth.search(&them));
    assert_eq!((them.total, &them.projects[0].id), (1, &sodium.id));

    // A mod has to be in one of the categories, and not in all of them.
    let mut some = search(ContentKind::Mod, "");
    some.categories = vec![vec!["optimization".into()]];
    let of_one = answer!(modrinth.search(&some)).total;
    some.categories[0].push("library".into());
    assert!(answer!(modrinth.search(&some)).total > of_one);
    // And in one of each group.
    some.categories.push(vec!["fabric".into()]);
    some.categories.push(vec!["technology".into()]);
    assert!(answer!(modrinth.search(&some)).total < of_one);

    // The names that the filters of Browse packs go by.
    let mut packs = search(ContentKind::ResourcePack, "");
    for name in [
        "vanilla-like",
        "realistic",
        "simplistic",
        "themed",
        "8x-",
        "16x",
        "32x",
        "48x",
        "64x",
        "128x",
        "256x",
        "512x+",
    ] {
        packs.categories = vec![vec![name.into()]];
        assert!(answer!(modrinth.search(&packs)).total > 0, "{name}");
    }

    let mods = fits(ContentKind::Mod);
    let builds = answer!(modrinth.builds(&sodium.id, &mods)).expect("it is there");
    let oldest = builds.last().expect("it has a build");
    let hashes = [oldest.file.sha512.clone(), "0".repeat(128)];
    let known = answer!(modrinth.builds_of(&hashes));
    assert_eq!(known.len(), 1);
    assert_eq!(&known[&hashes[0]], oldest);
    let projects = [sodium.id.clone(), "gone0000".to_owned()];
    // Else it would be the answer to the search above.
    modrinth.forget();
    let known = answer!(modrinth.projects_of(&projects));
    assert_eq!(known.len(), 1);
    assert_eq!(known[&sodium.id].name, sodium.name);
    assert_eq!(known[&sodium.id].icon, sodium.icon);
    let newest = answer!(modrinth.newest_of(&hashes, &mods, Stage::Release));
    let release = builds.iter().find(|build| build.stage == Stage::Release);
    assert_eq!(newest.get(&hashes[0]), release);
}

/// G2-15 and G2-3. A mod that needs another comes from the real Modrinth with it, and both are what it says they
/// are. The lockfile brings them back.
#[test]
#[ignore = "asks Modrinth: bash tools/check.sh --live"]
fn g2_15_and_g2_3_iris_brings_sodium_and_the_lockfile_brings_both_back() {
    let mojang = Mojang::new();
    let core = &mojang.core;
    let instance = core.data().root().join("instances/modded");
    fs::create_dir_all(&instance).expect("the folder of an instance");
    let kept = r#"{ "schema": 1, "name": "Modded", "game": { "version": "1.21.11", "type": "release" },
        "loader": { "kind": "fabric", "version": "0.18.4" } }"#;
    fs::write(instance.join("instance.json"), kept).expect("its file");
    macro_rules! answer {
        ($asked:expr) => {
            match asked(mojang.runtime.block_on($asked)) {
                Asked::Answered(answer) => answer,
                Asked::NotReached(error) => return println!("NOT RUN: G2-15: {error}"),
            }
        };
    }

    let plan = answer!(core.plan_mod("modded", IRIS));
    assert_eq!(plan.name, "Iris Shaders");
    assert_eq!(
        (plan.brings, plan.problems),
        (vec!["Sodium".into()], vec![])
    );

    let begun = answer!(core.add_mod("modded", IRIS, false));
    if let Some(error) = not_reached(core, begun.task()) {
        return println!("NOT RUN: G2-15: {error}");
    }

    let there = mods_of(&instance);
    let hashes: Vec<String> = there.iter().map(|(_, hash)| hash.clone()).collect();
    let modrinth = core.content(SourceId::Modrinth).expect("the network");
    let known = answer!(modrinth.builds_of(&hashes));
    let releases = known.values().all(|build| build.stage == Stage::Release);
    assert_eq!((hashes.len(), known.len(), releases), (2, 2, true));
    // Now everything is there.
    assert!(answer!(core.plan_mod("modded", IRIS)).is_there);

    // G2-3. The lockfile alone brings the same files back.
    fs::remove_dir_all(instance.join(".minecraft")).expect("the game folder goes");
    let begun = core.restore_mods("modded").expect("it can begin");
    if let Some(error) = not_reached(core, begun.task()) {
        return println!("NOT RUN: G2-3: {error}");
    }
    assert_eq!(mods_of(&instance), there);
}

/// Waits for the end of a task. The error, when it did not get to the network.
fn not_reached(core: &Core, task: Option<u32>) -> Option<Error> {
    let id = task.expect("nothing is in the way");
    loop {
        let tasks = core.tasks().list();
        let task = tasks.into_iter().find(|one| one.id == id);
        match task.expect("it is in the list").state {
            state if state.is_going() => sleep(Duration::from_millis(50)),
            TaskState::Finished => return None,
            TaskState::Failed(error) if error.code == ErrorCode::Network => return Some(error),
            other => panic!("{other:?}"),
        }
    }
}

/// The mods of an instance: the name of each file and its SHA-512, sorted.
fn mods_of(instance: &Path) -> Vec<(String, String)> {
    let mods = fs::read_dir(instance.join(".minecraft/mods")).expect("the mods");
    let mods = mods.map(|entry| {
        let path = entry.expect("an entry").path();
        let hash = Sha512::digest(fs::read(&path).expect("a mod"));
        let hash = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        (path.file_name().unwrap().to_string_lossy().into(), hash)
    });
    let mut mods: Vec<(String, String)> = mods.collect();
    mods.sort();
    mods
}

/// The ID of Iris Shaders.
const IRIS: &str = "YL57xq9U";

/// G2-26: a preset says what it gives before anything is downloaded.
#[test]
#[ignore = "asks Modrinth: bash tools/check.sh --live"]
fn g2_26_a_preset_says_what_it_gives() {
    let mojang = Mojang::new();
    let latest = match mojang.versions() {
        Asked::Answered(versions) => versions.latest,
        Asked::NotReached(error) => return println!("NOT RUN: G2-26: {error}"),
    };
    // Fabric API, Sodium, Lithium, FerriteCore, Entity Culling, ImmediatelyFast, Iris, AppleSkin, Xaero's
    // Minimap, Mod Menu, Zoomify and BetterF3.
    let projects = [
        "P7dR8mSH", "AANobbMI", "gvQqBUqZ", "uXXizFIs", "NNAgCjsB", "5ZwdcRci", "YL57xq9U",
        "EsAfCjCV", "1bokaNcj", "mOgUt4GM", "w7ThoJFB", "8shC1gFX",
    ];
    let entries = projects.map(|project| json!({ "source": "modrinth", "project": project }));
    let preset = json!({ "schema": 1, "name": "Example", "loader": "fabric", "entries": entries });
    let folder = mojang.core.data().root().join("presets");
    fs::write(folder.join("example.json"), preset.to_string()).expect("the preset is written");
    for game in ["1.20.1", latest.as_str()] {
        let plan = mojang.core.plan_preset_on("example", game);
        let plan = match asked(mojang.runtime.block_on(plan)) {
            Asked::Answered(plan) => plan,
            Asked::NotReached(error) => return println!("NOT RUN: G2-26: {error}"),
        };
        assert_eq!(plan.entries.len(), projects.len());
        for one in &plan.entries {
            assert_ne!(one.name, one.project, "{game}: it has a name");
            let is_ready = matches!(one.gives, Gives::Ready { .. });
            let is_said = matches!(
                one.gives,
                Gives::Unfinished(_)
                    | Gives::Missing {
                        newest_game: Some(_)
                    }
            );
            // An old version has all of them, and a new one may have to wait for some.
            assert!(is_ready || is_said && game != "1.20.1", "{game}: {one:?}");
        }
        assert!(
            !plan.added.is_empty(),
            "{game}: some of them need a library"
        );
        if game == "1.20.1" {
            assert_eq!(plan.problems, []);
        }
    }
}
