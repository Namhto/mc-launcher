use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mc_launcher_test_server::{Answer, Server};
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::event::Event;
use crate::net::{self, Net};
use crate::store;

const ID: &str = "fabric-loader-0.20.1-26.4.1";
const PROFILE: &str = "/fabric/loader/26.4.1/0.20.1/profile/json";

/// A server in place of Fabric Meta, and a data folder.
struct Trial {
    server: Server,
    folder: TempDir,
    services: Services,
    net: Net,
    out: Outlet,
    logged: Arc<Mutex<Vec<String>>>,
}

impl Trial {
    /// Fabric has two loaders and supports two versions of the game.
    fn new() -> Self {
        let server = Server::start();
        let settings = net::Settings {
            first_pause: Duration::from_millis(1),
            http_to_this_computer: true,
            ..net::Settings::default()
        };
        let logged = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&logged);
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("cache")).unwrap();
        let trial = Self {
            services: Services {
                fabric: server.url("/fabric"),
                ..Services::default()
            },
            folder,
            net: Net::new("unused", settings, |_, _| {}).unwrap(),
            out: Outlet::to(move |event| {
                if let Event::Log(line) = event {
                    log.lock().unwrap().push(line.text);
                }
            }),
            logged,
            server,
        };
        trial.fabric_supports(&["26.4.1", "1.14 Pre-Release 5"]);
        trial.fabric_says(
            "/fabric/loader",
            &json!([
                { "separator": ".", "build": 1, "maven": "net.fabricmc:fabric-loader:0.20.1",
                    "version": "0.20.1", "stable": true },
                { "version": "0.4.8+build.155", "stable": false },
            ]),
        );
        trial
    }

    fn fabric_says(&self, path: &str, answer: &Value) {
        let answer = Answer::status(200).body(answer.to_string());
        self.server.serve(path, [answer]);
    }

    fn fabric_supports(&self, games: &[&str]) {
        let games = games
            .iter()
            .map(|game| json!({ "version": game, "stable": true }));
        self.fabric_says("/fabric/game", &games.collect());
    }

    fn fabric_is_away(&mut self) {
        for path in ["/fabric/game", "/fabric/loader", PROFILE] {
            self.server.serve(path, [Answer::status(503)]);
        }
        self.services.patience = Duration::from_millis(500);
    }

    fn from(&self) -> Sources<'_> {
        Sources {
            services: &self.services,
            net: &self.net,
            root: self.folder.path(),
            out: &self.out,
        }
    }

    async fn versions(&self, game: &str) -> Result<FabricVersions> {
        versions(game, &self.from()).await
    }

    async fn profile(&self) -> Result<Description> {
        profile("26.4.1", "0.20.1", &self.from()).await
    }

    /// Both lists were fetched this many seconds ago.
    fn were_fetched_before(&self, seconds: i64) {
        let games = self.folder.path().join(GAMES);
        let mut kept = store::read::<Games>(&games).unwrap().unwrap();
        kept.updated = now() - seconds;
        store::write(&games, &kept).unwrap();
        let loaders = self.folder.path().join(LOADERS);
        let mut kept = store::read::<Loaders>(&loaders).unwrap().unwrap();
        kept.updated = now() - seconds;
        store::write(&loaders, &kept).unwrap();
    }

    fn asked(&self) -> usize {
        self.server.requests().len()
    }

    fn kept_profile(&self) -> PathBuf {
        let file = format!("cache/fabric/{ID}.json");
        self.folder.path().join(file)
    }

    fn log(&self) -> Vec<String> {
        self.logged.lock().unwrap().clone()
    }
}

fn recorded() -> Vec<u8> {
    recorded_as(ID)
}

fn recorded_as(id: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fabric/profiles");
    fs::read(folder.join(format!("{id}.json"))).unwrap()
}

fn loader(version: &str, stable: bool) -> LoaderVersion {
    LoaderVersion {
        version: version.to_owned(),
        stable,
    }
}

fn supported(usual: &str, all: Vec<LoaderVersion>) -> Support {
    let usual = usual.to_owned();
    Support::Supported(LoaderVersions { usual, all })
}

