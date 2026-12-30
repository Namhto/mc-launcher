use std::fs;
use std::time::{Duration, Instant};

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};

use super::super::add::tests::{Trial, iris, root_of, sodium};
use super::*;
use crate::error::ErrorCode;

fn lock_of(trial: &Trial) -> Value {
    let lock = fs::read(root_of(trial).join("content.lock.json")).unwrap();
    serde_json::from_slice(&lock).unwrap()
}

fn write(trial: &Trial, lock: &Value) {
    fs::write(root_of(trial).join("content.lock.json"), lock.to_string()).unwrap();
}

fn entries_of(trial: &Trial, id: &str) -> Value {
    let file = trial.root.path().join(format!("presets/{id}.json"));
    let file: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    file["entries"].clone()
}

#[tokio::test]
async fn a_preset_gets_the_mods_that_the_player_chose() {
    // Iris brings Sodium.
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    fs::write(trial.mods().join("Also mine.jar.disabled"), "another").unwrap();

    let told = trial.core.mods_for_preset("modded").await.unwrap();

    let expected = Portable {
        mods: vec!["IRIS".into()],
        local: vec!["Also mine.jar".into(), "mine.jar".into()],
        libraries: true,
        ..Portable::default()
    };
    assert_eq!(told, expected);
    // To look changes nothing.
    assert_eq!(trial.core.presets().unwrap().all, []);

    let made = trial
        .core
        .save_as_preset("modded", " Shaders ")
        .await
        .unwrap();
    assert_eq!((&*made.id, &*made.name), ("shaders", "Shaders"));
    let entries = json!([{ "source": "modrinth", "project": "iris", "slug": "iris" }]);
    assert_eq!(entries_of(&trial, "shaders"), entries);
}

#[tokio::test]
async fn a_chosen_version_goes_along_and_a_mod_that_is_off_does_not() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    let mut lock = lock_of(&trial);
    let build = lock["content"][0]["version"].clone();
    for one in lock["content"].as_array_mut().unwrap() {
        // One came with another preset, and that is a choice of the player too.
        one["reason"] = json!({ "type": "preset", "id": "mine" });
    }
    lock["content"][0]["pinned"] = json!(true);
    write(&trial, &lock);
    let names = |lock: &Value, at: usize| lock["content"][at]["name"].as_str().unwrap().to_owned();
    let (first, second) = (names(&lock, 0), names(&lock, 1));

    let (entries, told) = trial
        .core
        .adder()
        .unwrap()
        .portable("modded")
        .await
        .unwrap();
    assert_eq!(told.mods, [first.clone(), second.clone()]);
    assert_eq!(told.pinned, [&*first]);
    assert!(!told.libraries && told.off.is_empty() && told.local.is_empty());
    let versions: Vec<_> = entries.into_iter().map(|one| one.version).collect();
    assert_eq!(versions, [build.as_str().map(Into::into), None]);

    // The first is turned off, and the file of the second is gone.
    let file = |at: usize| {
        let file = lock["content"][at]["file"].as_str().unwrap();
        trial.mods().join(file.trim_start_matches("mods/"))
    };
    let off = file(0).with_extension("jar.disabled");
    fs::rename(file(0), off).unwrap();
    fs::remove_file(file(1)).unwrap();
    let told = trial.core.mods_for_preset("modded").await.unwrap();
    let expected = Portable {
        off: vec![first],
        ..Portable::default()
    };
    assert_eq!(told, expected);

    let refused = trial
        .core
        .save_as_preset("modded", "Mine")
        .await
        .unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput);
    assert_eq!(trial.core.presets().unwrap().all, []);
}

#[tokio::test]
async fn without_an_answer_from_modrinth_the_preset_is_made_all_the_same() {
    let before = Trial::new(&[iris(), sodium()], &[]);
    before.add("iris").await;
    // Another launcher, which has never asked, gets the same folder.
    let trial = Trial::new(&[], &[]);
    write(&trial, &lock_of(&before));
    fs::copy(
        before.mods().join("iris.jar"),
        trial.mods().join("iris.jar"),
    )
    .unwrap();
    trial.server.serve("/v2/projects", [Answer::status(500)]);

    let made = trial.core.save_as_preset("modded", "Mine").await.unwrap();

    assert_eq!(made.entries.len(), 1);
    assert_eq!(made.entries[0].short, None);
}

#[tokio::test]
async fn a_library_on_a_chosen_version_goes_in_and_one_of_a_mod_that_is_off_is_named() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    fs::rename(
        trial.mods().join("iris.jar"),
        trial.mods().join("iris.jar.disabled"),
    )
    .unwrap();

    let told = trial.core.mods_for_preset("modded").await.unwrap();

    let lock = lock_of(&trial);
    let mut entries = lock["content"].as_array().unwrap().iter();
    let library = entries.find(|one| one["project"] == "sodium").unwrap();
    let library = library["name"].as_str().unwrap().to_owned();
    let expected = Portable {
        off: vec!["IRIS".into()],
        strays: vec![library.clone()],
        ..Portable::default()
    };
    assert_eq!(told, expected);

    let mut lock = lock_of(&trial);
    for one in lock["content"].as_array_mut().unwrap() {
        if one["project"] == "sodium" {
            one["pinned"] = json!(true);
        }
    }
    write(&trial, &lock);
    let told = trial.core.mods_for_preset("modded").await.unwrap();
    let expected = Portable {
        mods: vec![library.clone()],
        pinned: vec![library],
        off: vec!["IRIS".into()],
        ..Portable::default()
    };
    assert_eq!(told, expected);
}

#[tokio::test]
async fn one_file_is_one_mod_whatever_the_lockfile_of_somebody_else_says() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("sodium").await;
    let mut lock = lock_of(&trial);
    let mut another = lock["content"][0].clone();
    another["project"] = json!("another");
    lock["content"].as_array_mut().unwrap().push(another);
    write(&trial, &lock);

    let (chosen, told) = trial
        .core
        .adder()
        .unwrap()
        .portable("modded")
        .await
        .unwrap();

    assert_eq!(told.mods.len(), 1);
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].project, "sodium");
}

#[tokio::test]
async fn a_name_that_cannot_be_is_refused_before_modrinth_is_asked() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    let before = trial.server.requests().len();

    let refused = trial.core.save_as_preset("modded", " ").await.unwrap_err();

    assert_eq!(refused.code, ErrorCode::InvalidInput);
    assert_eq!(trial.server.requests().len(), before);
}

#[tokio::test]
async fn a_slow_modrinth_does_not_hold_the_preset_up() {
    let before = Trial::new(&[iris(), sodium()], &[]);
    before.add("iris").await;
    let trial = Trial::new(&[], &[]);
    write(&trial, &lock_of(&before));
    fs::copy(
        before.mods().join("iris.jar"),
        trial.mods().join("iris.jar"),
    )
    .unwrap();
    let late = Answer::file("[]").after(Duration::from_secs(15));
    trial.server.serve("/v2/projects", [late]);

    let begun = Instant::now();
    let made = trial.core.save_as_preset("modded", "Mine").await.unwrap();

    assert_eq!(made.entries.len(), 1);
    assert!(begun.elapsed() < Duration::from_secs(10));
}
