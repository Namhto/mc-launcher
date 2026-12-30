use std::fs;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use mc_launcher_test_server::Answer;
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
async fn an_old_answer_stays_when_only_another_mod_gets_a_new_one() {
    let trial = trial();
    for project in ["one", "two"] {
        has(&trial, project, &[("a1", "release", &["26.4.1"])]);
    }
    preset(&trial, json!([entry("one"), entry("two")]));
    asked(&trial).await;
    for project in ["one", "two"] {
        change(&trial, project, |told| told["updated"] = json!(1));
    }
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
    assert_eq!(counts(&known(&trial).await)[0], ("26.4.1", Some(2)));
}

#[tokio::test]
async fn a_build_whose_file_is_no_mod_does_not_count() {
    let trial = trial();
    let mut zip = build(&trial.server, &("one", "content", json!([])));
    zip["game_versions"] = json!(["26.4.1"]);
    zip["files"][0]["filename"] = json!("one.zip");
    says(&trial.server, "/v2/project/one/version", json!([zip]));
    preset(&trial, json!([entry("one")]));

    assert_eq!(
        cells(&asked(&trial).await),
        [[Cell::Missing, Cell::Missing]]
    );
}

#[tokio::test]
async fn without_an_answer_the_mods_after_the_first_ones_are_not_asked_about() {
    let trial = trial();
    let projects: Vec<String> = (0..20).map(|at| format!("mod{at}")).collect();
    for project in &projects {
        let path = format!("/v2/project/{project}/version");
        trial
            .server
            .serve(&path, [mc_launcher_test_server::Answer::status(500)]);
    }
    let entries: Vec<Value> = projects.iter().map(|one| entry(one)).collect();
    preset(&trial, json!(entries));

    assert!(asked(&trial).await.problem.is_some());

    let count = projects.iter().filter(|one| questions(&trial, one) > 0);
    assert_eq!(count.count(), AT_ONCE);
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

#[tokio::test]
async fn a_version_that_cannot_be_one_does_not_get_into_the_question() {
    let trial = trial();
    has(&trial, "one", &[("o1", "release", &["26.4.1", "1.20.1"])]);
    preset(&trial, json!([entry("one")]));
    let folder = trial.root.path().join("instances/strange");
    fs::create_dir_all(&folder).unwrap();
    for version in [
        "1".repeat(70_000),
        "1.\u{202e}2".into(),
        "a/b".into(),
        String::new(),
    ] {
        let kept =
            json!({ "schema": 1, "name": "x", "game": { "version": version, "type": "release" } });
        fs::write(folder.join("instance.json"), kept.to_string()).unwrap();

        let games = asked(&trial).await;

        assert_eq!(games.problem, None);
        assert_eq!(counts(&games), [("26.4.1", Some(1)), ("1.20.1", Some(1))]);
    }
}

#[test]
fn the_columns_are_in_the_order_of_the_list_and_not_too_many() {
    let order: Vec<String> = (0..60).map(|at| format!("v{at}")).collect();
    let all = order.iter().rev().cloned();
    let all = ["20w14∞".to_owned()].into_iter().chain(all);
    assert_eq!(columns(all, &order), order[..MOST_GAMES]);

    let some = ["v3", "20w14∞", "3D Shareware v1.34", "v3", "v1"].map(String::from);
    let expected = ["v1", "v3", "3D Shareware v1.34", "20w14∞"];
    assert_eq!(columns(some.into_iter(), &order), expected);
}

#[tokio::test]
async fn nothing_more_is_asked_once_nobody_waits() {
    let trial = trial();
    let projects: Vec<String> = (0..20).map(|at| format!("mod{at}")).collect();
    let entries: Vec<Value> = projects.iter().map(|one| entry(one)).collect();
    preset(&trial, json!(entries));
    let preset = crate::preset::one(trial.root.path(), "mine").unwrap();
    let source = trial.core.content(crate::content::SourceId::Modrinth);
    let looks = std::sync::atomic::AtomicUsize::new(0);
    let look = Look {
        root: trial.root.path(),
        source: Some(source.unwrap()),
        is_wanted: &|| looks.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0,
        out: &Outlet::to(|_| ()),
    };

    let games = look.at(&preset, vec![column("26.4.1")]).await;

    // What has come is kept for the next look.
    let is_known = |one: &&EntryGames| one.cells == [Cell::Gone];
    assert_eq!(games.entries.iter().filter(is_known).count(), AT_ONCE);
    let kept = known(&trial).await;
    assert_eq!(
        kept.entries
            .iter()
            .filter(|one| one.cells[0] == Cell::Gone)
            .count(),
        AT_ONCE
    );
}

/// Waits until somebody has asked for this.
async fn until_asked(trial: &Trial, path: &str) {
    while trial.server.requests_for(path).is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn whoever_asks_last_gets_all_of_it_also_when_an_older_one_waited_longer() {
    let trial = trial();
    let projects: Vec<String> = (0..20).map(|at| format!("mod{at}")).collect();
    let entries: Vec<Value> = projects.iter().map(|one| entry(one)).collect();
    preset(&trial, json!([entry("older")]));
    let presets = trial.root.path().join("presets");
    fs::rename(presets.join("mine.json"), presets.join("before.json")).unwrap();
    preset(&trial, json!(entries));
    // Fabric keeps the older one waiting, and Modrinth the newer one.
    let (fabric, modrinth) = (Arc::default(), Arc::default());
    let none = || Answer::status(200).body("[]");
    let list = [none().once(&fabric), none()];
    trial.server.serve("/fabric/game", list);
    let builds = "/v2/project/mod0/version";
    trial.server.serve(builds, [none().once(&modrinth)]);

    let older = trial.core.preset_games("before", true);
    let newer = async {
        until_asked(&trial, "/fabric/game").await;
        asked(&trial).await
    };
    let in_order = async {
        until_asked(&trial, builds).await;
        fabric.store(true, Ordering::Relaxed);
        // The older one goes on as far as it can.
        tokio::time::sleep(Duration::from_millis(300)).await;
        modrinth.store(true, Ordering::Relaxed);
    };
    let (older, newer, ()) = tokio::join!(older, newer, in_order);

    let gaps = |games: &PresetGames| {
        let cells = games.entries.iter().flat_map(|one| &one.cells);
        cells.filter(|cell| **cell == Cell::NotKnown).count()
    };
    assert_eq!(gaps(&newer), 0);
    // Nobody waits for the older one any more.
    assert!(gaps(&older.unwrap()) > 0);
    assert_eq!(questions(&trial, "older"), 0);
}

fn column(id: &str) -> Column {
    Column {
        id: id.into(),
        has_loader: true,
    }
}

#[tokio::test]
async fn a_version_without_the_loader_is_not_asked_for_and_counts_nothing() {
    let trial = trial();
    has(&trial, "one", &[("o1", "release", &["26.4.1"])]);
    let mut pack = entry("pack");
    pack["kind"] = json!("datapack");
    preset(&trial, json!([entry("one"), pack]));
    let list = json!({ "schema": 1, "updated": now(), "games": ["26.4"] });
    let file = trial.root.path().join("cache/fabric-games.json");
    fs::write(file, list.to_string()).unwrap();

    let games = asked(&trial).await;

    // The instance on 26.4.1 has the loader, whatever the list says.
    assert_eq!(counts(&games), [("26.4.1", Some(1)), ("1.20.1", None)]);
    let has: Vec<bool> = games.games.iter().map(|game| game.has_loader).collect();
    assert_eq!(has, [true, false]);
    let expected = [
        [ready("o1"), Cell::NoLoader],
        [Cell::NotAMod, Cell::NotAMod],
    ];
    assert_eq!(cells(&games), expected);
    assert_eq!(cells(&known(&trial).await), expected);
    let requests = trial.server.requests_for("/v2/project/one/version");
    assert!(!format!("{requests:?}").contains("1.20.1"));
}