fn both() -> Support {
    let all = vec![loader("0.20.1", true), loader("0.4.8+build.155", false)];
    supported("0.20.1", all)
}

#[tokio::test]
async fn a_supported_version_has_the_loaders_in_fabrics_order_and_which_is_stable() {
    let trial = Trial::new();

    for game in ["26.4.1", "1.14 Pre-Release 5"] {
        let found = trial.versions(game).await.unwrap();

        assert_eq!(found.support, both(), "{game}");
        assert_eq!(found.problem, None);
    }
}

#[tokio::test]
async fn a_version_that_fabric_does_not_support_is_an_answer_and_no_error() {
    let trial = Trial::new();

    let found = trial.versions("1.8.9").await.unwrap();

    assert_eq!(found.support, Support::NotSupported);
    assert_eq!(found.problem, None);
    assert_eq!(trial.log(), [""; 0]);
    // Nobody waits for the loaders then.
    assert_eq!(trial.asked(), 1);
}

#[tokio::test]
async fn a_player_who_does_not_choose_gets_the_recommended_loader_or_the_reason() {
    let mut trial = Trial::new();
    let found = usual("26.4.1", &trial.from()).await.unwrap();
    let expected = Loader {
        kind: LoaderKind::Fabric,
        version: "0.20.1".into(),
    };
    assert_eq!(found, expected);
    let refused = usual("1.8.9", &trial.from()).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput);

    // Without an answer the version may be newer than the list from before.
    trial.were_fetched_before(FRESH);
    trial.fabric_is_away();
    assert_eq!(usual("26.4.1", &trial.from()).await.unwrap(), expected);
    let refused = usual("26.5", &trial.from()).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::Network);
}

#[tokio::test]
async fn fabric_is_asked_again_after_half_an_hour_and_not_before() {
    let trial = Trial::new();
    trial.versions("26.4.1").await.unwrap();
    trial.fabric_supports(&["26.5"]);

    trial.were_fetched_before(FRESH - 60);
    let before = trial.versions("26.5").await.unwrap();
    assert_eq!(before.support, Support::NotSupported);
    assert_eq!(trial.asked(), 2);

    trial.were_fetched_before(FRESH);
    assert_eq!(trial.versions("26.5").await.unwrap().support, both());
    assert_eq!(trial.asked(), 4);

    // The clock of the computer was put back.
    trial.were_fetched_before(-60);
    trial.versions("26.5").await.unwrap();
    assert_eq!(trial.asked(), 6);
}

#[tokio::test]
async fn without_an_answer_the_lists_from_before_hold_and_the_reason_is_there() {
    let mut trial = Trial::new();
    trial.versions("26.4.1").await.unwrap();
    trial.were_fetched_before(FRESH);
    trial.fabric_is_away();

    let found = trial.versions("26.4.1").await.unwrap();
    assert_eq!(found.support, both());
    assert_eq!(found.problem.unwrap().code, ErrorCode::Network);

    // It may be newer than the list, so the reason matters here as well.
    let found = trial.versions("26.5").await.unwrap();
    assert_eq!(found.support, Support::NotSupported);
    assert_eq!(found.problem.unwrap().code, ErrorCode::Network);

    // One list came and the other did not.
    trial.fabric_supports(&["26.4.1"]);
    let found = trial.versions("26.4.1").await.unwrap();
    assert_eq!(found.support, both());
    assert_eq!(found.problem.unwrap().code, ErrorCode::Network);
}

