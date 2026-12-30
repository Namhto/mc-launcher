use std::fs;

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};

use super::*;
use crate::busy::InstanceWork;
use crate::content::add::tests::{Mod, Trial, build, error_of, root_of, says};
use crate::content::lock::Lock;
use crate::task::{Task, TaskState};

/// Three mods. The first one needs the last one.
fn three() -> [Mod; 3] {
    let needs = json!([{ "project_id": "lib", "dependency_type": "required" }]);
    [
        ("one", "first", needs),
        ("two", "second", json!([])),
        ("lib", "a library", json!([])),
    ]
}

/// Writes the preset "mine" with these entries: a project, and the build that it names.
fn preset(trial: &Trial, entries: &[(&str, Option<&str>)]) {
    let entries = entries.iter().map(|(project, version)| {
        json!({ "source": "modrinth", "project": project, "version": version })
    });
    let entries: Vec<Value> = entries.collect();
    let all = json!({ "schema": 1, "name": "Mine", "loader": "fabric", "entries": entries });
    let folder = trial.root.path().join("presets");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("mine.json"), all.to_string()).unwrap();
}

async fn plan(trial: &Trial) -> PresetPlanSeen {
    let plan = trial.core.plan_preset_for("modded", "mine", vec![]).await;
    plan.unwrap()
}

async fn apply_as(trial: &Trial, token: &str) -> Task {
    let begun = trial.core.apply_preset("modded", "mine", vec![], token);
    let id = begun.await.unwrap().task().expect("it begins");
    trial.end_of(id).await
}

async fn apply(trial: &Trial) -> Task {
    let token = plan(trial).await.token;
    apply_as(trial, &token).await
}

async fn go_back(trial: &Trial) -> Task {
    let id = trial.core.undo_update("modded").unwrap().task().unwrap();
    trial.end_of(id).await
}

/// Every file of the instance and what is in it.
fn all_files(trial: &Trial) -> Vec<(String, Vec<u8>)> {
    fn below(folder: &Path, found: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => below(&path, found),
                false => found.push((path.display().to_string(), fs::read(&path).unwrap())),
            }
        }
    }
    let mut found = Vec::new();
    below(&root_of(trial), &mut found);
    found.sort();
    found
}

/// The projects in the lockfile, and why each is there.
fn reasons(trial: &Trial) -> Vec<(String, Reason)> {
    let lock = Lock::read(&root_of(trial)).unwrap();
    let mut all: Vec<_> = lock
        .mods()
        .map(|one| (one.project.clone(), one.reason.clone()))
        .collect();
    all.sort_by(|one, other| one.0.cmp(&other.0));
    all
}

fn presets_of(trial: &Trial) -> Vec<String> {
    trial.core.instance("modded").unwrap().presets
}

fn from_mine() -> Reason {
    Reason::Preset { id: "mine".into() }
}

fn library_of(id: &str) -> Reason {
    Reason::Dependency { id: id.into() }
}

/// A trial with the three mods, a file of the player, and the preset with the first two.
fn trial() -> Trial {
    let trial = Trial::new(&three(), &[]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    preset(&trial, &[("one", None), ("two", None)]);
    trial
}

/// The next build of a mod, with this in its file. It comes before the one that is there.
fn has_newer(trial: &Trial, one: &Mod, content: &'static str) {
    let mut newer = build(&trial.server, &(one.0, content, one.2.clone()));
    newer["id"] = json!(format!("{}2", one.0));
    newer["version_number"] = json!("2");
    newer["date_published"] = json!("2026-12-20T00:00:00Z");
    newer["files"][0]["url"] = json!(trial.server.url(&format!("/{}2.jar", one.0)));
    newer["files"][0]["filename"] = json!(format!("{}2.jar", one.0));
    let builds = json!([newer, build(&trial.server, one)]);
    says(
        &trial.server,
        &format!("/v2/project/{}/version", one.0),
        builds,
    );
    let file = Answer::status(200).body(content);
    trial.server.serve(&format!("/{}2.jar", one.0), [file]);
}

#[tokio::test]
async fn a_look_changes_nothing_and_says_what_comes() {
    let trial = trial();
    let before = all_files(&trial);

    let plan = plan(&trial).await;

    assert_eq!(all_files(&trial), before);
    assert_eq!(plan.game, "26.4.1");
    let results: Vec<_> = plan
        .mods
        .iter()
        .map(|one| {
            (
                one.name.as_str(),
                one.version.as_deref(),
                one.result.clone(),
            )
        })
        .collect();
    let added = PlannedResult::Added {
        needed_by: "ONE".into(),
        is_there: false,
    };
    let ready = PlannedResult::Ready { is_another: false };
    let expected = [
        ("ONE", Some("1"), ready.clone()),
        ("TWO", Some("1"), ready),
        ("LIB", Some("1"), added),
    ];
    assert_eq!(results, expected);
    let size = "first".len() + "second".len() + "a library".len();
    assert_eq!((plan.files, plan.bytes), (3, size as u64));
    assert!(plan.changes);
}

#[tokio::test]
async fn all_of_it_comes_beside_what_the_player_has_and_can_go_again() {
    let trial = trial();

    let task = apply(&trial).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: applying Mine");
    assert_eq!(&*task.stage, "Mine is applied.");
    assert_eq!(task.instance.unwrap().work, InstanceWork::Apply);
    let names = ["lib.jar", "mine.jar", "one.jar", "two.jar"];
    assert_eq!(trial.names(), names);
    let expected = [
        ("lib".into(), library_of("one")),
        ("one".into(), from_mine()),
        ("two".into(), from_mine()),
    ];
    assert_eq!(reasons(&trial), expected);
    assert_eq!(presets_of(&trial), ["mine"]);
    assert!(trial.is_nothing_aside());
    let last = trial
        .core
        .instance_mods("modded")
        .await
        .unwrap()
        .last_update;
    assert_eq!(last.unwrap().preset.as_deref(), Some("Mine"));

    // There is nothing more to do then.
    trial.knows(&three());
    let again = plan(&trial).await;
    assert!(!again.changes);
    assert!(
        again
            .mods
            .iter()
            .all(|one| one.result == PlannedResult::There)
    );

    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["mine.jar"]);
    assert_eq!(reasons(&trial), []);
    assert_eq!(presets_of(&trial), Vec::<String>::new());
}

