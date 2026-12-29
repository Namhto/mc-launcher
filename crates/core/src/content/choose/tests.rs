use std::fs;

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sha2::Sha512;

use super::super::about::tests::a_mod;
use super::super::add::tests::{Trial, error_of, needs, renamed, root_of, says};
use super::*;
use crate::busy::Begun;
use crate::task::{Task, TaskState};

/// A version of a mod: its project, the ID, the day in December when it came out, its file, and what it says of others.
struct Version {
    project: &'static str,
    id: &'static str,
    day: u8,
    stage: &'static str,
    content: Vec<u8>,
    others: Value,
}

fn hash<D: Digest>(content: &[u8]) -> String {
    let hash = D::digest(content);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `depends` is what the file says that it needs.
fn version(project: &'static str, id: &'static str, day: u8, depends: Value) -> Version {
    let number = &id[project.len()..];
    let about = json!({ "schemaVersion": 1, "id": project, "version": format!("0.{number}.0"),
        "name": project.to_uppercase(), "depends": depends });
    Version {
        project,
        id,
        day,
        stage: "release",
        content: a_mod(&about.to_string()),
        others: json!([]),
    }
}

impl Version {
    fn needs(self, project: &str) -> Self {
        Self {
            others: needs(project),
            ..self
        }
    }

    fn sent(&self, trial: &Trial) -> Value {
        let hashes =
            json!({ "sha1": hash::<Sha1>(&self.content), "sha512": hash::<Sha512>(&self.content) });
        let name = format!("{}.jar", self.id);
        let file = json!({ "url": trial.server.url(&format!("/{name}")), "filename": name,
            "size": self.content.len(), "hashes": hashes });
        json!({ "id": self.id, "project_id": self.project, "version_number": self.id,
            "version_type": self.stage, "game_versions": [], "files": [file],
            "date_published": format!("2026-12-{:02}T00:00:00Z", self.day), "dependencies": self.others })
    }
}

/// An instance that has the files with these IDs, beside a Modrinth that has all versions.
fn trial(all: &[Version], there: &[&str]) -> Trial {
    let trial = Trial::new(&[], &[]);
    let mut known = serde_json::Map::new();
    for one in all {
        let of_it = all.iter().filter(|other| other.project == one.project);
        let of_it: Vec<Value> = of_it.map(|other| other.sent(&trial)).collect();
        let project = one.project;
        says(
            &trial.server,
            &format!("/v2/project/{project}/version"),
            json!(of_it),
        );
        let about = json!({ "id": project, "slug": project, "title": project.to_uppercase(), "description": "",
            "downloads": 1, "game_versions": [], "updated": "2026-12-01T00:00:00Z" });
        says(&trial.server, &format!("/v2/project/{project}"), about);
        known.insert(hash::<Sha512>(&one.content), one.sent(&trial));
        let file = Answer::status(200).body(one.content.clone());
        trial.server.serve(&format!("/{}.jar", one.id), [file]);
        if there.contains(&one.id) {
            fs::write(trial.mods().join(format!("{}.jar", one.id)), &one.content).unwrap();
        }
    }
    let mut projects: Vec<&str> = all.iter().map(|one| one.project).collect();
    projects.dedup();
    let projects = projects.into_iter().map(|id| {
        json!({ "id": id, "slug": id, "title": id.to_uppercase(), "description": "", "downloads": 1 })
    });
    says(&trial.server, "/v2/projects", projects.collect());
    says(&trial.server, "/v2/version_files", known.into());
    trial
}

/// The newest version of each mod is what Modrinth has to offer. The files join the lockfile with it.
async fn newer(trial: &Trial, all: &[Version]) -> Vec<String> {
    let newest = |project: &str| {
        let of_it = all.iter().filter(|one| one.project == project);
        of_it.max_by_key(|one| one.day).unwrap().sent(trial)
    };
    let all = all
        .iter()
        .map(|one| (hash::<Sha512>(&one.content), newest(one.project)));
    says(
        &trial.server,
        "/v2/version_files/update",
        Value::Object(all.collect()),
    );
    trial.core.mod_updates("modded", true).await.unwrap().newer
}

async fn choose(trial: &Trial, project: &str, build: &str, despite: bool) -> Task {
    let begun = trial.core.choose_version("modded", project, build, despite);
    end(trial, begun).await
}

async fn end(trial: &Trial, begun: Result<Begun>) -> Task {
    trial
        .end_of(begun.unwrap().task().expect("it begins"))
        .await
}

async fn is_pinned(trial: &Trial, project: &str) -> bool {
    let mods = trial.core.instance_mods("modded").await.unwrap().mods;
    let is_it = |one: &&super::super::update::InstanceMod| one.project.as_deref() == Some(project);
    mods.iter().find(is_it).expect("it is there").is_pinned
}

fn lamps() -> Vec<Version> {
    let beta = Version {
        stage: "beta",
        ..version("lamps", "lamps3", 20, json!({}))
    };
    let old = version("lamps", "lamps1", 1, json!({})).needs("glass");
    // Modrinth does not promise an order.
    vec![
        old,
        beta,
        version("lamps", "lamps2", 10, json!({})),
        version("glass", "glass1", 1, json!({})),
    ]
}

#[tokio::test]
async fn the_versions_come_with_the_newest_first_and_the_one_that_is_there_is_marked() {
    let all = lamps();
    let trial = trial(&all, &["lamps2.jar", "lamps2"]);
    newer(&trial, &all).await;

    let versions = trial.core.mod_versions("modded", "lamps").await.unwrap();

    let seen: Vec<_> = versions
        .iter()
        .map(|one| (&*one.version, one.stage, one.is_there))
        .collect();
    let expected = [
        ("lamps3", Stage::Beta, false),
        ("lamps2", Stage::Release, true),
        ("lamps1", Stage::Release, false),
    ];
    assert_eq!(seen, expected);
    assert_eq!(versions[2].published, 1_796_083_200);

    let error = trial
        .core
        .mod_versions("modded", "glass")
        .await
        .unwrap_err();
    assert_eq!(error.message, say("mods.not-here"));
}

#[tokio::test]
async fn a_chosen_version_brings_what_it_needs_and_stays_until_the_player_lets_it_go() {
    let all = lamps();
    let trial = trial(&all, &["lamps2"]);
    newer(&trial, &all).await;

    let task = choose(&trial, "lamps", "lamps1", false).await;

    assert_eq!(task.state, TaskState::Finished);
    let line =
        "LAMPS lamps1 is there, and stays until you let it be updated again. With it came: GLASS";
    assert_eq!(&*task.stage, line);
    assert_eq!(trial.names(), ["glass1.jar", "lamps1.jar"]);
    assert!(is_pinned(&trial, "lamps").await && !is_pinned(&trial, "glass").await);

    // No update takes its place, also when all mods are updated.
    assert_eq!(newer(&trial, &all).await, [""; 0]);
    let task = end(&trial, trial.core.update_mods("modded", None)).await;
    assert_eq!(&*task.stage, "Every mod is up to date");
    assert_eq!(trial.names(), ["glass1.jar", "lamps1.jar"]);

    trial.core.let_mod_update("modded", "lamps").await.unwrap();
    assert!(!is_pinned(&trial, "lamps").await);
    assert_eq!(newer(&trial, &all).await, ["lamps"]);
}

#[tokio::test]
async fn the_player_can_go_back_from_a_chosen_version() {
    let all = lamps();
    let trial = trial(&all, &["lamps2"]);
    newer(&trial, &all).await;
    choose(&trial, "lamps", "lamps1", false).await;

    let last = trial
        .core
        .instance_mods("modded")
        .await
        .unwrap()
        .last_update;
    assert!(last.unwrap().is_chosen);

    let task = end(&trial, trial.core.undo_update("modded")).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["lamps2.jar"]);
    assert!(!is_pinned(&trial, "lamps").await);

    // And from one to another, which was chosen as well.
    choose(&trial, "lamps", "lamps1", false).await;
    choose(&trial, "lamps", "lamps3", false).await;
    end(&trial, trial.core.undo_update("modded")).await;
    assert_eq!(trial.names(), ["glass1.jar", "lamps1.jar"]);
    assert!(is_pinned(&trial, "lamps").await);
}