#[tokio::test]
async fn without_an_answer_and_without_a_list_nobody_says_that_it_is_not_supported() {
    for missing in ["/fabric/game", "/fabric/loader"] {
        let trial = Trial::new();
        trial.server.serve(missing, [Answer::status(503)]);

        let error = trial.versions("26.4.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Network, "{missing}");
    }
}

#[tokio::test]
async fn an_entry_that_cannot_be_used_costs_only_itself() {
    let trial = Trial::new();
    trial.fabric_says(
        "/fabric/loader",
        &json!([
            { "version": "0.20.1", "stable": true },
            { "version": "0.20.0" },
            { "version": "../0.20.0", "stable": false },
        ]),
    );

    let found = trial.versions("26.4.1").await.unwrap();

    let only = supported("0.20.1", vec![loader("0.20.1", true)]);
    assert_eq!(found.support, only);
    let line = "Fabric's list of loaders: 2 of 3 cannot be read";
    assert_eq!(trial.log(), [line]);
}

#[tokio::test]
async fn an_answer_that_is_no_list_is_not_kept() {
    for answer in ["<html>", "{}", "[]", "[{}]"] {
        let trial = Trial::new();
        let answered = Answer::status(200).body(answer);
        trial.server.serve("/fabric/game", [answered]);

        let error = trial.versions("26.4.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent, "{answer}");
        assert!(!trial.folder.path().join(GAMES).exists(), "{answer}");
    }
}

#[tokio::test]
async fn a_profile_is_fetched_once_and_kept_as_it_was_published() {
    let mut trial = Trial::new();
    let file = Answer::status(200).body(recorded());
    trial.server.serve(PROFILE, [file]);

    let first = trial.profile().await.unwrap();

    assert_eq!(first.id(), ID);
    assert_eq!(first.inherits_from(), Some("26.4.1"));
    assert_eq!(fs::read(trial.kept_profile()).unwrap(), recorded());

    trial.fabric_is_away();
    assert_eq!(trial.profile().await.unwrap(), first);
    assert_eq!(trial.asked(), 1);
    assert_eq!(trial.log(), [""; 0]);
}

#[tokio::test]
async fn a_profile_that_was_damaged_is_fetched_anew() {
    let trial = Trial::new();
    let file = Answer::status(200).body(recorded());
    trial.server.serve(PROFILE, [file]);
    trial.profile().await.unwrap();
    let half = &recorded()[..1000];
    fs::write(trial.kept_profile(), half).unwrap();

    trial.profile().await.unwrap();

    assert_eq!(fs::read(trial.kept_profile()).unwrap(), recorded());
    assert_eq!(trial.log().len(), 1);
    assert!(trial.log()[0].contains(ID), "{:?}", trial.log());
}

#[tokio::test]
async fn a_profile_of_something_else_is_refused_and_not_kept() {
    let recorded = String::from_utf8(recorded()).unwrap();
    for wrong in [
        recorded.replace(ID, "fabric-loader-0.20.0-26.4.1"),
        recorded.replace(r#""inheritsFrom":"26.4.1""#, r#""inheritsFrom":"26.4""#),
        recorded.replace("https://maven.fabricmc.net/", "https://example.com/"),
        "no mappings version found".to_owned(),
    ] {
        assert_ne!(wrong, recorded);
        let trial = Trial::new();
        let file = Answer::status(200).body(wrong);
        trial.server.serve(PROFILE, [file]);

        let error = trial.profile().await.unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent, "{error}");
        assert!(!trial.kept_profile().exists(), "{error}");
    }
}

#[tokio::test]
async fn a_profile_that_cannot_be_kept_is_still_used() {
    let trial = Trial::new();
    let file = Answer::status(200).body(recorded());
    trial.server.serve(PROFILE, [file]);
    fs::write(trial.folder.path().join(PROFILES), "a file").unwrap();

    assert_eq!(trial.profile().await.unwrap().id(), ID);

    assert_eq!(trial.log().len(), 1);
}

#[tokio::test]
async fn a_pair_that_fabric_does_not_have_is_an_error() {
    let trial = Trial::new();
    trial.server.serve(PROFILE, [Answer::status(400)]);

    let error = trial.profile().await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Unavailable);
    // It says what helps.
    assert!(error.message == say("fabric.unknown"), "{error}");
    assert!(error.detail.contains("400"), "{}", error.detail);
}

/// Another version would not help.
#[tokio::test]
async fn a_server_that_has_a_problem_is_not_a_pair_that_is_missing() {
    for status in [429, 503] {
        let trial = Trial::new();
        trial.server.serve(PROFILE, [Answer::status(status)]);

        let error = trial.profile().await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Network);
        assert!(error.message != say("fabric.unknown"), "{status}: {error}");
    }
}

