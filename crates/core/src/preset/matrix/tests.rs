use std::fs;

use serde_json::{Value, json};

use super::*;
use crate::content::add::tests::{Trial, build, says};
use crate::error::ErrorCode;

/// The versions of the instances, the newest first.
const GAMES: [&str; 2] = ["26.4.1", "1.20.1"];

/// A core with an instance for each version, and the list of the versions in its cache.
fn trial() -> Trial {
    let trial = Trial::new(&[], &[]);
    let root = trial.root.path();
    for (id, game) in [("old", "1.20.1"), ("same", "1.20.1")] {
        let folder = root.join("instances").join(id);
        fs::create_dir_all(&folder).unwrap();
        let kept =
            json!({ "schema": 1, "name": id, "game": { "version": game, "type": "release" } });
        fs::write(folder.join("instance.json"), kept.to_string()).unwrap();
    }
    let version = |id| json!({ "id": id, "kind": "release", "released": 1, "url": "", "sha1": "" });
    let list = json!({ "schema": 1, "etag": null, "updated": 1, "latest": "26.4.1",
        "versions": GAMES.map(version) });
    fs::create_dir_all(root.join("cache")).unwrap();
    fs::write(root.join(crate::meta::versions::FILE), list.to_string()).unwrap();
    trial
}

/// Modrinth has these builds of a project: the ID, how finished it is, and the versions of the game.
fn has(trial: &Trial, project: &'static str, builds: &[(&str, &str, &[&str])]) {
    let builds = builds.iter().enumerate().map(|(at, (id, stage, games))| {
        let mut one = build(&trial.server, &(project, "content", json!([])));
        one["id"] = json!(id);
        // A sign that nobody sees is not shown.
        one["version_number"] = json!(format!("v \u{202e}{id}"));
        one["version_type"] = json!(stage);
        one["game_versions"] = json!(games);
        // The first is the newest.
        one["date_published"] = json!(format!("2026-12-{:02}T00:00:00Z", 28 - at));
        one
    });
    let builds: Vec<Value> = builds.collect();
    let path = format!("/v2/project/{project}/version");
    says(&trial.server, &path, json!(builds));
}

fn preset(trial: &Trial, entries: Value) {
    preset_with(trial, "release", entries);
}

fn preset_with(trial: &Trial, builds: &str, entries: Value) {
    let folder = trial.root.path().join("presets");
    fs::create_dir_all(&folder).unwrap();
    let kept = json!({ "schema": 1, "name": "Mine", "loader": "fabric", "builds": builds,
        "entries": entries });
    fs::write(folder.join("mine.json"), kept.to_string()).unwrap();
}

fn entry(project: &str) -> Value {
    json!({ "source": "modrinth", "project": project })
}

async fn known(trial: &Trial) -> PresetGames {
    trial.core.preset_games("mine", false).await.unwrap()
}

async fn asked(trial: &Trial) -> PresetGames {
    trial.core.preset_games("mine", true).await.unwrap()
}

/// How often Modrinth was asked about a project.
fn questions(trial: &Trial, project: &str) -> usize {
    let path = format!("/v2/project/{project}/version");
    trial.server.requests_for(&path).len()
}

fn ready(version: &str) -> Cell {
    Cell::Ready {
        version: format!("v {version}"),
        stage: Stage::Release,
    }
}

fn beta(version: &str) -> Cell {
    Cell::Unfinished {
        version: format!("v {version}"),
        stage: Stage::Beta,
    }
}

fn cells(games: &PresetGames) -> Vec<Vec<Cell>> {
    games.entries.iter().map(|one| one.cells.clone()).collect()
}

fn counts(games: &PresetGames) -> Vec<(&str, Option<u32>)> {
    let games = games.games.iter();
    games.map(|game| (game.id.as_str(), game.ready)).collect()
}

/// Changes what the cache says about a project.
fn change(trial: &Trial, project: &str, change: impl Fn(&mut Value)) {
    let file = trial.root.path().join(FILE);
    let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    change(&mut kept["projects"][project]);
    fs::write(file, kept.to_string()).unwrap();
}

