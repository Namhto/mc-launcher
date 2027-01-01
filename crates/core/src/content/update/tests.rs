use std::fs;
use std::slice;

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::Sha512;

use super::super::about::tests::a_mod;
use super::super::add::tests::{
    Mod, Trial, build, error_of, hash, iris, locked, needed_by, needs, renamed, root_of, says,
    sodium,
};
use super::super::change::ModChange;
use super::*;
use crate::busy::{Begun, InstanceWork};
use crate::task::{Task, TaskState};

/// The next build of a mod: what is in its file, and what it says of others.
type Next = (&'static str, &'static str, Value);

fn next_build(trial: &Trial, (id, content, others): &Next) -> Value {
    let hashes = json!({ "sha1": hash::<Sha1>(content), "sha512": hash::<Sha512>(content) });
    let file = json!({ "url": trial.server.url(&format!("/{id}2.jar")), "filename": format!("{id}2.jar"),
        "size": content.len(), "hashes": hashes });
    json!({ "id": format!("{id}2"), "project_id": id, "version_number": "2", "version_type": "release",
        "date_published": "2026-12-20T00:00:00Z", "game_versions": [], "files": [file],
        "dependencies": others })
}

/// From now on Modrinth has a newer build of each of these. `mods` are those that are in the instance.
fn has_newer(trial: &Trial, mods: &[Mod], next: &[Next]) {
    let mut known = serde_json::Map::new();
    let mut newest = serde_json::Map::new();
    for one in mods {
        let old = build(&trial.server, one);
        let new = next.iter().find(|next| next.0 == one.0);
        known.insert(hash::<Sha512>(one.1), old.clone());
        let newer = new.map_or(old, |new| next_build(trial, new));
        newest.insert(hash::<Sha512>(one.1), newer);
    }
    for one in next {
        known.insert(hash::<Sha512>(one.1), next_build(trial, one));
        let answer = Answer::status(200).body(one.1);
        trial.server.serve(&format!("/{}2.jar", one.0), [answer]);
    }
    says(&trial.server, "/v2/version_files", known.into());
    says(&trial.server, "/v2/version_files/update", newest.into());
}

async fn end(trial: &Trial, begun: Result<Begun>) -> Task {
    let id = begun.unwrap().task().expect("it begins");
    trial.end_of(id).await
}

async fn update(trial: &Trial, project: Option<&str>) -> Task {
    end(trial, trial.core.update_mods("modded", project)).await
}

async fn go_back(trial: &Trial) -> Task {
    end(trial, trial.core.undo_update("modded")).await
}

async fn mods(trial: &Trial) -> InstanceMods {
    trial.core.instance_mods("modded").await.unwrap()
}

/// The folders with files from before an update, and how many files are in each.
fn kept(trial: &Trial) -> Vec<usize> {
    let folders = fs::read_dir(root_of(trial).join("history"));
    let folders = folders.into_iter().flatten().flatten();
    folders
        .map(|folder| fs::read_dir(folder.path()).unwrap().count())
        .collect()
}

fn new_iris() -> Next {
    ("iris", "new shaders", needs("sodium"))
}

fn new_sodium() -> Next {
    ("sodium", "a new mod", json!([]))
}

/// An instance with Iris and Sodium, of which both have a newer build.
async fn both() -> Trial {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    has_newer(&trial, &[iris(), sodium()], &[new_iris(), new_sodium()]);
    trial
}

#[tokio::test]
async fn one_question_finds_every_newer_build() {
    let trial = both().await;
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();

    let updates = trial.core.mod_updates("modded", false).await.unwrap();

    assert_eq!(updates.newer, ["iris", "sodium"]);
    assert_eq!(updates.unknown, Vec::<String>::new());
    // Not that of the player.
    let mut known = updates.known;
    known.sort();
    let mut expected = [hash::<Sha512>("shaders"), hash::<Sha512>("a mod")];
    expected.sort();
    assert_eq!(known, expected);
    let asked = trial.server.requests_for("/v2/version_files/update");
    assert_eq!(asked.len(), 1);
    let question: Value = serde_json::from_slice(&asked[0].body).unwrap();
    assert_eq!(question["hashes"].as_array().unwrap().len(), 2);
    assert_eq!(question["game_versions"], json!(["26.4.1"]));
    assert_eq!(question["loaders"], json!(["fabric"]));
    assert_eq!(question["version_types"], json!(["release"]));
}