#[tokio::test]
async fn a_name_that_could_leave_the_folder_is_not_asked_for() {
    let trial = Trial::new();
    let long = "1".repeat(90);
    for (game, loader) in [
        ("../26.4.1", "0.20.1"),
        (" 26.4.1", "0.20.1"),
        ("26.4.1", "0.20.1/.."),
        ("26.4.1", "0.20 1"),
        ("26.4.1", ""),
        (&*long, "0.20.1"),
    ] {
        let error = profile(game, loader, &trial.from()).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput, "{game} {loader}");
    }
    assert_eq!(trial.asked(), 0);
}

#[tokio::test]
async fn a_version_with_a_space_in_its_name_has_a_profile_too() {
    let trial = Trial::new();
    let id = "fabric-loader-0.20.1-1.14 Pre-Release 5";
    let path = "/fabric/loader/1.14%20Pre-Release%205/0.20.1/profile/json";
    let file = Answer::status(200).body(recorded_as(id));
    trial.server.serve(path, [file]);

    let profile = profile("1.14 Pre-Release 5", "0.20.1", &trial.from()).await;

    assert_eq!(profile.unwrap().id(), id);
}

#[tokio::test]
async fn the_first_loaders_of_all_are_not_offered() {
    let trial = Trial::new();
    let loaders = [
        "1.0.0",
        "0.20.1",
        "0.4.0+build.112",
        "0.3.7.111",
        "0.1.0.48",
    ];
    let loaders = loaders.map(|loader| json!({ "version": loader, "stable": false }));
    trial.fabric_says("/fabric/loader", &json!(loaders));

    let found = trial.versions("26.4.1").await.unwrap();

    let offered = ["1.0.0", "0.20.1", "0.4.0+build.112"].map(|version| loader(version, false));
    assert_eq!(found.support, supported("1.0.0", offered.into()));
    // That is as it should be, and nothing for the log.
    assert_eq!(trial.log(), [""; 0]);
}

#[tokio::test]
async fn the_usual_loader_is_the_newest_that_fabric_recommends() {
    let trial = Trial::new();
    let all = [("0.21.0", false), ("0.20.1", true), ("0.19.4", true)];
    let loaders = all.map(|(version, stable)| json!({ "version": version, "stable": stable }));
    trial.fabric_says("/fabric/loader", &json!(loaders));

    let found = trial.versions("26.4.1").await.unwrap();

    let all = all.map(|(version, stable)| loader(version, stable));
    assert_eq!(found.support, supported("0.20.1", all.into()));
}

#[tokio::test]
async fn a_list_with_loaders_of_the_beginnings_only_is_of_no_use() {
    let trial = Trial::new();
    let loaders = json!([{ "version": "0.3.7.111", "stable": true }]);
    trial.fabric_says("/fabric/loader", &loaders);

    let error = trial.versions("26.4.1").await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
}

const LOADER: &str = "/maven/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar";
const SHA1: &str = "7c7f9831e9f27b303d5d08decb5f4258a9f03296";

impl Trial {
    /// Fabric has a profile with a library that it says how to check, and the loader itself, for which only
    /// the Maven server does.
    fn with_a_profile() -> Self {
        let mut trial = Self::new();
        trial.services.hosts = vec!["127.0.0.1".to_owned()];
        let maven = trial.server.url("/maven/");
        let profile = json!({ "id": ID, "inheritsFrom": "26.4.1", "mainClass": "Knot", "libraries": [
            { "name": "org.ow2.asm:asm:9.10", "url": maven, "sha1": "0".repeat(40), "size": 5 },
            { "name": "net.fabricmc:fabric-loader:0.20.1", "url": maven },
        ] });
        trial.fabric_says(PROFILE, &profile);
        trial.server.serve(LOADER, [Answer::file(vec![0; 1234])]);
        let hash = Answer::status(200).body(format!("{SHA1}\n"));
        trial.server.serve(&format!("{LOADER}.sha1"), [hash]);
        trial
    }