#[tokio::test]
async fn each_mod_says_for_which_versions_of_the_instances_it_has_a_build() {
    let trial = trial();
    has(
        &trial,
        "both",
        &[
            ("b2", "release", &["26.4.1", "26.4"]),
            ("b1", "release", &["1.20.1"]),
        ],
    );
    has(
        &trial,
        "early",
        &[("e2", "beta", &["26.4.1"]), ("e1", "release", &["1.20.1"])],
    );
    has(
        &trial,
        "late",
        &[
            ("l3", "beta", &["1.20.1"]),
            ("l2", "release", &["1.20.1"]),
            ("l1", "release", &["1.20.1"]),
        ],
    );
    let mut pack = entry("pack");
    pack["kind"] = json!("datapack");
    preset(
        &trial,
        json!([
            entry("both"),
            entry("early"),
            entry("late"),
            entry("gone"),
            pack
        ]),
    );

    let games = asked(&trial).await;

    assert_eq!(games.problem, None);
    let expected = [
        vec![ready("b2"), ready("b1")],
        vec![beta("e2"), ready("e1")],
        // A finished build comes before a newer one that is not.
        vec![Cell::Missing, ready("l2")],
        vec![Cell::Gone, Cell::Gone],
        vec![Cell::NotAMod, Cell::NotAMod],
    ];
    assert_eq!(cells(&games), expected);
    assert_eq!(counts(&games), [("26.4.1", Some(1)), ("1.20.1", Some(3))]);
    assert_eq!(games.mods, 4);
    // One question for all of the versions, and none about what is no mod.
    assert_eq!(
        [questions(&trial, "both"), questions(&trial, "pack")],
        [1, 0]
    );
}

#[tokio::test]
async fn a_build_that_would_come_without_a_question_counts() {
    let trial = trial();
    has(
        &trial,
        "early",
        &[("e2", "beta", &["26.4.1"]), ("e1", "alpha", &["26.4.1"])],
    );
    let as_beta = Cell::Ready {
        version: "v e2".into(),
        stage: Stage::Beta,
    };
    preset_with(&trial, "beta", json!([entry("early")]));
    assert_eq!(cells(&asked(&trial).await)[0][0], as_beta);

    let mut named = entry("early");
    named["version"] = json!("e1");
    preset(&trial, json!([named]));
    let games = known(&trial).await;
    let as_alpha = Cell::Ready {
        version: "v e1".into(),
        stage: Stage::Alpha,
    };
    assert_eq!(cells(&games), [[as_alpha, Cell::Missing]]);
    assert_eq!(counts(&games), [("26.4.1", Some(1)), ("1.20.1", Some(0))]);
}

#[tokio::test]
async fn what_was_known_is_there_at_once_and_is_asked_again_when_it_is_old() {
    let trial = trial();
    has(&trial, "one", &[("o1", "release", &["1.20.1"])]);
    has(&trial, "two", &[("t1", "release", &["1.20.1"])]);
    preset(&trial, json!([entry("one"), entry("two")]));

    let games = known(&trial).await;
    assert_eq!(cells(&games), vec![vec![Cell::NotKnown; 2]; 2]);
    assert_eq!(counts(&games), [("26.4.1", None), ("1.20.1", None)]);
    assert_eq!((questions(&trial, "one"), &games.problem), (0, &None));

    let first = asked(&trial).await;
    assert_eq!(asked(&trial).await, first);
    assert_eq!(known(&trial).await, first);
    assert_eq!(questions(&trial, "one"), 1);

    has(&trial, "one", &[("o2", "release", &["26.4.1", "1.20.1"])]);
    trial
        .core
        .content(crate::content::SourceId::Modrinth)
        .unwrap()
        .forget();
    // An hour later, or by a clock that was set back.
    for updated in [now() - FRESH, now() + 60] {
        let before = questions(&trial, "one");
        change(&trial, "one", |told| told["updated"] = json!(updated));
        assert_eq!(cells(&known(&trial).await)[0][1], ready("o1"));
        assert_eq!(cells(&asked(&trial).await)[0], [ready("o2"), ready("o2")]);
        assert_eq!(questions(&trial, "one"), before + 1);
        change(&trial, "one", |told| {
            told["builds"][0]["version"] = json!("v o1");
        });
        trial
            .core
            .content(crate::content::SourceId::Modrinth)
            .unwrap()
            .forget();
    }
    assert_eq!(questions(&trial, "two"), 1);
}

