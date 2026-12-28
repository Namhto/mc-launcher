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

fn both() -> Support {
    Support::Supported(vec![
        loader("0.20.1", true),
        loader("0.4.8+build.155", false),
    ])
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

    let only = Support::Supported(vec![loader("0.20.1", true)]);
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
    assert_eq!(found.support, Support::Supported(offered.into()));
    // That is as it should be, and nothing for the log.
    assert_eq!(trial.log(), [""; 0]);
}
