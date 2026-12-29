use std::fs;
use std::time::Duration;

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha2::Sha512;

use super::super::add::tests::{
    Mod, Trial, build, hash, iris, needs, renamed, root_of, says, sodium,
};
use super::super::update::InstanceMod;
use super::ModChange::*;
use super::*;
use crate::busy::Held;
use crate::content::about::tests::a_mod;
use crate::content::faults::tests::packed;
use crate::instance::InstanceCopy;

async fn change(trial: &Trial, files: &[&str], change: ModChange) -> Result<()> {
    let files = files.iter().map(|file| (*file).to_owned()).collect();
    trial.core.change_mods("modded", files, change).await
}

async fn removal(trial: &Trial, file: &str) -> ModRemoval {
    trial.core.mod_removal("modded", file).await.unwrap()
}

fn library(name: &str) -> Library {
    Library {
        file: format!("{}.jar", name.to_lowercase()),
        name: name.to_owned(),
    }
}

/// The game of the instance runs as long as somebody has this.
fn game(trial: &Trial) -> Held {
    let held = trial.core.busy.begin("modded", InstanceWork::Game);
    held.ok().unwrap()
}

/// What the core does as the game ends.
fn ends(trial: &Trial, game: Held) {
    let _turn = trial.core.changer.settle_after_the_game("modded");
    drop(game);
}

fn lock_of(trial: &Trial) -> Value {
    let file = fs::read(root_of(trial).join("content.lock.json")).unwrap();
    serde_json::from_slice(&file).unwrap()
}

fn entry(trial: &Trial, project: &str) -> Value {
    let content = lock_of(trial)["content"].clone();
    let mut content = content.as_array().unwrap().iter();
    content
        .find(|one| one["project"] == project)
        .unwrap()
        .clone()
}

async fn seen(trial: &Trial) -> Vec<InstanceMod> {
    trial.core.instance_mods("modded").await.unwrap().mods
}

/// Shaders with the library that came along.
async fn both() -> Trial {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    trial.knows(&[iris(), sodium()]);
    trial
}

/// The look takes turns with whoever changes mods. One that had the turn and waited for the look would hold it up for
/// ever, and with it all that a player begins.
#[test]
fn whoever_changes_mods_while_the_launcher_looks_for_games_leaves_the_turn_to_the_look() {
    let changes: [fn(&Changer); 4] = [
        |changer| drop(changer.change("modded", &["iris.jar".to_owned()], TurnOff)),
        |changer| drop(changer.join("modded", &[], &HashMap::new())),
        |changer| drop(changer.let_update("modded", "iris")),
        |changer| changer.settle_after_a_copy("modded"),
    ];
    for (number, change) in changes.into_iter().enumerate() {
        let trial = Trial::new(&[], &[]);
        let look = trial.core.busy.look_for_games();
        let changer = &trial.core.changer;
        std::thread::scope(|threads| {
            let player = threads.spawn(|| change(changer));
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(5));
                let is_free = changer.turn.try_lock().is_ok();
                if !is_free {
                    // Otherwise the thread would never end, and the test neither.
                    drop(trial.core.busy.look_for_games());
                    panic!("change {number} has the turn");
                }
            }
            assert!(!player.is_finished(), "change {number} did not wait");
            drop(look);
        });
    }
}

#[tokio::test]
async fn a_mod_is_turned_off_and_on_by_its_name() {
    let trial = both().await;
    change(&trial, &["iris.jar"], TurnOff).await.unwrap();
    assert_eq!(trial.names(), ["iris.jar.disabled", "sodium.jar"]);
    assert_eq!(entry(&trial, "iris")["enabled"], false);
    let one = seen(&trial).await.remove(0);
    let expected = (false, "iris.jar.disabled", "iris.jar", None);
    let found = (one.is_on, &*one.file, &*one.base, one.waiting);
    assert_eq!(found, expected);
    // It is off already.
    change(&trial, &["iris.jar.disabled"], TurnOff)
        .await
        .unwrap();

    change(&trial, &["iris.jar.disabled"], TurnOn)
        .await
        .unwrap();
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    assert_eq!(entry(&trial, "iris")["enabled"], true);
}