#[tokio::test]
async fn a_version_that_the_player_has_since_then_is_asked_for() {
    let trial = trial();
    has(&trial, "one", &[("o1", "release", &["26.4.1", "1.20.1"])]);
    preset(&trial, json!([entry("one")]));
    asked(&trial).await;
    let file = trial.root.path().join("instances/same/instance.json");
    let kept = fs::read_to_string(&file).unwrap();
    fs::write(&file, kept.replace("1.20.1", "2.0-mine")).unwrap();

    let games = known(&trial).await;
    // The list of Mojang does not have it, so it is the last one.
    let expected = [("26.4.1", Some(1)), ("1.20.1", Some(1)), ("2.0-mine", None)];
    assert_eq!(counts(&games), expected);

    assert_eq!(counts(&asked(&trial).await)[2], ("2.0-mine", Some(0)));
    assert_eq!(questions(&trial, "one"), 2);
}

#[tokio::test]
async fn a_mod_without_an_answer_takes_nothing_from_the_others() {
    let trial = trial();
    has(&trial, "one", &[("o1", "release", &["26.4.1"])]);
    let broken = [mc_launcher_test_server::Answer::status(500)];
    trial.server.serve("/v2/project/two/version", broken);
    preset(&trial, json!([entry("one"), entry("two")]));

    let games = asked(&trial).await;

    assert!(games.problem.is_some());
    let expected = [vec![ready("o1"), Cell::Missing], vec![Cell::NotKnown; 2]];
    assert_eq!(cells(&games), expected);
    assert_eq!(counts(&games), [("26.4.1", None), ("1.20.1", None)]);

    // An old answer stays as well when there is no new one.
    has(&trial, "two", &[("t1", "release", &["26.4.1"])]);
    assert_eq!(counts(&asked(&trial).await)[0], ("26.4.1", Some(2)));
    change(&trial, "two", |told| told["updated"] = json!(1));
    trial
        .core
        .content(crate::content::SourceId::Modrinth)
        .unwrap()
        .forget();
    let broken = [mc_launcher_test_server::Answer::status(500)];
    trial.server.serve("/v2/project/two/version", broken);
    let games = asked(&trial).await;
    assert!(games.problem.is_some());
    assert_eq!(counts(&games)[0], ("26.4.1", Some(2)));
}

#[tokio::test]
async fn a_cache_that_cannot_be_read_is_made_anew_and_old_answers_go() {
    let trial = trial();
    has(&trial, "one", &[("o1", "release", &["26.4.1"])]);
    has(&trial, "two", &[("t1", "release", &["26.4.1"])]);
    let file = trial.root.path().join(FILE);
    fs::write(&file, "{ half").unwrap();
    preset(&trial, json!([entry("one")]));
    assert_eq!(
        cells(&known(&trial).await),
        [[Cell::NotKnown, Cell::NotKnown]]
    );
    assert_eq!(cells(&asked(&trial).await)[0][0], ready("o1"));

    change(&trial, "one", |told| {
        told["updated"] = json!(now() - FORGOTTEN)
    });
    preset(&trial, json!([entry("two")]));
    assert_eq!(cells(&asked(&trial).await)[0][0], ready("t1"));
    let kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let projects = kept["projects"].as_object().unwrap();
    assert_eq!(projects.keys().collect::<Vec<_>>(), ["two"]);
}

#[tokio::test]
async fn without_an_instance_nothing_is_asked() {
    let trial = trial();
    fs::remove_dir_all(trial.root.path().join("instances")).unwrap();
    preset(&trial, json!([entry("one")]));

    let games = asked(&trial).await;

    assert_eq!((games.games.len(), games.mods), (0, 1));
    assert_eq!(cells(&games), [[]]);
    assert_eq!(questions(&trial, "one"), 0);
    let error = trial.core.preset_games("none", true).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
}