    async fn bring(&self) -> Result<bool> {
        bring("26.4.1", "0.20.1", &self.from()).await
    }

    fn in_the_store(&self) -> PathBuf {
        kept::file_of(self.folder.path(), ID)
    }

    fn libraries_in_the_store(&self) -> Value {
        let file = fs::read(self.in_the_store()).unwrap();
        serde_json::from_slice::<Value>(&file).unwrap()["libraries"].take()
    }
}

#[tokio::test]
async fn the_version_in_the_store_says_how_to_check_every_library() {
    let trial = Trial::with_a_profile();

    assert!(trial.bring().await.unwrap());

    let maven = trial.server.url("/maven/");
    let expected = json!([
        { "name": "org.ow2.asm:asm:9.10", "url": maven, "sha1": "0".repeat(40), "size": 5 },
        { "name": "net.fabricmc:fabric-loader:0.20.1", "url": maven, "sha1": SHA1, "size": 1234 },
    ]);
    assert_eq!(trial.libraries_in_the_store(), expected);
    // The loader itself is not fetched yet.
    let asked = trial.server.requests_for(LOADER);
    let methods: Vec<&str> = asked.iter().map(|request| &*request.method).collect();
    assert_eq!(methods, ["HEAD"]);
}

#[tokio::test]
async fn a_version_that_is_whole_needs_nobody() {
    let mut trial = Trial::with_a_profile();
    trial.bring().await.unwrap();
    let before = trial.asked();
    trial.fabric_is_away();

    assert!(!trial.bring().await.unwrap());

    assert_eq!(trial.asked(), before);
}

#[tokio::test]
async fn a_version_that_was_damaged_is_made_anew() {
    let trial = Trial::with_a_profile();
    trial.bring().await.unwrap();
    let whole = fs::read(trial.in_the_store()).unwrap();
    let text = String::from_utf8(whole.clone()).unwrap();
    // The last one is as it was published, and nobody could check the loader with it.
    for damaged in [
        &text[..text.len() / 2],
        "",
        &text.replace(ID, "fabric-loader-0.19.0-26.4.1"),
        &text.replace(SHA1, "x"),
        &text.replace(&format!(r#","sha1":"{SHA1}""#), ""),
    ] {
        assert_ne!(damaged, text);
        fs::write(trial.in_the_store(), damaged).unwrap();

        assert!(trial.bring().await.unwrap(), "{damaged}");

        assert_eq!(fs::read(trial.in_the_store()).unwrap(), whole);
    }
    // The profile itself is in the cache.
    assert_eq!(trial.server.requests_for(PROFILE).len(), 1);
    assert_eq!(trial.log().len(), 5, "{:?}", trial.log());
}

#[tokio::test]
async fn without_a_hash_or_a_size_the_version_is_not_made() {
    let hash = &format!("{LOADER}.sha1");
    for (path, answer, code) in [
        (hash.as_str(), Answer::status(404), ErrorCode::Unavailable),
        (
            hash,
            Answer::status(200).body("<html>"),
            ErrorCode::WrongContent,
        ),
        (LOADER, Answer::status(503), ErrorCode::Network),
        (
            LOADER,
            Answer::status(200).without_length(),
            ErrorCode::WrongContent,
        ),
    ] {
        let trial = Trial::with_a_profile();
        trial.server.serve(path, [answer]);

        let error = trial.bring().await.unwrap_err();

        assert_eq!(error.code, code, "{error}");
        assert!(!trial.in_the_store().exists(), "{error}");
    }
}

#[tokio::test]
async fn names_that_lead_elsewhere_are_refused_before_anybody_is_asked() {
    let trial = Trial::with_a_profile();
    for (game, loader) in [("26.4.1", "../0.20.1"), ("../26.4.1", "0.20.1"), ("", "")] {
        let error = bring(game, loader, &trial.from()).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
    assert_eq!(trial.asked(), 0);
}