#[tokio::test]
async fn a_file_of_the_player_needs_no_lockfile() {
    let trial = Trial::new(&[], &[]);
    fs::write(trial.mods().join("Mine.JAR"), "my own").unwrap();
    change(&trial, &["Mine.JAR"], TurnOff).await.unwrap();
    assert_eq!(trial.names(), ["Mine.JAR.disabled"]);
    change(&trial, &["Mine.JAR.disabled"], Remove)
        .await
        .unwrap();
    assert_eq!(trial.names(), Vec::<String>::new());
    assert_eq!(trial.recycled(), ["Mine.JAR.disabled"]);
    assert!(!root_of(&trial).join("content.lock.json").exists());
}

#[tokio::test]
async fn a_name_that_another_file_has_is_not_taken() {
    let trial = both().await;
    fs::write(trial.mods().join("iris.jar.disabled"), "another").unwrap();
    let before = lock_of(&trial);
    let error = change(&trial, &["iris.jar"], TurnOff).await.unwrap_err();
    assert!(error.message.contains("iris.jar.disabled"), "{error}");
    assert_eq!(
        trial.names(),
        ["iris.jar", "iris.jar.disabled", "sodium.jar"]
    );
    assert_eq!(lock_of(&trial), before);
}

#[tokio::test]
async fn only_a_mod_in_the_folder_can_be_changed() {
    let trial = both().await;
    fs::write(trial.mods().join("notes.txt"), "mine").unwrap();
    fs::write(root_of(&trial).join("out.jar"), "elsewhere").unwrap();
    fs::create_dir(trial.mods().join("folder.jar")).unwrap();
    let outside = root_of(&trial).join("out.jar").display().to_string();
    for name in [
        "",
        ".",
        "..",
        "gone.jar",
        "notes.txt",
        "folder.jar",
        "../../out.jar",
        &outside,
        "./iris.jar",
    ] {
        let error = change(&trial, &[name], Remove).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{name}");
    }
    assert_eq!(trial.recycled(), Vec::<String>::new());
    let nobody = trial
        .core
        .change_mods("nobody", vec!["iris.jar".into()], Remove);
    assert!(nobody.await.is_err());
}

#[tokio::test]
async fn a_removed_mod_does_not_come_back_with_the_missing_ones() {
    let trial = both().await;
    change(&trial, &["iris.jar", "sodium.jar"], Remove)
        .await
        .unwrap();
    assert_eq!(trial.names(), Vec::<String>::new());
    assert_eq!(trial.recycled(), ["iris.jar", "sodium.jar"]);
    assert_eq!(lock_of(&trial)["content"], json!([]));
    let task = trial.core.restore_mods("modded").unwrap().task().unwrap();
    assert_eq!(trial.end_of(task).await.stage, say("mods.all-there"));
}

#[tokio::test]
async fn an_entry_goes_with_the_file_that_took_the_place_of_its_own() {
    let trial = both().await;
    fs::write(trial.mods().join("iris.jar"), "another build").unwrap();
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    let content = lock_of(&trial)["content"].clone();
    assert_eq!(content.as_array().unwrap().len(), 1);
    assert_eq!(content[0]["project"], "sodium");
}