#[tokio::test]
async fn when_a_file_does_not_come_nothing_changes() {
    let all = lamps();
    let trial = trial(&all, &["lamps2"]);
    newer(&trial, &all).await;
    trial.server.serve("/glass1.jar", [Answer::status(404)]);

    let error = error_of(choose(&trial, "lamps", "lamps1", false).await);

    assert!(
        error.message.ends_with("Nothing was changed."),
        "{}",
        error.message
    );
    assert_eq!(trial.names(), ["lamps2.jar"]);
    assert!(!is_pinned(&trial, "lamps").await);
    assert!(trial.is_nothing_aside());
    assert!(
        trial
            .core
            .version_doubts("modded", "lamps", "lamps1")
            .await
            .is_err()
    );
    assert!(trial.is_nothing_aside());

    let error = error_of(choose(&trial, "lamps", "glass1", false).await);
    assert!(
        error.message.starts_with(&*say("mods.version-gone")),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn what_the_source_says_against_a_version_waits_for_the_word_of_the_player() {
    let mut all = lamps();
    all[0].others = json!([{ "project_id": "candles", "dependency_type": "incompatible" }]);
    all.push(version("candles", "candles1", 1, json!({})));
    let trial = trial(&all, &["lamps2", "candles1"]);
    newer(&trial, &all).await;

    let doubts = trial
        .core
        .version_doubts("modded", "lamps", "lamps1")
        .await
        .unwrap();
    let problem = ModProblem::Incompatible {
        one: "CANDLES".into(),
        other: "LAMPS".into(),
    };
    assert_eq!(doubts.problems, [problem]);
    assert_eq!(doubts.findings, []);

    let error = error_of(choose(&trial, "lamps", "lamps1", false).await);
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(trial.names(), ["candles1.jar", "lamps2.jar"]);
    let task = choose(&trial, "lamps", "lamps1", true).await;
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["candles1.jar", "lamps1.jar"]);

    // Of the version that is there now nobody has to be told anything.
    let doubts = trial
        .core
        .version_doubts("modded", "lamps", "lamps1")
        .await
        .unwrap();
    assert_eq!(doubts, VersionDoubts::default());
}

#[tokio::test]
async fn what_the_files_say_is_a_doubt_when_it_was_not_so_before() {
    let mut all = lamps();
    // The authors say this in the file only.
    all.push(version(
        "shades",
        "shades1",
        1,
        json!({ "lamps": ">=0.2.0" }),
    ));
    all.push(version("broken", "broken1", 1, json!({ "nothing": "*" })));
    let trial = trial(&all, &["lamps2", "shades1", "broken1"]);
    newer(&trial, &all).await;

    let doubts = trial
        .core
        .version_doubts("modded", "lamps", "lamps1")
        .await
        .unwrap();

    assert_eq!(doubts.problems, []);
    let seen: Vec<_> = doubts
        .findings
        .iter()
        .map(|one| (one.problem, &*one.mods[0].name, &*one.other))
        .collect();
    assert_eq!(seen, [(ModFault::OtherBuild, "SHADES", "LAMPS")]);
    // It was only a look.
    assert_eq!(trial.names(), ["broken1.jar", "lamps2.jar", "shades1.jar"]);
    assert!(trial.is_nothing_aside());

    // A newer one is what it asks for, and one that is off troubles nobody more than none at all.
    let doubts = trial
        .core
        .version_doubts("modded", "lamps", "lamps3")
        .await
        .unwrap();
    assert_eq!(doubts, VersionDoubts::default());
    renamed(&trial, "lamps2.jar", "lamps2.jar.disabled");
    let doubts = trial
        .core
        .version_doubts("modded", "lamps", "lamps1")
        .await
        .unwrap();
    assert_eq!(doubts, VersionDoubts::default());
}

#[tokio::test]
async fn the_version_that_is_there_can_be_the_one_that_stays() {
    let all = lamps();
    let trial = trial(&all, &["lamps1"]);
    newer(&trial, &all).await;
    let before = trial.server.requests_for("/lamps1.jar").len();

    let doubts = trial
        .core
        .version_doubts("modded", "lamps", "lamps1")
        .await
        .unwrap();
    assert_eq!(doubts, VersionDoubts::default());
    let task = choose(&trial, "lamps", "lamps1", false).await;

    assert_eq!(
        &*task.stage,
        "LAMPS lamps1 is there, and stays until you let it be updated again"
    );
    assert!(is_pinned(&trial, "lamps").await);
    assert_eq!(trial.names(), ["lamps1.jar"]);
    assert_eq!(trial.server.requests_for("/lamps1.jar").len(), before);
    let lock: Value =
        serde_json::from_slice(&fs::read(root_of(&trial).join("content.lock.json")).unwrap())
            .unwrap();
    assert_eq!(lock["content"][0]["pinned"], json!(true));
}

#[tokio::test]
async fn a_mod_that_is_off_stays_off_with_another_version() {
    let all = lamps();
    let trial = trial(&all, &["lamps2"]);
    newer(&trial, &all).await;
    renamed(&trial, "lamps2.jar", "lamps2.jar.disabled");

    choose(&trial, "lamps", "lamps1", false).await;

    // Nothing of it is loaded, so it brings nothing.
    assert_eq!(trial.names(), ["lamps1.jar.disabled"]);
}