#[tokio::test]
async fn what_the_preset_has_no_more_goes_and_comes_back() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    preset(&trial, &[("two", None)]);

    let names: Vec<_> = plan(&trial)
        .await
        .removed
        .into_iter()
        .map(|one| one.name)
        .collect();
    assert_eq!(names, ["LIB", "ONE"]);
    let task = apply(&trial).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["mine.jar", "two.jar"]);
    assert_eq!(reasons(&trial), [("two".into(), from_mine())]);
    // They are not in the recycle bin, because the player can go back.
    assert_eq!(trial.recycled(), Vec::<String>::new());

    go_back(&trial).await;
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
    assert_eq!(reasons(&trial).len(), 3);
    // It had the preset before as well.
    assert_eq!(presets_of(&trial), ["mine"]);
}

#[tokio::test]
async fn the_build_that_the_preset_names_takes_the_place_of_another_one_and_stays() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    let [_, two, _] = three();
    has_newer(&trial, &two, "the second build");
    // This asks anew, and what it says is not wanted here.
    let _ = trial.core.mod_updates("modded", true).await;
    // Without a build that it names, what is there stays.
    assert!(!plan(&trial).await.changes);

    preset(&trial, &[("one", None), ("two", Some("two2"))]);
    let seen = plan(&trial).await;
    let changed = PlannedResult::Changed { from: "1".into() };
    assert_eq!(seen.mods[1].result, changed);
    assert_eq!(seen.files, 1);
    apply(&trial).await;

    assert_eq!(
        trial.names(),
        ["lib.jar", "mine.jar", "one.jar", "two2.jar"]
    );
    let mods = trial.core.instance_mods("modded").await.unwrap();
    let pinned: Vec<_> = mods.mods.iter().filter(|one| one.is_pinned).collect();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].project.as_deref(), Some("two"));

    go_back(&trial).await;
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
    let mods = trial.core.instance_mods("modded").await.unwrap().mods;
    assert!(mods.iter().all(|one| !one.is_pinned && one.is_on));
}

#[tokio::test]
async fn a_file_that_is_wrong_changes_nothing() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());
    // One goes, one comes, and its library cannot come.
    preset(&trial, &[("one", None)]);
    let wrong = Answer::status(200).body("a libraro");
    trial.server.serve("/lib.jar", [wrong]);
    let before = all_files(&trial);
    let seen = plan(&trial).await;
    assert_eq!((seen.files, seen.removed.len()), (2, 1));

    let error = error_of(apply_as(&trial, &seen.token).await);

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(
        error.message.ends_with("Nothing was changed."),
        "{}",
        error.message
    );
    assert_eq!(all_files(&trial), before);
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn only_what_the_player_has_seen_is_done() {
    let trial = trial();
    let token = plan(&trial).await.token;
    assert_eq!(plan(&trial).await.token, token, "it says the same");
    preset(&trial, &[("one", None)]);

    let error = error_of(apply_as(&trial, &token).await);

    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(trial.names(), ["mine.jar"]);
    assert_eq!(presets_of(&trial), Vec::<String>::new());
}

#[tokio::test]
async fn a_library_that_the_preset_names_itself_is_one_of_its_mods() {
    let trial = trial();
    trial.add("one").await;
    trial.knows(&three());
    preset(&trial, &[("lib", None), ("two", None)]);

    apply(&trial).await;

    let expected = [
        ("lib".into(), from_mine()),
        ("one".into(), Reason::User),
        ("two".into(), from_mine()),
    ];
    assert_eq!(reasons(&trial), expected);
    go_back(&trial).await;
    let before = [
        ("lib".into(), library_of("one")),
        ("one".into(), Reason::User),
    ];
    assert_eq!(reasons(&trial), before);
}

#[tokio::test]
async fn once_the_player_adds_another_mod_there_is_nothing_to_go_back_to() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());

    trial.add("one").await;

    let mods = trial.core.instance_mods("modded").await.unwrap();
    assert_eq!(mods.last_update, None);
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
}

#[tokio::test]
async fn a_name_from_a_strange_lockfile_is_not_the_one_that_is_shown() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    let file = root_of(&trial).join("content.lock.json");
    let lock = fs::read_to_string(&file)
        .unwrap()
        .replace("\"TWO\"", "\"Sodium\"");
    assert!(lock.contains("Sodium"));
    fs::write(&file, lock).unwrap();

    let names: Vec<_> = plan(&trial)
        .await
        .mods
        .into_iter()
        .map(|one| one.name)
        .collect();

    assert_eq!(names, ["ONE", "TWO"]);
}