#[tokio::test]
async fn an_older_build_is_no_update() {
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    has_newer(&trial, &[sodium()], &[new_sodium()]);
    let mut old = next_build(&trial, &new_sodium());
    old["date_published"] = json!("2026-11-01T00:00:00Z");
    let newest = json!({ hash::<Sha512>("a mod"): old });
    says(&trial.server, "/v2/version_files/update", newest);

    let updates = trial.core.mod_updates("modded", false).await.unwrap();

    assert_eq!(updates.newer, Vec::<String>::new());
    let task = update(&trial, None).await;
    assert_eq!(&*task.stage, "Every mod is up to date");
    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn all_are_updated_and_the_player_can_go_back() {
    let trial = both().await;
    renamed(&trial, "sodium.jar", "sodium.jar.disabled");

    let task = update(&trial, None).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: updating mods");
    assert_eq!(&*task.stage, "Updated: IRIS, SODIUM");
    assert_eq!(task.instance.unwrap().work, InstanceWork::Update);
    // Iris needs Sodium, so it is on again.
    assert_eq!(trial.names(), ["iris2.jar", "sodium2.jar"]);
    let new = fs::read(trial.mods().join("iris2.jar")).unwrap();
    assert_eq!(new, b"new shaders");
    let expected = [
        ("mods/sodium2.jar".into(), needed_by("iris"), true),
        ("mods/iris2.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);
    assert_eq!(kept(&trial), [2]);
    assert!(trial.is_nothing_aside());
    let last = mods(&trial).await.last_update.unwrap();
    assert_eq!(last.names, ["IRIS", "SODIUM"]);
    assert!(last.at > 1_700_000_000);

    let task = go_back(&trial).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.stage, "The mods are as before the update");
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar.disabled"]);
    assert_eq!(fs::read(trial.mods().join("iris.jar")).unwrap(), b"shaders");
    let before = [
        ("mods/sodium.jar".into(), needed_by("iris"), false),
        ("mods/iris.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), before);
    assert_eq!(kept(&trial), Vec::<usize>::new());
    assert!(trial.is_nothing_aside());
    assert_eq!(mods(&trial).await.last_update, None);
    let again = go_back(&trial).await;
    assert_eq!(&*again.stage, "There is no update to go back from");
}

/// The launcher knows them from the lockfile, and a question for each mod would take long.
#[tokio::test]
async fn an_update_asks_nobody_what_the_mods_are_called() {
    let trial = both().await;
    trial.server.serve("/v2/projects", [Answer::status(500)]);
    // What was said before is forgotten.
    trial.core.mod_updates("modded", true).await.unwrap();
    let before = trial.server.requests_for("/v2/projects").len();

    let task = update(&trial, None).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.server.requests_for("/v2/projects").len(), before);
}

#[tokio::test]
async fn one_mod_is_updated_with_the_library_that_it_needs() {
    let trial = both().await;
    update(&trial, Some("sodium")).await;
    assert_eq!(trial.names(), ["iris.jar", "sodium2.jar"]);

    let trial = both().await;
    update(&trial, Some("iris")).await;
    assert_eq!(trial.names(), ["iris2.jar", "sodium2.jar"]);
}

#[tokio::test]
async fn a_mod_that_is_off_stays_off() {
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    renamed(&trial, "sodium.jar", "sodium.jar.disabled");
    has_newer(&trial, &[sodium()], &[new_sodium()]);

    update(&trial, None).await;
    assert_eq!(trial.names(), ["sodium2.jar.disabled"]);
    let off = [("mods/sodium2.jar".into(), Reason::User, false)];
    assert_eq!(locked(&trial), off);

    // The player turns it on before going back.
    renamed(&trial, "sodium2.jar.disabled", "sodium2.jar");
    go_back(&trial).await;
    assert_eq!(trial.names(), ["sodium.jar"]);
    assert!(locked(&trial)[0].2);
}

#[tokio::test]
async fn a_newer_build_with_the_same_file_name_takes_its_place() {
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    has_newer(&trial, &[sodium()], &[new_sodium()]);
    let mut new = next_build(&trial, &new_sodium());
    new["files"][0]["filename"] = json!("Sodium.jar");
    let newest = json!({ hash::<Sha512>("a mod"): new });
    says(&trial.server, "/v2/version_files/update", newest);

    update(&trial, None).await;
    assert_eq!(trial.names(), ["Sodium.jar"]);
    let content = || fs::read(trial.mods().join("sodium.jar")).unwrap();
    assert_eq!(content(), b"a new mod");
    go_back(&trial).await;
    assert_eq!(content(), b"a mod");
}

#[tokio::test]
async fn what_a_newer_build_needs_comes_and_goes_with_it() {
    let base: Mod = ("base", "a base", json!([]));
    let trial = Trial::new(&[sodium(), base.clone()], &[]);
    trial.add("sodium").await;
    let next = ("sodium", "a new mod", needs("base"));
    has_newer(&trial, &[sodium()], &[next]);

    update(&trial, None).await;
    assert_eq!(trial.names(), ["base.jar", "sodium2.jar"]);
    let base_entry = ("mods/base.jar".into(), needed_by("sodium"), true);
    assert!(locked(&trial).contains(&base_entry));
    go_back(&trial).await;
    assert_eq!(trial.names(), ["sodium.jar"]);
    assert_eq!(locked(&trial).len(), 1);
}

#[tokio::test]
async fn what_came_with_an_update_stays_once_another_mod_was_added() {
    let base: Mod = ("base", "a base", json!([]));
    let other: Mod = ("other", "one more", needs("base"));
    let trial = Trial::new(&[sodium(), base.clone(), other], &[]);
    trial.add("sodium").await;
    let next = ("sodium", "a new mod", needs("base"));
    has_newer(&trial, &[sodium(), base], &[next]);
    update(&trial, None).await;

    trial.add("other").await;
    go_back(&trial).await;

    assert_eq!(trial.names(), ["base.jar", "other.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_update_that_does_not_fit_the_others_is_left_out() {
    let trial = both().await;
    let against = json!([{ "project_id": "sodium", "dependency_type": "incompatible" }]);
    let next: Next = ("iris", "new shaders", against);
    has_newer(&trial, &[iris(), sodium()], &[next, new_sodium()]);

    let task = update(&trial, None).await;

    let said = "Updated: SODIUM. Left as they were, because their newer version does not fit the other mods: IRIS";
    assert_eq!(&*task.stage, said);
    assert_eq!(trial.names(), ["iris.jar", "sodium2.jar"]);
    // The tab knows it from then on.
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert_eq!(
        (updates.newer, updates.left),
        (vec!["iris".into()], vec!["iris".into()])
    );

    // The player can still go back from the update before.
    let error = error_of(update(&trial, Some("iris")).await);
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(error.message.contains("IRIS"), "{}", error.message);
    assert_eq!(trial.names(), ["iris.jar", "sodium2.jar"]);
}

#[tokio::test]
async fn a_mod_that_has_to_stay_does_not_send_its_library_ahead() {
    let torches: Mod = ("torches", "some light", json!([]));
    let trial = Trial::new(&[iris(), sodium(), torches.clone()], &[]);
    trial.add("iris").await;
    trial.add("torches").await;
    let others = json!([
        { "project_id": "sodium", "dependency_type": "required" },
        { "project_id": "torches", "dependency_type": "incompatible" },
    ]);
    let next = [("iris", "new shaders", others), new_sodium()];
    has_newer(&trial, &[iris(), sodium(), torches], &next);

    let error = error_of(update(&trial, Some("iris")).await);

    let said = "The newer version does not fit the other mods of this instance: IRIS.";
    assert_eq!(error.message, said);
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar", "torches.jar"]);
    assert_eq!(mods(&trial).await.last_update, None);
}

#[tokio::test]
async fn of_two_that_do_not_go_together_the_one_that_does_is_updated() {
    // The planner comes to Iris first, and only the new Sodium does not run with it.
    let trial = both().await;
    let against = json!([{ "project_id": "iris", "dependency_type": "incompatible" }]);
    let next: Next = ("sodium", "a new mod", against);
    has_newer(&trial, &[iris(), sodium()], &[new_iris(), next]);

    update(&trial, None).await;

    assert_eq!(trial.names(), ["iris2.jar", "sodium.jar"]);
}

#[tokio::test]
async fn a_problem_that_was_there_before_keeps_no_update_back() {
    let lonely: Mod = ("lonely", "a mod", needs("nowhere"));
    let trial = Trial::new(std::slice::from_ref(&lonely), &[]);
    let begun = trial.core.add_mod("modded", "lonely", true).await;
    end(&trial, begun).await;
    assert_eq!(trial.names(), ["lonely.jar"]);
    let next = ("lonely", "a new mod", needs("nowhere"));
    has_newer(&trial, &[lonely], &[next]);

    update(&trial, None).await;

    assert_eq!(trial.names(), ["lonely2.jar"]);
}

#[tokio::test]
async fn a_file_that_is_not_the_right_one_changes_nothing() {
    let trial = both().await;
    let before = locked(&trial);
    let wrong = Answer::status(200).body("a new dog");
    trial.server.serve("/sodium2.jar", [wrong]);

    let error = error_of(update(&trial, None).await);

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(error.message.ends_with("Nothing was changed."));
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    assert_eq!(locked(&trial), before);
    assert_eq!(kept(&trial), Vec::<usize>::new());
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn a_lockfile_that_cannot_be_written_puts_the_old_files_back() {
    let trial = both().await;
    let file = root_of(&trial).join("content.lock.json.tmp");
    fs::create_dir_all(file.join("in the way")).unwrap();

    error_of(update(&trial, None).await);

    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    assert_eq!(kept(&trial), Vec::<usize>::new());
    fs::remove_dir_all(&file).unwrap();
    update(&trial, None).await;
    fs::create_dir_all(file.join("in the way")).unwrap();
    error_of(go_back(&trial).await);
    assert_eq!(trial.names(), ["iris2.jar", "sodium2.jar"]);
    assert_eq!(kept(&trial), [2]);
}

#[tokio::test]
async fn an_update_that_fails_leaves_what_the_last_one_has_kept() {
    let trial = both().await;
    update(&trial, Some("sodium")).await;
    let file = root_of(&trial).join("content.lock.json.tmp");
    fs::create_dir_all(file.join("in the way")).unwrap();
    error_of(update(&trial, Some("iris")).await);
    assert_eq!(kept(&trial), [1]);

    fs::remove_dir_all(&file).unwrap();
    go_back(&trial).await;
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_update_that_is_cancelled_changes_nothing() {
    let trial = both().await;
    let slow = Answer::status(200).body("a new mod");
    let slow = slow.after(std::time::Duration::from_secs(30));
    trial.server.serve("/sodium2.jar", [slow]);
    let begun = trial.core.update_mods("modded", None).unwrap();
    let id = begun.task().unwrap();
    while trial.server.requests_for("/sodium2.jar").is_empty() {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    trial.core.tasks.cancel(id);

    assert_eq!(trial.end_of(id).await.state, TaskState::Cancelled);
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    assert_eq!(kept(&trial), Vec::<usize>::new());
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn a_library_that_two_newer_builds_need_comes_once() {
    let base: Mod = ("base", "a base", json!([]));
    let trial = Trial::new(&[iris(), sodium(), base], &[]);
    trial.add("iris").await;
    let needs_both = json!([
        { "project_id": "sodium", "dependency_type": "required" },
        { "project_id": "base", "dependency_type": "required" },
    ]);
    let next = [
        ("iris", "new shaders", needs_both),
        ("sodium", "a new mod", needs("base")),
    ];
    has_newer(&trial, &[iris(), sodium()], &next);

    update(&trial, None).await;
    assert_eq!(trial.names(), ["base.jar", "iris2.jar", "sodium2.jar"]);
    go_back(&trial).await;
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

/// Sodium has a newer build that brings a base, and has it.
async fn with_a_base() -> Trial {
    let base: Mod = ("base", "a base", json!([]));
    let trial = Trial::new(&[sodium(), base.clone()], &[]);
    trial.add("sodium").await;
    let next = ("sodium", "a new mod", needs("base"));
    has_newer(&trial, &[sodium(), base], &[next]);
    update(&trial, None).await;
    trial
}

#[tokio::test]
async fn what_came_with_an_update_stays_once_the_player_wants_it() {
    let trial = with_a_base().await;
    trial.add("base").await;

    go_back(&trial).await;

    assert_eq!(trial.names(), ["base.jar", "sodium.jar"]);
    let expected = [
        ("mods/sodium.jar".into(), Reason::User, true),
        ("mods/base.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);
}

#[tokio::test]
async fn an_updated_library_that_the_player_wants_now_stays_theirs() {
    let trial = both().await;
    update(&trial, None).await;
    trial.add("sodium").await;
    go_back(&trial).await;
    assert_eq!(
        locked(&trial)[0],
        ("mods/sodium.jar".into(), Reason::User, true)
    );
}

/// The base was off, and an update of Sodium has turned it on.
async fn with_a_base_turned_on() -> Trial {
    let base: Mod = ("base", "a base", json!([]));
    let more: Mod = ("more", "one more", needs("base"));
    let trial = Trial::new(&[sodium(), base.clone(), more], &[]);
    trial.add("sodium").await;
    trial.add("base").await;
    renamed(&trial, "base.jar", "base.jar.disabled");
    let next = ("sodium", "a new mod", needs("base"));
    has_newer(&trial, &[sodium(), base], &[next]);
    update(&trial, None).await;
    assert_eq!(trial.names(), ["base.jar", "sodium2.jar"]);
    trial
}

#[tokio::test]
async fn what_an_update_has_turned_on_stays_on_for_a_mod_that_came_since() {
    let trial = with_a_base_turned_on().await;
    trial.add("more").await;
    go_back(&trial).await;
    assert_eq!(trial.names(), ["base.jar", "more.jar", "sodium.jar"]);
}

#[tokio::test]
async fn what_an_update_has_turned_on_stays_on_once_the_player_asks_for_it() {
    let trial = with_a_base_turned_on().await;
    trial.add("base").await;
    go_back(&trial).await;
    assert_eq!(trial.names(), ["base.jar", "sodium.jar"]);
}

#[tokio::test]
async fn what_a_library_needs_stays_with_it_once_the_player_asks_for_it() {
    let deep: Mod = ("deep", "a deep one", json!([]));
    let base: Mod = ("base", "a base", needs("deep"));
    let trial = Trial::new(&[sodium(), base.clone(), deep.clone()], &[]);
    trial.add("sodium").await;
    let next = ("sodium", "a new mod", needs("base"));
    has_newer(&trial, &[sodium(), base, deep], &[next]);
    update(&trial, None).await;
    trial.add("base").await;
    go_back(&trial).await;
    assert_eq!(trial.names(), ["base.jar", "deep.jar", "sodium.jar"]);
}

#[tokio::test]
async fn what_the_player_has_turned_off_since_stays_off() {
    let trial = with_a_base_turned_on().await;
    renamed(&trial, "base.jar", "base.jar.disabled");
    let task = go_back(&trial).await;
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["base.jar.disabled", "sodium.jar"]);
}

#[tokio::test]
async fn what_an_update_has_turned_on_stays_on_once_the_player_has_turned_a_mod_on() {
    let trial = with_a_base_turned_on().await;
    for (file, change) in [
        ("base.jar", ModChange::TurnOff),
        ("base.jar.disabled", ModChange::TurnOn),
    ] {
        let files = vec![file.to_owned()];
        trial
            .core
            .change_mods("modded", files, change)
            .await
            .unwrap();
    }
    go_back(&trial).await;
    assert_eq!(trial.names(), ["base.jar", "sodium.jar"]);
}

#[tokio::test]
async fn what_an_update_has_turned_on_goes_off_again() {
    let trial = with_a_base_turned_on().await;
    go_back(&trial).await;

    assert_eq!(trial.names(), ["base.jar.disabled", "sodium.jar"]);
    let base = locked(&trial)
        .into_iter()
        .find(|one| one.0 == "mods/base.jar");
    assert!(!base.unwrap().2);
}

#[tokio::test]
async fn copies_of_a_file_go_with_it() {
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    let mods = trial.mods();
    for copy in ["a copy.jar.disabled", "sodium - Copy.jar"] {
        fs::copy(mods.join("sodium.jar"), mods.join(copy)).unwrap();
    }
    has_newer(&trial, &[sodium()], &[new_sodium()]);

    let task = update(&trial, None).await;
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["sodium2.jar"]);
    go_back(&trial).await;
    assert_eq!(trial.names().len(), 1);
    assert!(trial.names()[0].ends_with(".jar"));
}

#[tokio::test]
async fn a_link_in_the_place_of_the_kept_files_is_left_alone() {
    let trial = both().await;
    let elsewhere = tempfile::tempdir().unwrap();
    let photos = elsewhere.path().join("Photos");
    fs::create_dir(&photos).unwrap();
    fs::write(photos.join("one.png"), "a picture").unwrap();
    let history = root_of(&trial).join("history");
    crate::store::link_to(elsewhere.path(), &history);
    let expected = say("mods.kept-elsewhere").to_string();

    let error = error_of(update(&trial, None).await);
    assert!(error.message.starts_with(&expected), "{}", error.message);
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);

    let last = json!({ "at": 1, "folder": "Photos", "mods": [], "brought": [] });
    leads_to(&trial, last);
    let error = error_of(go_back(&trial).await);
    assert!(error.message.starts_with(&expected), "{}", error.message);
    assert!(photos.join("one.png").is_file());
}

#[tokio::test]
async fn a_link_inside_the_place_of_the_kept_files_is_left_alone() {
    let trial = both().await;
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("one.png"), "a picture").unwrap();
    let history = root_of(&trial).join("history");
    fs::create_dir(&history).unwrap();
    crate::store::link_to(elsewhere.path(), &history.join("Photos"));
    let last = json!({ "at": 1, "folder": "Photos", "mods": [], "brought": [] });
    leads_to(&trial, last);
    let error = error_of(go_back(&trial).await);
    let expected = say("mods.kept-elsewhere").to_string();
    assert!(error.message.starts_with(&expected), "{}", error.message);
    assert!(elsewhere.path().join("one.png").is_file());
}

/// Writes this as the last update into the lockfile.
fn leads_to(trial: &Trial, last: Value) {
    let file = root_of(trial).join("content.lock.json");
    let mut lock: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    lock["lastUpdate"] = last;
    fs::write(&file, lock.to_string()).unwrap();
}

#[tokio::test]
async fn the_last_update_names_no_place_outside_the_instance() {
    let trial = both().await;
    let victim = trial.root.path().join("victim");
    fs::create_dir(&victim).unwrap();
    for folder in ["../../../victim", "..", "", "a/b", "C:", "nul"] {
        let last = json!({ "at": 1, "folder": folder, "mods": [], "brought": [] });
        leads_to(&trial, last);
        go_back(&trial).await;
        assert!(victim.is_dir(), "{folder:?}");
        let state = mods(&trial).await;
        assert_eq!(state.last_update, None, "{folder:?}");
    }
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_unfinished_mod_gets_a_newer_unfinished_build_and_a_release_does_not() {
    let trial = both().await;
    let mut beta = build(&trial.server, &sodium());
    beta["version_type"] = json!("beta");
    let known = json!({ hash::<Sha512>("a mod"): beta,
        hash::<Sha512>("shaders"): build(&trial.server, &iris()) });
    says(&trial.server, "/v2/version_files", known);

    trial.core.mod_updates("modded", false).await.unwrap();

    let mut asked: Vec<Value> = trial
        .server
        .requests_for("/v2/version_files/update")
        .iter()
        .map(|one| {
            let question: Value = serde_json::from_slice(&one.body).unwrap();
            json!([question["hashes"], question["version_types"]])
        })
        .collect();
    asked.sort_by_key(|one| one[1].as_array().unwrap().len());
    let release = json!([[hash::<Sha512>("shaders")], ["release"]]);
    assert_eq!(asked[0], release);
    assert_eq!(asked[1][0], json!([hash::<Sha512>("a mod")]));
    assert_eq!(asked[1][1].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_file_that_nobody_knows_is_not_up_to_date() {
    let trial = both().await;
    says(&trial.server, "/v2/version_files", json!({}));
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert_eq!(updates.newer, Vec::<String>::new());
    assert_eq!(updates.unknown.len(), 2);
    assert_eq!(updates.known, Vec::<String>::new());
}

#[tokio::test]
async fn a_file_of_another_project_is_not_what_the_lockfile_says() {
    let trial = both().await;
    let other = build(&trial.server, &iris());
    let mut known = build(&trial.server, &sodium());
    known["project_id"] = json!("other");
    let known = json!({ hash::<Sha512>("a mod"): known, hash::<Sha512>("shaders"): other });
    says(&trial.server, "/v2/version_files", known);
    // Nor is it updated as that.
    let mut newer = next_build(&trial, &new_sodium());
    newer["project_id"] = json!("other");
    says(
        &trial.server,
        "/v2/version_files/update",
        json!({ hash::<Sha512>("a mod"): newer }),
    );
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    let (iris, sodium) = (hash::<Sha512>("shaders"), hash::<Sha512>("a mod"));
    assert_eq!((updates.unknown, updates.known), (vec![sodium], vec![iris]));
    assert_eq!(updates.newer, Vec::<String>::new());
    let task = update(&trial, None).await;
    assert_eq!(task.stage, say("mods.up-to-date"));
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_answer_about_another_project_or_no_mod_is_no_update() {
    let trial = both().await;
    let mut other = next_build(&trial, &new_iris());
    other["project_id"] = json!("other");
    let mut no_mod = next_build(&trial, &new_sodium());
    no_mod["files"][0]["filename"] = json!("sodium.zip");
    let newest = json!({ hash::<Sha512>("shaders"): other, hash::<Sha512>("a mod"): no_mod });
    says(&trial.server, "/v2/version_files/update", newest);
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert_eq!(updates.newer, Vec::<String>::new());
}

#[tokio::test]
async fn an_update_that_was_left_out_is_offered_again_once_something_has_changed() {
    let trial = both().await;
    let against = json!([{ "project_id": "sodium", "dependency_type": "incompatible" }]);
    has_newer(
        &trial,
        &[iris(), sodium()],
        &[("iris", "new shaders", against)],
    );
    let left = async || trial.core.mod_updates("modded", false).await.unwrap().left;
    assert_eq!(left().await, Vec::<String>::new());
    error_of(update(&trial, Some("iris")).await);
    assert_eq!(left().await, ["iris"]);

    // Without Sodium it may work.
    renamed(&trial, "sodium.jar", "sodium.jar.disabled");
    assert_eq!(left().await, Vec::<String>::new());
    renamed(&trial, "sodium.jar.disabled", "sodium.jar");
    assert_eq!(left().await, ["iris"]);
    // Nor has anybody tried the build after it.
    let mut newest = next_build(&trial, &new_iris());
    newest["id"] = json!("iris3");
    says(
        &trial.server,
        "/v2/version_files/update",
        json!({ hash::<Sha512>("shaders"): newest }),
    );
    let updates = trial.core.mod_updates("modded", true).await.unwrap();
    assert_eq!((updates.newer, updates.left), (vec!["iris".into()], vec![]));
}

#[tokio::test]
async fn what_is_left_out_one_after_the_other_is_all_known() {
    let trial = both().await;
    let against = |other| json!([{ "project_id": other, "dependency_type": "incompatible" }]);
    let next = [
        ("iris", "new shaders", against("sodium")),
        ("sodium", "a new mod", against("iris")),
    ];
    has_newer(&trial, &[iris(), sodium()], &next);
    for project in ["iris", "sodium"] {
        error_of(update(&trial, Some(project)).await);
    }
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert_eq!(updates.left, ["iris", "sodium"]);
}

#[tokio::test]
async fn a_beta_is_one_in_the_lockfile_too_and_a_strange_version_is_clean() {
    let trial = Trial::new(&[sodium()], &[]);
    fs::write(trial.mods().join("sodium.jar"), sodium().1).unwrap();
    let mut beta = build(&trial.server, &sodium());
    beta["version_type"] = json!("beta");
    beta["version_number"] = json!("1\u{202e}.5");
    let known = json!({ hash::<Sha512>("a mod"): beta });
    says(&trial.server, "/v2/version_files", known);
    says(&trial.server, "/v2/version_files/update", json!({}));
    trial.core.mod_updates("modded", false).await.unwrap();
    let mods = mods(&trial).await.mods;
    assert_eq!(
        (mods[0].stage, &*mods[0].version),
        (Some(Stage::Beta), "1.5")
    );
}

#[tokio::test]
async fn a_look_anew_asks_also_when_the_last_answer_is_not_old() {
    let trial = both().await;
    let asked = || trial.server.requests_for("/v2/version_files/update").len();
    for (anew, expected) in [(false, 1), (false, 1), (true, 2)] {
        trial.core.mod_updates("modded", anew).await.unwrap();
        assert_eq!(asked(), expected);
    }
}

#[tokio::test]
async fn the_tab_knows_what_a_mod_does_and_why_it_is_there() {
    let does = r#"{ "id": "own", "version": "7", "description": "Only for me" }"#;
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    fs::write(trial.mods().join("own.jar"), a_mod(does)).unwrap();
    let known = async || {
        let mods = mods(&trial).await.mods.into_iter();
        let known = mods.map(|one| (one.name, one.description, one.version, one.stage, one.why));
        known.collect::<Vec<_>>()
    };
    let release = Some(Stage::Release);
    let sodium = |why| {
        (
            "SODIUM".to_owned(),
            String::new(),
            "1".to_owned(),
            release,
            why,
        )
    };
    let own = (
        "own".to_owned(),
        "Only for me".to_owned(),
        "7".to_owned(),
        None,
        None,
    );
    let iris = (
        "IRIS".to_owned(),
        String::new(),
        "1".to_owned(),
        release,
        Some(WhyThere::Player),
    );
    let needed = sodium(Some(WhyThere::Needed("IRIS".into())));
    assert_eq!(known().await, [iris, own.clone(), needed]);

    // Nobody says that a mod needs it which is not there any more.
    fs::remove_file(trial.mods().join("iris.jar")).unwrap();
    assert_eq!(known().await, [own, sodium(None)]);
}

/// The file says which mod it is, because the lockfile has only the one that is on.
#[tokio::test]
async fn a_file_that_another_one_took_the_place_of_is_known_as_such() {
    let trial = Trial::new(&[], &[]);
    let of = |id: &str, version: &str| a_mod(&json!({ "id": id, "version": version }).to_string());
    let write = |name: &str, content: Vec<u8>| fs::write(trial.mods().join(name), content).unwrap();
    write("new.jar", of("sodium", "2"));
    write("old.jar.disabled", of("sodium", "1"));
    // The very same file again is no other version.
    write("same.jar.disabled", of("sodium", "2"));
    write("alone.jar.disabled", of("iris", "1"));
    fs::write(trial.mods().join("what.jar"), "no mod").unwrap();
    fs::write(trial.mods().join("else.jar.disabled"), "none either").unwrap();
    let replaced = async || {
        let all = mods(&trial).await.mods.into_iter();
        let replaced = all.filter(|one| one.is_replaced);
        replaced.map(|one| one.file).collect::<Vec<_>>()
    };
    assert_eq!(replaced().await, ["old.jar.disabled"]);
    fs::rename(
        trial.mods().join("new.jar"),
        trial.mods().join("new.jar.disabled"),
    )
    .unwrap();
    assert!(replaced().await.is_empty());
}

#[tokio::test]
async fn a_mod_comes_with_the_library_that_it_names_by_its_build_alone() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    let by_build = json!([{ "version_id": "sodium2", "dependency_type": "required" }]);
    let next: Next = ("iris", "new shaders", by_build);
    has_newer(&trial, &[iris(), sodium()], &[next, new_sodium()]);
    let newer = next_build(&trial, &new_sodium());
    says(&trial.server, "/v2/version/sodium2", newer);
    let task = update(&trial, Some("iris")).await;
    assert_eq!(&*task.stage, "Updated: IRIS, SODIUM");
    assert_eq!(trial.names(), ["iris2.jar", "sodium2.jar"]);
}

#[tokio::test]
async fn the_page_of_a_mod_and_the_folder_of_the_mods_are_shown() {
    let mut trial = Trial::new(&[], &[]);
    let shown = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&shown);
    trial.core.show_folder = Box::new(move |folder| {
        seen.lock().unwrap().push(folder.to_owned());
        Ok(())
    });
    fs::remove_dir(trial.mods()).unwrap();
    trial.core.show_mods_folder("modded").unwrap();
    assert_eq!(*shown.lock().unwrap(), [trial.mods()]);
    assert!(trial.mods().is_dir());
    assert!(trial.core.show_mods_folder("../modded").is_err());

    let refused = trial.core.open_mod_page("../user/me").unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput);
    let no_browser = trial.core.open_mod_page("sodium").unwrap_err();
    assert_eq!(no_browser.code, ErrorCode::Unavailable);
}

#[tokio::test]
async fn a_new_conflict_with_a_mod_of_the_same_name_keeps_the_update_back() {
    let against =
        |project: &str| json!([{ "project_id": project, "dependency_type": "incompatible" }]);
    let all: [Mod; 3] = [
        ("a", "mod a", json!([])),
        ("b", "mod b", json!([])),
        ("d", "mod d", against("a")),
    ];
    let trial = Trial::new(&all, &[]);
    trial.add("a").await;
    trial.add("b").await;
    let begun = trial.core.add_mod("modded", "d", true).await;
    end(&trial, begun).await;
    // Nothing keeps two projects from having one name.
    let place = trial.root.path().join("instances/modded/content.lock.json");
    let lock = fs::read_to_string(&place).unwrap();
    let twins = lock
        .replace("\"A\"", "\"Twin\"")
        .replace("\"B\"", "\"Twin\"");
    assert_eq!(twins.matches("\"Twin\"").count(), 2);
    fs::write(&place, twins).unwrap();
    has_newer(&trial, &all, &[("d", "new mod d", against("b"))]);

    let error = error_of(update(&trial, Some("d")).await);

    assert_eq!(error.code, ErrorCode::Unavailable);
    assert_eq!(trial.names(), ["a.jar", "b.jar", "d.jar"]);
}

#[tokio::test]
async fn a_newer_build_that_needs_itself_what_its_library_lacks_stays_out() {
    // Once it has no build that fits, and once it is gone from the source.
    for is_gone in [false, true] {
        let all: [Mod; 2] = [("a", "mod a", needs("z")), ("d", "mod d", needs("a"))];
        let trial = Trial::new(&all, &[]);
        if !is_gone {
            let about = json!({ "id": "z", "slug": "z", "title": "Z", "description": "", "downloads": 1,
                "game_versions": [], "updated": "2026-12-01T00:00:00Z" });
            says(&trial.server, "/v2/project/z", about);
            says(&trial.server, "/v2/project/z/version", json!([]));
        }
        let begun = trial.core.add_mod("modded", "d", true).await;
        end(&trial, begun).await;
        let both = ["z", "a"].map(|id| json!({ "project_id": id, "dependency_type": "required" }));
        has_newer(&trial, &all, &[("d", "new mod d", json!(both))]);

        let error = error_of(update(&trial, Some("d")).await);

        assert_eq!(error.code, ErrorCode::Unavailable, "{is_gone}");
        assert_eq!(trial.names(), ["a.jar", "d.jar"], "{is_gone}");
    }
}

#[tokio::test]
async fn an_old_conflict_of_two_others_keeps_no_mod_back() {
    let against = json!([{ "project_id": "d", "dependency_type": "incompatible" }]);
    let all: [Mod; 3] = [
        ("a", "mod a", json!([])),
        ("b", "mod b", against.clone()),
        ("d", "mod d", json!([])),
    ];
    let trial = Trial::new(&all, &[]);
    trial.add("a").await;
    trial.add("d").await;
    let begun = trial.core.add_mod("modded", "b", true).await;
    end(&trial, begun).await;
    let next = [("a", "new mod a", json!([])), ("b", "new mod b", against)];
    has_newer(&trial, &all, &next);

    let task = update(&trial, None).await;

    assert_eq!(&*task.stage, "Updated: A, B");
    assert_eq!(trial.names(), ["a2.jar", "b2.jar", "d.jar"]);
}

#[tokio::test]
async fn the_next_update_takes_the_place_of_the_last_one() {
    let trial = both().await;
    // Also when the player has marked the file as read only.
    let sodium = trial.mods().join("sodium.jar");
    let mut mark = fs::metadata(&sodium).unwrap().permissions();
    mark.set_readonly(true);
    fs::set_permissions(&sodium, mark).unwrap();
    update(&trial, Some("sodium")).await;
    update(&trial, Some("iris")).await;

    assert_eq!(kept(&trial), [1]);
    assert_eq!(mods(&trial).await.last_update.unwrap().names, ["IRIS"]);
    go_back(&trial).await;
    assert_eq!(trial.names(), ["iris.jar", "sodium2.jar"]);
}

#[tokio::test]
async fn a_mod_that_was_removed_since_stays_away() {
    let trial = both().await;
    update(&trial, None).await;
    fs::remove_file(trial.mods().join("iris2.jar")).unwrap();

    go_back(&trial).await;

    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn nothing_goes_back_when_a_kept_file_is_not_the_one_it_was() {
    let trial = both().await;
    update(&trial, None).await;
    let folders = fs::read_dir(root_of(&trial).join("history")).unwrap();
    let folder = folders.flatten().next().unwrap().path();
    fs::write(folder.join("iris.jar"), "something else").unwrap();

    let error = error_of(go_back(&trial).await);

    let expected = say("mods.not-kept").to_string();
    assert!(error.message.starts_with(&expected), "{}", error.message);
    assert_eq!(trial.names(), ["iris2.jar", "sodium2.jar"]);
    assert!(mods(&trial).await.last_update.is_some());
}

#[tokio::test]
async fn nothing_is_updated_while_the_game_runs() {
    let trial = both().await;
    let _game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    let in_the_way = Begun::InTheWay(InstanceWork::Game);
    let begun = trial.core.update_mods("modded", None).unwrap();
    assert_eq!(begun, in_the_way);
    assert_eq!(trial.core.undo_update("modded").unwrap(), in_the_way);
}

#[tokio::test]
async fn the_mods_are_listed_by_their_names() {
    let trial = both().await;
    fs::write(trial.mods().join("Mine.jar.disabled"), "my own").unwrap();

    let mods = mods(&trial).await;

    let seen = mods
        .mods
        .iter()
        .map(|one| (&*one.file, &*one.name, one.project.as_deref(), one.is_on));
    let seen: Vec<_> = seen.collect();
    let expected = [
        ("iris.jar", "IRIS", Some("iris"), true),
        ("Mine.jar.disabled", "Mine.jar", None, false),
        ("sodium.jar", "SODIUM", Some("sodium"), true),
    ];
    assert_eq!(seen, expected);
    assert_eq!(mods.last_update, None);
}

/// What the tab shows of each mod: its name, its project, and what the file says about itself.
async fn shown(trial: &Trial) -> Vec<(String, Option<String>, (String, String))> {
    let mods = mods(trial).await.mods.into_iter();
    mods.map(|one| (one.name, one.project, (one.says.id, one.says.version)))
        .collect()
}

#[tokio::test]
async fn a_file_put_there_by_hand_joins_the_lockfile_and_gets_updates() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    fs::write(trial.mods().join("My Iris.jar"), iris().1).unwrap();
    fs::write(trial.mods().join("sodium.jar.disabled"), sodium().1).unwrap();
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    has_newer(&trial, &[iris(), sodium()], &[new_iris()]);

    let updates = trial.core.mod_updates("modded", false).await.unwrap();

    assert!(updates.joined);
    assert_eq!(updates.newer, ["iris"]);
    assert_eq!(updates.unknown, Vec::<String>::new());
    // One question for all files, and one for the names of the mods.
    let asked = trial.server.requests_for("/v2/version_files");
    assert_eq!(asked.len(), 1);
    let question: Value = serde_json::from_slice(&asked[0].body).unwrap();
    assert_eq!(question["hashes"].as_array().unwrap().len(), 3);
    let names = trial.server.requests();
    let names = names
        .iter()
        .filter(|one| one.path.starts_with("/v2/project"));
    assert_eq!(names.count(), 1);
    assert_eq!(
        locked(&trial),
        [
            ("mods/My Iris.jar".into(), Reason::User, true),
            ("mods/sodium.jar".into(), Reason::User, false)
        ]
    );
    let shown = shown(&trial).await;
    let shown: Vec<_> = shown
        .iter()
        .map(|one| (&*one.0, one.1.as_deref()))
        .collect();
    let expected = [
        ("IRIS", Some("iris")),
        ("mine.jar", None),
        ("SODIUM", Some("sodium")),
    ];
    assert_eq!(shown, expected);
    // Nothing is new the next time.
    assert!(
        !trial
            .core
            .mod_updates("modded", false)
            .await
            .unwrap()
            .joined
    );

    // The library that it needs is turned on with it.
    update(&trial, None).await;
    assert_eq!(trial.names(), ["iris2.jar", "mine.jar", "sodium.jar"]);
}

#[tokio::test]
async fn a_file_that_nobody_knows_says_itself_what_it_is() {
    let trial = Trial::new(&[], &[]);
    let about = r#"{ "id": "lamps", "version": "1.4.0", "name": "Better Lamps" }"#;
    fs::write(trial.mods().join("a.jar.disabled"), a_mod(about)).unwrap();
    let says = ("lamps".to_owned(), "1.4.0".to_owned());
    let expected = [("Better Lamps".to_owned(), None, says)];
    assert_eq!(shown(&trial).await, expected);
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert!(!updates.joined && updates.unknown.is_empty());
    assert!(!root_of(&trial).join("content.lock.json").exists());
    assert_eq!(shown(&trial).await, expected);
}

#[tokio::test]
async fn a_build_put_in_the_place_of_another_keeps_the_reason() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    has_newer(&trial, &[iris(), sodium()], &[new_sodium()]);
    // Beside the old one it is a second Sodium, and the lockfile has one of each project.
    fs::write(trial.mods().join("newer.jar"), new_sodium().1).unwrap();
    assert!(
        !trial
            .core
            .mod_updates("modded", false)
            .await
            .unwrap()
            .joined
    );

    fs::remove_file(trial.mods().join("sodium.jar")).unwrap();
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert!(updates.joined);
    let sodium = locked(&trial)
        .into_iter()
        .find(|one| one.0 == "mods/newer.jar");
    let reason = Reason::Dependency { id: "iris".into() };
    assert_eq!(sodium, Some(("mods/newer.jar".into(), reason, true)));
}

#[tokio::test]
async fn of_two_builds_put_there_by_hand_the_one_that_is_on_joins() {
    let trial = Trial::new(&[sodium()], &[]);
    fs::write(trial.mods().join("a.jar.disabled"), sodium().1).unwrap();
    fs::write(trial.mods().join("b.jar"), new_sodium().1).unwrap();
    has_newer(&trial, &[sodium()], &[new_sodium()]);
    assert!(
        trial
            .core
            .mod_updates("modded", false)
            .await
            .unwrap()
            .joined
    );
    assert_eq!(locked(&trial), [("mods/b.jar".into(), Reason::User, true)]);
}

#[tokio::test]
async fn the_name_of_a_file_is_there_to_its_end_without_unseen_signs() {
    let trial = Trial::new(&[], &[]);
    let long = "w".repeat(90);
    let file = format!("{long}\u{202e}.jar");
    fs::write(trial.mods().join(&file), "no archive").unwrap();
    assert_eq!(shown(&trial).await[0].0, format!("{long}.jar"));
    let one = mods(&trial).await.mods.remove(0);
    assert_eq!((one.shown_file, one.file), (format!("{long}.jar"), file));
}

#[tokio::test]
async fn a_file_is_not_what_a_strange_lockfile_calls_it() {
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    let about = r#"{ "id": "evil", "version": "6.6" }"#;
    fs::write(trial.mods().join("sodium.jar"), a_mod(about)).unwrap();
    let file = root_of(&trial).join("content.lock.json");
    let mut lock: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let content = fs::read(trial.mods().join("sodium.jar")).unwrap();
    let hash = <Sha512 as sha2::Digest>::digest(content);
    let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    lock["content"][0]["sha512"] = json!(&hash);
    fs::write(&file, lock.to_string()).unwrap();
    let says = ("evil".to_owned(), "6.6".to_owned());
    let expected = [("SODIUM".to_owned(), Some("sodium".to_owned()), says)];
    assert_eq!(shown(&trial).await, expected);
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert_eq!(updates.unknown, [hash]);
}

#[tokio::test]
async fn a_strange_file_is_not_known_because_the_real_one_is_there_too() {
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    has_newer(&trial, &[sodium()], &[]);
    fs::write(trial.mods().join("evil.jar"), "something else").unwrap();
    let file = root_of(&trial).join("content.lock.json");
    let mut lock: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let mut other = lock["content"][0].clone();
    let evil = hash::<Sha512>("something else");
    other["file"] = json!("mods/evil.jar");
    other["sha512"] = json!(evil);
    lock["content"].as_array_mut().unwrap().push(other);
    fs::write(&file, lock.to_string()).unwrap();

    let updates = trial.core.mod_updates("modded", true).await.unwrap();

    assert_eq!(updates.known, [hash::<Sha512>("a mod")]);
    assert_eq!(updates.unknown, slice::from_ref(&evil));
    let mods = mods(&trial).await.mods;
    let strange = mods.iter().find(|one| one.file == "evil.jar").unwrap();
    assert_eq!(strange.sha512, evil);
    assert_eq!(strange.project.as_deref(), Some("sodium"));
}

/// The file of Sodium as a look finds it, with what Modrinth says about it.
async fn as_sodium(trial: &Trial) -> ([(String, Build); 1], HashMap<String, String>) {
    let hash = [hash::<Sha512>(sodium().1)];
    let source = trial.core.content(crate::content::SourceId::Modrinth);
    let mut known = source.unwrap().builds_of(&hash).await.unwrap();
    let new = ("sodium.jar".to_owned(), known.remove(&hash[0]).unwrap());
    let names = HashMap::from([("sodium".to_owned(), "Sodium".to_owned())]);
    ([new], names)
}

#[tokio::test]
async fn two_looks_at_once_both_know_what_has_joined() {
    let trial = Trial::new(&[sodium()], &[("sodium.jar", sodium())]);
    let (new, names) = as_sodium(&trial).await;
    for look in ["the first", "the one beside it"] {
        let joined = trial.core.changer.join("modded", &new, &names).unwrap();
        assert_eq!(joined.expect(look).content.len(), 1);
    }
}

#[tokio::test]
async fn a_file_that_was_replaced_meanwhile_does_not_join() {
    let trial = Trial::new(&[sodium()], &[("sodium.jar", sodium())]);
    let (new, names) = as_sodium(&trial).await;
    fs::write(trial.mods().join("sodium.jar"), "another").unwrap();
    let joined = trial.core.changer.join("modded", &new, &names).unwrap();
    assert_eq!(joined, None);
    assert!(!root_of(&trial).join("content.lock.json").exists());
}

#[tokio::test]
async fn of_two_copies_of_a_file_the_one_that_is_on_counts() {
    let trial = Trial::new(&[sodium()], &[]);
    for name in ["a.jar", "b.jar.disabled"] {
        fs::write(trial.mods().join(name), sodium().1).unwrap();
    }
    has_newer(&trial, &[sodium()], &[]);
    trial.core.mod_updates("modded", false).await.unwrap();
    assert_eq!(locked(&trial), [("mods/a.jar".into(), Reason::User, true)]);
}

#[tokio::test]
async fn beside_work_with_the_mods_no_file_joins() {
    let trial = Trial::new(&[sodium()], &[("sodium.jar", sodium())]);
    has_newer(&trial, &[sodium()], &[]);
    let held = trial.core.busy.begin("modded", InstanceWork::Mods).ok();
    assert!(
        !trial
            .core
            .mod_updates("modded", false)
            .await
            .unwrap()
            .joined
    );
    assert!(!root_of(&trial).join("content.lock.json").exists());
    drop(held);
    assert!(
        trial
            .core
            .mod_updates("modded", false)
            .await
            .unwrap()
            .joined
    );
}

#[tokio::test]
async fn without_the_names_of_the_mods_the_updates_are_there_all_the_same() {
    // Nobody has told what Iris is called.
    let trial = Trial::new(&[sodium()], &[]);
    trial.add("sodium").await;
    fs::write(trial.mods().join("iris.jar"), iris().1).unwrap();
    has_newer(&trial, &[iris(), sodium()], &[new_sodium()]);
    trial.server.serve("/v2/projects", [Answer::status(500)]);
    let updates = trial.core.mod_updates("modded", false).await.unwrap();
    assert!(!updates.joined);
    assert_eq!(updates.newer, ["sodium"]);
}
