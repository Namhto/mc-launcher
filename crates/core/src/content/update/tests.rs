use std::fs;

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::Sha512;

use super::super::add::tests::{
    Mod, Trial, build, error_of, hash, iris, locked, needed_by, needs, renamed, root_of, says,
    sodium,
};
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

    let updates = trial.core.mod_updates("modded").await.unwrap();

    assert_eq!(updates, ["iris", "sodium"]);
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

    let updates = trial.core.mod_updates("modded").await.unwrap();

    assert_eq!(updates, Vec::<String>::new());
    let task = update(&trial, None).await;
    assert_eq!(&*task.stage, "Every mod is up to date");
    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn all_are_updated_and_the_player_can_go_back() {
    let trial = both().await;
    renamed(&trial, "sodium.jar", "sodium.jar.disabled");
    let before = locked(&trial);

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
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
    assert_eq!(fs::read(trial.mods().join("iris.jar")).unwrap(), b"shaders");
    assert_eq!(locked(&trial), before);
    assert_eq!(kept(&trial), Vec::<usize>::new());
    assert!(trial.is_nothing_aside());
    assert_eq!(mods(&trial).await.last_update, None);
    let again = go_back(&trial).await;
    assert_eq!(&*again.stage, "There is no update to go back from");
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

    let said = "Updated: SODIUM. Left as they were, because their newer build does not fit the other mods: IRIS";
    assert_eq!(&*task.stage, said);
    assert_eq!(trial.names(), ["iris.jar", "sodium2.jar"]);

    let error = error_of(update(&trial, Some("iris")).await);
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(error.message.contains("IRIS"), "{}", error.message);
    assert_eq!(trial.names(), ["iris.jar", "sodium2.jar"]);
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