#[tokio::test]
async fn an_entry_stays_as_long_as_there_is_a_copy_of_its_file() {
    let trial = both().await;
    fs::write(trial.mods().join("copy.jar"), "shaders").unwrap();
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    assert_eq!(entry(&trial, "iris")["project"], "iris");
    change(&trial, &["copy.jar"], Remove).await.unwrap();
    assert_eq!(lock_of(&trial)["content"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn what_the_recycle_bin_does_not_take_stays() {
    let trial = both().await;
    // The bin has something with this name.
    fs::create_dir_all(trial.root.path().join("bin/sodium.jar/full")).unwrap();
    let error = change(&trial, &["iris.jar", "sodium.jar"], Remove)
        .await
        .unwrap_err();
    assert_eq!(
        error.message,
        fill("mods.not-removed", &[("file", "sodium.jar")])
    );
    // The first one has gone, and the lockfile knows.
    assert_eq!(trial.names(), ["sodium.jar"]);
    assert_eq!(lock_of(&trial)["content"].as_array().unwrap().len(), 1);

    // The same question can be answered again.
    fs::remove_dir_all(trial.root.path().join("bin/sodium.jar")).unwrap();
    change(&trial, &["iris.jar", "sodium.jar"], Remove)
        .await
        .unwrap();
    assert_eq!(trial.names(), Vec::<String>::new());
    assert_eq!(lock_of(&trial)["content"], json!([]));
}

#[tokio::test]
async fn the_libraries_that_nothing_else_needs_are_offered() {
    let low: Mod = ("low", "a low one", json!([]));
    let mid: Mod = ("mid", "a mid one", needs("low"));
    let top: Mod = ("top", "a top", needs("mid"));
    let other: Mod = ("other", "another", needs("low"));
    let all = [low, mid, top, other];
    let trial = Trial::new(&all, &[]);
    trial.add("top").await;
    trial.knows(&all);
    let expected = [library("LOW"), library("MID")];
    assert_eq!(removal(&trial, "top.jar").await.libraries, expected);
    // Something else needs this one.
    assert_eq!(removal(&trial, "low.jar").await.libraries, []);
    assert_eq!(removal(&trial, "gone.jar").await, ModRemoval::default());

    trial.add("other").await;
    let only_mid = [library("MID")];
    assert_eq!(removal(&trial, "top.jar").await.libraries, only_mid);
    // One that is off can be turned on again.
    change(&trial, &["other.jar"], TurnOff).await.unwrap();
    assert_eq!(removal(&trial, "top.jar").await.libraries, only_mid);
    // One that leaves needs nothing any more.
    let game = game(&trial);
    change(&trial, &["other.jar.disabled"], Remove)
        .await
        .unwrap();
    assert_eq!(removal(&trial, "top.jar").await.libraries, expected);
    ends(&trial, game);

    // The player wants it for itself.
    trial.add("mid").await;
    assert_eq!(removal(&trial, "top.jar").await.libraries, []);
}

/// Writes a mod that says this about itself.
fn write(trial: &Trial, file: &str, about: &Value) {
    fs::write(trial.mods().join(file), a_mod(&about.to_string())).unwrap();
}

#[tokio::test]
async fn the_mods_that_need_it_are_named() {
    // Only Modrinth says it of these.
    let trial = both().await;
    assert_eq!(removal(&trial, "sodium.jar").await.needed_by, ["IRIS"]);
    assert!(removal(&trial, "iris.jar").await.needed_by.is_empty());

    // And only their files say it of these.
    write(
        &trial,
        "api.jar",
        &json!({ "id": "fabric-api", "name": "Fabric API" }),
    );
    write(
        &trial,
        "light.jar",
        &json!({ "id": "light", "name": "Light", "provides": ["lamps"] }),
    );
    let needs = json!({ "fabric-rendering-v1": "*", "lamps": "*", "minecraft": "*" });
    write(
        &trial,
        "moss.jar",
        &json!({ "id": "moss", "name": "moss", "depends": needs }),
    );
    write(
        &trial,
        "Shades.jar",
        &json!({ "id": "shades", "name": "Shades", "depends": { "light": "*" } }),
    );
    let needed_by = async |file: &str| removal(&trial, file).await.needed_by;
    assert_eq!(needed_by("api.jar").await, ["moss"]);
    assert_eq!(needed_by("light.jar").await, ["moss", "Shades"]);
    assert!(needed_by("moss.jar").await.is_empty());

    // One that is off, or will be, misses nothing. One that is off itself is missed already.
    change(&trial, &["Shades.jar"], TurnOff).await.unwrap();
    assert_eq!(needed_by("light.jar").await, ["moss"]);
    let game = game(&trial);
    change(&trial, &["moss.jar"], TurnOff).await.unwrap();
    assert!(needed_by("light.jar").await.is_empty());
    change(&trial, &["moss.jar"], Keep).await.unwrap();
    ends(&trial, game);
    // Another file of the same mod stays, first one that does not stand for as much.
    let mut light = json!({ "id": "light", "name": "Light" });
    write(&trial, "light-2.jar", &light);
    assert_eq!(needed_by("light.jar").await, ["moss"]);
    light["provides"] = json!(["lamps"]);
    write(&trial, "light-2.jar", &light);
    assert!(needed_by("light.jar").await.is_empty());
    fs::remove_file(trial.mods().join("light-2.jar")).unwrap();
    change(&trial, &["light.jar"], TurnOff).await.unwrap();
    assert!(needed_by("light.jar.disabled").await.is_empty());
}

#[tokio::test]
async fn a_file_that_nobody_knows_may_need_a_library() {
    let trial = both().await;
    fs::write(trial.mods().join("Mine.jar"), "my own").unwrap();
    fs::write(trial.mods().join("also.jar.disabled"), "one more").unwrap();
    let found = removal(&trial, "iris.jar").await;
    assert_eq!(found.libraries, [library("SODIUM")]);
    assert_eq!(found.unknown, ["also.jar", "Mine.jar"]);
}

#[tokio::test]
async fn without_an_answer_no_library_is_offered() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    trial
        .server
        .serve("/v2/version_files", [Answer::status(500)]);
    assert!(trial.core.mod_removal("modded", "iris.jar").await.is_err());
}

#[tokio::test]
async fn a_mod_that_finds_it_elsewhere_too_does_not_need_it() {
    let trial = both().await;
    let on = |id: &str| json!({ "id": id, "name": id, "depends": { "fabric-rendering-v1": "*", "lamps": "*" } });
    let part = |id: &str| a_mod(&json!({ "id": id }).to_string());
    let mut api = json!({ "id": "fabric-api", "name": "Fabric API" });
    api["jars"] = json!([{ "file": "a.jar" }]);
    let inside = [("a.jar", part("fabric-rendering-v1"))];
    fs::write(trial.mods().join("api.jar"), packed(&api, &inside)).unwrap();
    write(
        &trial,
        "lamps.jar",
        &json!({ "id": "lamps", "name": "Lamps" }),
    );
    write(&trial, "plain.jar", &on("plain"));
    // It has both packed into it, so what others ask for is there as well.
    let mut own = on("own");
    own["jars"] = json!([{ "file": "a.jar" }, { "file": "b.jar" }]);
    let inside = [
        ("a.jar", part("fabric-rendering-v1")),
        ("b.jar", part("lamps")),
    ];
    let own_file = trial.mods().join("own.jar");
    fs::write(&own_file, packed(&own, &inside)).unwrap();
    let needed_by = async |file: &str| removal(&trial, file).await.needed_by;
    assert!(needed_by("api.jar").await.is_empty());
    assert!(needed_by("lamps.jar").await.is_empty());
    // What it brings is there without it too.
    assert_eq!(needed_by("own.jar").await, Vec::<String>::new());

    // Nobody has them any more. The loader passes over a mod for servers.
    fs::remove_file(own_file).unwrap();
    let mut server = on("server");
    server["environment"] = json!("server");
    write(&trial, "server.jar", &server);
    assert_eq!(needed_by("api.jar").await, ["plain"]);
    assert_eq!(needed_by("lamps.jar").await, ["plain"]);

    // Another one stands for it.
    write(
        &trial,
        "suns.jar",
        &json!({ "id": "suns", "name": "Suns", "provides": ["lamps"] }),
    );
    assert!(needed_by("lamps.jar").await.is_empty());
    assert!(needed_by("suns.jar").await.is_empty());

    // What it lacks already is not lacking because of this one.
    fs::remove_file(trial.mods().join("api.jar")).unwrap();
    fs::remove_file(trial.mods().join("suns.jar")).unwrap();
    assert_eq!(needed_by("lamps.jar").await, ["plain"]);
    let game = game(&trial);
    change(&trial, &["lamps.jar"], TurnOff).await.unwrap();
    assert!(needed_by("lamps.jar").await.is_empty());
    ends(&trial, game);
}

/// From now on Modrinth knows these files of the folder. Each has the project that it is named after, and needs these.
fn knows_files(trial: &Trial, files: &[(&'static str, Value)]) {
    let builds = files.iter().map(|(project, needs)| {
        let content = fs::read(trial.mods().join(format!("{project}.jar"))).unwrap();
        let mut build = build(&trial.server, &(*project, "", needs.clone()));
        let sha512 = hash::<Sha512>(&content);
        build["files"][0]["hashes"]["sha512"] = json!(sha512);
        (sha512, build)
    });
    let known = Value::Object(builds.collect());
    says(&trial.server, "/v2/version_files", known);
}

#[tokio::test]
async fn what_modrinth_calls_required_counts_only_when_nothing_else_has_it() {
    let trial = Trial::new(&[], &[]);
    let lamps = json!({ "id": "lamps", "name": "Lamps", "version": "2" });
    let user = json!({ "id": "user", "name": "User", "depends": { "lamps": "*" } });
    let server = json!({ "id": "server", "name": "Server", "environment": "server" });
    let with_lamps = |about: &Value| {
        let mut about = about.clone();
        about["jars"] = json!([{ "file": "a.jar" }]);
        let inside = [(
            "a.jar",
            a_mod(&json!({ "id": "lamps", "version": "1" }).to_string()),
        )];
        packed(&about, &inside)
    };
    let needed_by = async || {
        let files = [
            ("lamps", json!([])),
            ("user", needs("lamps")),
            ("server", needs("lamps")),
        ];
        knows_files(&trial, &files);
        removal(&trial, "lamps.jar").await.needed_by
    };
    write(&trial, "lamps.jar", &lamps);
    write(&trial, "user.jar", &user);
    write(&trial, "server.jar", &server);
    assert_eq!(needed_by().await, ["User"]);

    // Another one has it packed into it, first one that is about to go.
    let host = trial.mods().join("host.jar");
    fs::write(&host, with_lamps(&json!({ "id": "host", "name": "Host" }))).unwrap();
    let game = game(&trial);
    change(&trial, &["host.jar"], Remove).await.unwrap();
    assert_eq!(needed_by().await, ["User"]);
    change(&trial, &["host.jar"], Keep).await.unwrap();
    ends(&trial, game);
    assert!(needed_by().await.is_empty());

    // The one that is packed in is too old for it.
    let mut newer = user.clone();
    newer["depends"] = json!({ "lamps": ">=2" });
    write(&trial, "user.jar", &newer);
    assert_eq!(needed_by().await, ["User"]);
    fs::remove_file(host).unwrap();

    // It has it packed into itself.
    fs::write(trial.mods().join("user.jar"), with_lamps(&user)).unwrap();
    assert!(needed_by().await.is_empty());

    // Its file does not ask for it, and its authors say on Modrinth that it does.
    write(&trial, "user.jar", &json!({ "id": "user", "name": "User" }));
    assert_eq!(needed_by().await, ["User"]);
}

#[tokio::test]
async fn a_library_that_is_needed_by_its_build_alone_stays() {
    let by_build = |id: &str| json!([{ "version_id": id, "dependency_type": "required" }]);
    for (build, libraries, unknown) in [
        ("sodium1", vec![], vec![]),
        // Another build of it may do as well.
        ("sodium9", vec![library("SODIUM")], vec!["OTHER"]),
    ] {
        let other: Mod = ("other", "another", by_build(build));
        let trial = Trial::new(&[iris(), sodium()], &[("other.jar", other.clone())]);
        trial.add("iris").await;
        trial.knows(&[iris(), sodium(), other]);
        let found = removal(&trial, "iris.jar").await;
        assert_eq!(found.libraries, libraries, "{build}");
        let names: Vec<_> = found
            .unknown
            .iter()
            .map(|name| name.to_uppercase())
            .collect();
        assert_eq!(
            names,
            unknown
                .iter()
                .map(|name| format!("{name}.JAR"))
                .collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn a_library_that_came_along_by_its_build_alone_is_offered() {
    let needs = json!([{ "version_id": "sodium1", "dependency_type": "required" }]);
    let top: Mod = ("top", "a top", needs);
    let trial = Trial::new(&[top.clone(), sodium()], &[]);
    says(
        &trial.server,
        "/v2/version/sodium1",
        build(&trial.server, &sodium()),
    );
    trial.add("top").await;
    trial.knows(&[top, sodium()]);
    let found = removal(&trial, "top.jar").await;
    assert_eq!(found.libraries, [library("SODIUM")]);
}

#[tokio::test]
async fn what_waits_is_not_done_in_the_middle_of_a_copy() {
    let trial = both().await;
    let running = game(&trial);
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    let copy = trial.core.busy.begin("modded", InstanceWork::Copy).ok();
    ends(&trial, running);
    let changer = &trial.core.changer;
    changer.settle("modded");
    changer.settle_after_a_copy("modded");
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    drop(copy);

    for work in [InstanceWork::Launch, InstanceWork::Game] {
        let held = trial.core.busy.begin("modded", work).ok();
        changer.settle_after_a_copy("modded");
        assert_eq!(trial.names(), ["iris.jar", "sodium.jar"], "{work:?}");
        drop(held);
    }
    // A copy does it at its end.
    let wanted = InstanceCopy {
        name: "Twin".into(),
        worlds: false,
    };
    let task = trial.core.duplicate_instance("modded", wanted).unwrap();
    trial.end_of(task).await;
    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn what_is_changed_while_the_game_runs_is_done_when_it_has_ended() {
    let trial = both().await;
    fs::write(trial.mods().join("mine.jar.disabled"), "my own").unwrap();
    let before = ["iris.jar", "mine.jar.disabled", "sodium.jar"];
    let game = game(&trial);
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    change(&trial, &["sodium.jar"], TurnOff).await.unwrap();
    change(&trial, &["mine.jar.disabled"], TurnOn)
        .await
        .unwrap();

    assert_eq!(trial.names(), before);
    let waiting: Vec<_> = seen(&trial)
        .await
        .iter()
        .map(|one| (one.is_on, one.waiting))
        .collect();
    assert_eq!(
        waiting,
        [
            (true, Some(Remove)),
            (false, Some(TurnOn)),
            (true, Some(TurnOff))
        ]
    );
    // It has been asked for again.
    let there = trial.core.mods_there("modded").await.unwrap();
    assert_eq!(there, ["sodium"]);
    // Not even another launcher does it now.
    trial.core.changer.settle("modded");
    assert_eq!(trial.names(), before);

    ends(&trial, game);
    assert_eq!(trial.names(), ["mine.jar", "sodium.jar.disabled"]);
    assert_eq!(trial.recycled(), ["iris.jar"]);
    let lock = lock_of(&trial);
    assert_eq!(lock.get("waiting"), None);
    assert_eq!(lock["content"].as_array().unwrap().len(), 1);
    assert_eq!(entry(&trial, "sodium")["enabled"], false);
}

#[tokio::test]
async fn what_waits_can_be_taken_back() {
    let trial = both().await;
    let game = game(&trial);
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    change(&trial, &["iris.jar"], Keep).await.unwrap();
    change(&trial, &["sodium.jar"], TurnOff).await.unwrap();
    change(&trial, &["sodium.jar"], TurnOn).await.unwrap();
    assert!(seen(&trial).await.iter().all(|one| one.waiting.is_none()));
    // The last word counts.
    change(&trial, &["iris.jar"], TurnOff).await.unwrap();
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    assert_eq!(lock_of(&trial)["waiting"].as_array().unwrap().len(), 1);
    ends(&trial, game);
    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn what_waits_is_for_the_file_that_was_there() {
    let trial = both().await;
    let game = game(&trial);
    change(&trial, &["iris.jar", "sodium.jar"], Remove)
        .await
        .unwrap();
    fs::write(trial.mods().join("iris.jar"), "another build").unwrap();
    fs::remove_file(trial.mods().join("sodium.jar")).unwrap();
    ends(&trial, game);
    assert_eq!(trial.names(), ["iris.jar"]);
    assert_eq!(trial.recycled(), Vec::<String>::new());
    assert_eq!(lock_of(&trial).get("waiting"), None);
}

#[tokio::test]
async fn what_cannot_be_done_goes_on_waiting_and_the_rest_is_done() {
    let trial = both().await;
    let running = game(&trial);
    change(&trial, &["iris.jar"], TurnOff).await.unwrap();
    change(&trial, &["sodium.jar"], TurnOff).await.unwrap();
    let taken = trial.mods().join("iris.jar.disabled");
    fs::write(&taken, "another").unwrap();
    ends(&trial, running);
    assert_eq!(
        trial.names(),
        ["iris.jar", "iris.jar.disabled", "sodium.jar.disabled"]
    );
    assert_eq!(lock_of(&trial)["waiting"][0]["file"], "iris.jar");

    // Without a game a change is made at once, and nothing waits for the file any more.
    fs::remove_file(taken).unwrap();
    change(&trial, &["iris.jar"], Keep).await.unwrap();
    assert_eq!(lock_of(&trial).get("waiting"), None);
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar.disabled"]);
}

#[tokio::test]
async fn a_library_stays_for_a_mod_that_comes_while_it_waits() {
    for wish in [Remove, TurnOff] {
        let more: Mod = ("more", "one more", needs("sodium"));
        let all = [iris(), sodium(), more];
        let trial = Trial::new(&all, &[]);
        trial.add("iris").await;
        trial.knows(&all);
        let game = game(&trial);
        change(&trial, &["sodium.jar"], wish).await.unwrap();
        trial.add("more").await;
        ends(&trial, game);
        assert_eq!(trial.names(), ["iris.jar", "more.jar", "sodium.jar"]);
        assert_eq!(entry(&trial, "sodium")["enabled"], true);
        assert_eq!(lock_of(&trial).get("waiting"), None);
    }
}

#[tokio::test]
async fn a_mod_that_waits_to_leave_can_be_installed_again() {
    let trial = both().await;
    let game = game(&trial);
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    trial.add("iris").await;
    ends(&trial, game);
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn a_task_that_works_with_the_mods_does_what_has_waited_first() {
    let trial = both().await;
    let running = game(&trial);
    change(&trial, &["iris.jar"], Remove).await.unwrap();
    // The game ends while a task works with the mods. It has read the lockfile already.
    let task = trial.core.busy.begin("modded", InstanceWork::Mods).ok();
    ends(&trial, running);
    trial.core.changer.settle("modded");
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    drop(task);

    trial.add("sodium").await;
    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn nothing_changes_beside_work_that_reads_the_mods() {
    let trial = both().await;
    for work in [
        InstanceWork::Launch,
        InstanceWork::Mods,
        InstanceWork::Update,
        InstanceWork::Copy,
    ] {
        let held = trial.core.busy.begin("modded", work).ok();
        let error = change(&trial, &["iris.jar"], TurnOff).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InstanceBusy, "{work:?}");
        drop(held);
    }
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn a_damaged_lockfile_does_not_stop_a_change_and_a_later_one_does() {
    let trial = both().await;
    let file = root_of(&trial).join("content.lock.json");
    fs::write(&file, r#"{ "schema": 99, "content": [] }"#).unwrap();
    assert!(change(&trial, &["iris.jar"], TurnOff).await.is_err());
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);

    fs::write(&file, "no json").unwrap();
    change(&trial, &["iris.jar"], TurnOff).await.unwrap();
    assert_eq!(trial.names(), ["iris.jar.disabled", "sodium.jar"]);
}

/// Also when somebody has turned it off by hand while it waited.
#[tokio::test]
async fn a_name_from_a_strange_lockfile_leads_nowhere() {
    let trial = both().await;
    let file = root_of(&trial).join("content.lock.json");
    let mut lock = lock_of(&trial);
    let sha512 = entry(&trial, "iris")["sha512"].clone();
    for name in ["../instance.json", "../../out.jar", "notes.txt", ""] {
        lock["waiting"] = json!([{ "file": name, "sha512": sha512, "change": "remove" }]);
        fs::write(&file, lock.to_string()).unwrap();
        assert!(Lock::read(&root_of(&trial)).is_err(), "{name}");
    }
    renamed(&trial, "iris.jar", "other.jar");
    lock["waiting"] = json!([{ "file": "iris.jar", "sha512": sha512, "change": "remove" }]);
    fs::write(&file, lock.to_string()).unwrap();
    trial.core.changer.settle("modded");
    assert_eq!(trial.names(), ["other.jar", "sodium.jar"]);
}
