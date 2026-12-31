use std::fs;
use std::iter;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mc_launcher_test_server::{Answer, Server};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sha2::Sha512;
use tempfile::TempDir;

use super::*;
use crate::busy::{Begun, InstanceWork};
use crate::content::plan::{ModProblem, NamedMod};
use crate::event::Event;
use crate::store::DataFolder;
use crate::task::{Task, TaskState};
use crate::{Core, Outside};

/// A mod that the stand-in for Modrinth has: its project, the content of its file, and what it says of others.
pub(crate) type Mod = (&'static str, &'static str, Value);

/// A core with an instance "modded" beside a stand-in for Modrinth.
pub(crate) struct Trial {
    pub server: Server,
    pub core: Core,
    pub root: TempDir,
    _events: mpsc::Receiver<Event>,
}

pub(crate) fn hash<D: Digest>(content: impl AsRef<[u8]>) -> String {
    let hash = D::digest(content);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn needs(project: &str) -> Value {
    json!([{ "project_id": project, "dependency_type": "required" }])
}

fn project(id: &str) -> Value {
    json!({ "id": id, "slug": id, "title": id.to_uppercase(), "description": "", "downloads": 1,
        "game_versions": [], "updated": "2026-12-01T00:00:00Z" })
}

pub(crate) fn build(server: &Server, (id, content, others): &Mod) -> Value {
    let hashes = json!({ "sha1": hash::<Sha1>(content), "sha512": hash::<Sha512>(content) });
    let file = json!({ "url": server.url(&format!("/{id}.jar")), "filename": format!("{id}.jar"),
        "size": content.len(), "hashes": hashes });
    json!({ "id": format!("{id}1"), "project_id": id, "version_number": "1", "version_type": "release",
        "date_published": "2026-12-01T00:00:00Z", "game_versions": ["26.4.1"], "files": [file],
        "dependencies": others })
}

pub(crate) fn says(server: &Server, path: &str, answer: Value) {
    server.serve(path, [Answer::status(200).body(answer.to_string())]);
}

impl Trial {
    /// `there` are the mods in the folder that Modrinth knows, with the names of their files.
    pub fn new(mods: &[Mod], there: &[(&str, Mod)]) -> Self {
        let server = Server::start();
        for one in mods {
            let (id, content, _) = one;
            says(&server, &format!("/v2/project/{id}"), project(id));
            let builds = json!([build(&server, one)]);
            says(&server, &format!("/v2/project/{id}/version"), builds);
            server.serve(&format!("/{id}.jar"), [Answer::status(200).body(*content)]);
        }
        let all: Vec<Value> = mods.iter().map(|(id, ..)| project(id)).collect();
        says(&server, "/v2/projects", json!(all));
        let known = there.iter();
        let known = known.map(|(_, one)| (hash::<Sha512>(one.1), build(&server, one)));
        says(&server, "/v2/version_files", Value::Object(known.collect()));

        let root = tempfile::tempdir().unwrap();
        let mut outside = Outside::default();
        outside.net.http_to_this_computer = true;
        outside.net.tries = 1;
        // Nobody asks Mojang or Fabric here.
        outside.meta.fabric = server.url("/fabric");
        outside.meta.versions = server.url("/versions.json");
        outside.content.modrinth = server.url("/v2");
        outside.content.hosts = vec!["127.0.0.1".into()];
        let bin = root.path().join("bin");
        outside.recycle = Box::new(move |file| {
            fs::create_dir_all(&bin)?;
            fs::rename(file, bin.join(file.file_name().unwrap()))
        });
        let (send, events) = mpsc::channel();
        let data = DataFolder::open(root.path()).unwrap();
        let core = Core::with_outside(data, outside, move |event| {
            let _ = send.send(event);
        });
        let trial = Self {
            server,
            core,
            root,
            _events: events,
        };
        let instance = root_of(&trial);
        fs::create_dir_all(trial.mods()).unwrap();
        let kept = json!({ "schema": 1, "name": "Modded", "game": { "version": "26.4.1", "type": "release" },
            "loader": { "kind": "fabric", "version": "0.20.1" } });
        fs::write(instance.join("instance.json"), kept.to_string()).unwrap();
        for (name, (_, content, _)) in there {
            fs::write(trial.mods().join(name), content).unwrap();
        }
        trial
    }

    /// From now on Modrinth knows the file of Sodium.
    fn knows_sodium(&self) {
        self.knows(&[sodium()]);
    }

    /// From now on Modrinth knows the files of these.
    pub fn knows(&self, mods: &[Mod]) {
        let known = mods.iter();
        let known = known.map(|one| (hash::<Sha512>(one.1), build(&self.server, one)));
        says(
            &self.server,
            "/v2/version_files",
            Value::Object(known.collect()),
        );
    }

    pub fn mods(&self) -> PathBuf {
        root_of(self).join(".minecraft/mods")
    }

    pub fn names(&self) -> Vec<String> {
        Self::names_in(&self.mods())
    }

    /// What is in the recycle bin.
    pub fn recycled(&self) -> Vec<String> {
        Self::names_in(&self.root.path().join("bin"))
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let names = entries.map(|entry| entry.file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }

    async fn plan(&self, project: &str) -> Result<ModPlan> {
        self.core.plan_mod("modded", project).await
    }

    async fn begin(&self, project: &str, despite: bool) -> u32 {
        let begun = self.core.add_mod("modded", project, despite).await;
        begun.unwrap().task().expect("it begins")
    }

    /// Waits for the end of a task.
    pub async fn end_of(&self, id: u32) -> Task {
        let began = Instant::now();
        loop {
            let tasks = self.core.tasks().list();
            let task = tasks.into_iter().find(|task| task.id == id).unwrap();
            if !task.state.is_going() {
                return task;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "{task:?}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    pub async fn add(&self, project: &str) -> Task {
        let id = self.begin(project, false).await;
        self.end_of(id).await
    }

    pub fn is_nothing_aside(&self) -> bool {
        let aside = fs::read_dir(self.root.path().join(MODS));
        aside.map_or(true, |mut left| left.next().is_none())
    }
}

pub(crate) fn root_of(trial: &Trial) -> PathBuf {
    trial.root.path().join("instances/modded")
}

/// Takes the mod loader out of the instance, which the trial has with one. Fabric supports these versions of the game.
pub(crate) fn is_vanilla(trial: &Trial, supported: &[&str]) {
    let none = crate::InstanceChange::Loader(None);
    trial.core.change_instance("modded", none).unwrap();
    let games = supported.iter();
    let games = games.map(|game| json!({ "version": game, "stable": true }));
    says(&trial.server, "/fabric/game", games.collect());
    let loader = json!({ "separator": ".", "build": 1, "maven": "net.fabricmc:fabric-loader:0.20.1",
        "version": "0.20.1", "stable": true });
    says(&trial.server, "/fabric/loader", json!([loader]));
}

pub(crate) fn loader_of(trial: &Trial) -> Option<String> {
    let instance = trial.core.instance("modded").unwrap();
    instance.loader.map(|one| one.version)
}

pub(crate) fn error_of(task: Task) -> Error {
    match task.state {
        TaskState::Failed(error) => error,
        other => panic!("{other:?}"),
    }
}

pub(crate) fn iris() -> Mod {
    ("iris", "shaders", needs("sodium"))
}

pub(crate) fn sodium() -> Mod {
    ("sodium", "a mod", json!([]))
}

pub(crate) fn old_sodium() -> Mod {
    ("sodium", "a mod of before", json!([]))
}

/// From now on Modrinth has these files as builds for this version of the game.
pub(crate) fn are_known_for(trial: &Trial, game: &str, mods: &[Mod]) {
    let known = mods.iter().map(|one| {
        let mut there = build(&trial.server, one);
        there["game_versions"] = json!([game]);
        let hash = there["files"][0]["hashes"]["sha512"].as_str().unwrap();
        (hash.to_owned(), there)
    });
    let known = Value::Object(known.collect());
    says(&trial.server, "/v2/version_files", known);
}

/// A mod as a problem names it. The name is the ID in large letters.
pub(crate) fn named(project: &str) -> NamedMod {
    NamedMod {
        project: project.to_owned(),
        name: project.to_uppercase(),
    }
}

#[tokio::test]
async fn a_mod_comes_with_what_it_needs() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();

    let plan = trial.plan("iris").await.unwrap();
    assert_eq!(plan.brings, ["SODIUM"]);
    // Nothing is fetched for a plan.
    assert_eq!(trial.names(), ["mine.jar"]);

    let task = trial.add("iris").await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: adding IRIS");
    assert_eq!(&*task.stage, "Added, with SODIUM");
    assert_eq!(task.instance.unwrap().work, InstanceWork::Mods);
    assert_eq!(trial.names(), ["iris.jar", "mine.jar", "sodium.jar"]);
    assert_eq!(fs::read(trial.mods().join("iris.jar")).unwrap(), b"shaders");
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn a_library_that_is_there_is_not_fetched_again() {
    let trial = Trial::new(&[iris(), sodium()], &[("my-sodium.jar.disabled", sodium())]);

    let task = trial.add("iris").await;

    // It was turned off.
    assert_eq!(&*task.stage, "Added, with SODIUM");
    assert_eq!(trial.names(), ["iris.jar", "my-sodium.jar"]);
    let asked = trial.server.requests();
    assert!(asked.iter().all(|request| request.path != "/sodium.jar"));
}

#[tokio::test]
async fn a_library_for_another_version_gives_way_to_the_build_that_fits() {
    let zoom = || ("zoom", "another mod of before", json!([]));
    let there = [("old.jar", old_sodium()), ("zoom.jar", zoom())];
    let trial = Trial::new(&[iris(), sodium()], &there);
    are_known_for(&trial, "26.3", &[old_sodium(), zoom()]);

    let plan = trial.plan("iris").await.unwrap();
    assert_eq!(
        (plan.brings, plan.replaces),
        (vec!["SODIUM".into()], vec!["SODIUM".into()])
    );

    let task = trial.add("iris").await;
    assert_eq!(&*task.stage, "Added, with SODIUM");
    // What the mod does not need stays, whatever it is for.
    let names = ["iris.jar", "old.jar.disabled", "sodium.jar", "zoom.jar"];
    assert_eq!(trial.names(), names);
}

#[tokio::test]
async fn what_takes_the_place_of_a_library_is_there_for_the_same_reason() {
    let fog = ("fog", "a mod with fog", needs("sodium"));
    let dependency = Reason::Dependency { id: "fog".into() };
    let preset = Reason::Preset { id: "fps".into() };
    // One without an entry was put there by hand.
    for (known, expected) in [
        (None, Reason::User),
        (Some(Reason::User), Reason::User),
        (Some(preset.clone()), preset),
        (Some(dependency.clone()), dependency),
    ] {
        for file in ["old.jar", "old.jar.disabled"] {
            let trial = Trial::new(&[iris(), sodium(), fog.clone()], &[(file, old_sodium())]);
            are_known_for(&trial, "26.3", &[old_sodium()]);
            let entry = |project: &str, name: &str, content: &str, reason: Reason| {
                json!({ "kind": "mod", "source": "modrinth", "project": project, "version": format!("{project}0"),
                    "name": project, "versionName": "0", "file": format!("mods/{name}.jar"), "size": content.len(),
                    "sha512": hash::<Sha512>(content), "reason": reason, "enabled": file == "old.jar" })
            };
            // The first of the list says nothing about another mod.
            let zoom = entry(
                "zoom",
                "zoom",
                "a mod that zooms",
                Reason::Dependency { id: "lamps".into() },
            );
            let known = known
                .clone()
                .map(|reason| entry("sodium", "old", old_sodium().1, reason));
            let content: Vec<Value> = iter::once(zoom).chain(known).collect();
            let lock = json!({ "schema": 1, "content": content });
            fs::write(root_of(&trial).join("content.lock.json"), lock.to_string()).unwrap();
            assert_eq!(trial.add("iris").await.state, TaskState::Finished);
            assert_eq!(
                trial.names(),
                ["iris.jar", "old.jar.disabled", "sodium.jar"]
            );
            let lock = Lock::read(&root_of(&trial)).unwrap();
            let sodium = lock.mods().find(|one| one.project == "sodium").unwrap();
            assert_eq!(
                (&sodium.reason, sodium.file.as_str()),
                (&expected, "mods/sodium.jar")
            );
        }
    }
}

#[tokio::test]
async fn a_file_that_has_given_way_says_nothing_about_the_library_in_use() {
    let fog = ("fog", "a mod with fog", needs("sodium"));
    let trial = Trial::new(&[iris(), sodium(), fog], &[]);
    // It came with Iris, and the player has turned it off since. The old file was there before.
    trial.add("iris").await;
    trial
        .core
        .change_mods("modded", vec!["sodium.jar".to_owned()], ModChange::TurnOff)
        .await
        .unwrap();
    let reason = || {
        let lock = Lock::read(&root_of(&trial)).unwrap();
        let sodium = lock.mods().find(|one| one.project == "sodium").unwrap();
        sodium.reason.clone()
    };
    let before = reason();
    assert_eq!(before, Reason::Dependency { id: "iris".into() });
    fs::write(trial.mods().join("old.jar.disabled"), old_sodium().1).unwrap();
    let known = [("26.3", old_sodium()), ("26.4.1", sodium())].map(|(game, one)| {
        let mut there = build(&trial.server, &one);
        there["game_versions"] = json!([game]);
        let hash = there["files"][0]["hashes"]["sha512"].as_str().unwrap();
        (hash.to_owned(), there)
    });
    let known = Value::Object(known.into_iter().collect());
    says(&trial.server, "/v2/version_files", known);
    assert_eq!(trial.add("fog").await.state, TaskState::Finished);
    assert_eq!(reason(), before);
    assert_eq!(
        trial.names(),
        ["fog.jar", "iris.jar", "old.jar.disabled", "sodium.jar"]
    );
}

#[tokio::test]
async fn nothing_is_turned_off_when_the_last_plan_brings_nothing_for_it() {
    // Only the newest build of "base" needs "extra". The old "lib" stays, because nothing fits, and names another one.
    let both = json!([needs("lib")[0], needs("base")[0]]);
    let (wanted, base, extra) = (
        ("wanted", "a mod", both),
        ("base", "the newest", needs("extra")),
        ("extra", "new", json!([])),
    );
    let lib = (
        "lib",
        "an old lib",
        json!([{ "project_id": "base", "version_id": "base0", "dependency_type": "required" }]),
    );
    let old_extra = ("extra", "an old extra", json!([]));
    let there = [
        ("lib-old.jar", lib.clone()),
        ("extra-old.jar", old_extra.clone()),
    ];
    let trial = Trial::new(&[wanted, base.clone(), extra, lib.clone()], &there);
    are_known_for(&trial, "26.3", &[lib.clone(), old_extra]);
    says(&trial.server, "/v2/project/lib/version", json!([]));
    let mut before = build(&trial.server, &("base", "the one before", json!([])));
    before["id"] = "base0".into();
    before["files"][0]["url"] = trial.server.url("/base0.jar").into();
    trial
        .server
        .serve("/base0.jar", [Answer::status(200).body("the one before")]);
    before["date_published"] = "2026-11-01T00:00:00Z".into();
    let builds = json!([build(&trial.server, &base), before]);
    says(&trial.server, "/v2/project/base/version", builds);

    let plan = trial.plan("wanted").await.unwrap();
    assert_eq!((plan.brings, plan.replaces.len()), (vec!["BASE".into()], 0));
    assert_eq!(trial.add("wanted").await.state, TaskState::Finished);
    assert_eq!(
        trial.names(),
        ["base.jar", "extra-old.jar", "lib-old.jar", "wanted.jar"]
    );
}

#[tokio::test]
async fn a_library_for_another_version_stays_when_no_build_fits() {
    let trial = Trial::new(&[iris(), sodium()], &[("old.jar", old_sodium())]);
    are_known_for(&trial, "26.3", &[old_sodium()]);
    let mut other = build(&trial.server, &old_sodium());
    other["game_versions"] = json!(["26.3"]);
    let answers = [json!([]), json!([other])];
    let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
    trial.server.serve("/v2/project/sodium/version", answers);

    let plan = trial.plan("iris").await.unwrap();
    assert_eq!(
        (plan.brings.len(), plan.replaces.len(), plan.problems.len()),
        (0, 0, 0)
    );
    assert_eq!(trial.add("iris").await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["iris.jar", "old.jar"]);
}

#[tokio::test]
async fn a_library_that_the_source_no_longer_has_stays() {
    let fog = ("fog", "a mod with fog", needs("sodium"));
    let trial = Trial::new(&[iris(), sodium(), fog], &[]);
    trial.add("iris").await;
    // Only the lockfile says what it is.
    trial.knows(&[]);
    let plan = trial.plan("fog").await.unwrap();
    assert_eq!((plan.brings.len(), plan.replaces.len()), (0, 0));
    assert_eq!(trial.add("fog").await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["fog.jar", "iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn a_mod_for_another_version_stays_when_the_player_adds_it() {
    let trial = Trial::new(&[sodium()], &[("old.jar", old_sodium())]);
    are_known_for(&trial, "26.3", &[old_sodium()]);
    let task = trial.add("sodium").await;
    assert_eq!(&*task.stage, "It is in this instance already");
    assert_eq!(trial.names(), ["old.jar"]);
}

#[tokio::test]
async fn a_library_that_the_game_has_open_does_not_give_way() {
    let trial = Trial::new(&[iris(), sodium()], &[("old.jar", old_sodium())]);
    are_known_for(&trial, "26.3", &[old_sodium()]);
    let game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    let error = error_of(trial.add("iris").await);
    assert_eq!(error.code, ErrorCode::GameRunning);
    assert_eq!(trial.names(), ["old.jar"]);
    drop(game);
    assert_eq!(trial.add("iris").await.state, TaskState::Finished);
}

#[tokio::test]
async fn a_mod_that_is_there_is_left_as_it_is() {
    let trial = Trial::new(&[sodium()], &[("sodium.jar", sodium())]);

    let task = trial.add("sodium").await;

    assert_eq!(&*task.stage, "It is in this instance already");
    assert_eq!(trial.names(), ["sodium.jar"]);
}

#[tokio::test]
async fn a_file_that_is_not_the_right_one_keeps_all_of_them_out() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    // As long as the right one, and with another content.
    let other = Answer::status(200).body("a dog");
    trial.server.serve("/sodium.jar", [other]);

    let error = error_of(trial.add("iris").await);

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(
        error.message.ends_with("Nothing was added."),
        "{}",
        error.message
    );
    assert_eq!(trial.names(), Vec::<String>::new());
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn a_problem_waits_for_the_word_of_the_player() {
    let against = json!([{ "project_id": "enemy", "dependency_type": "incompatible" }]);
    let enemy: Mod = ("enemy", "an enemy", json!([]));
    let mods = [("top", "a top", against), enemy.clone()];
    let trial = Trial::new(&mods, &[("enemy.jar", enemy)]);

    let plan = trial.plan("top").await.unwrap();
    let problem = ModProblem::Incompatible {
        one: named("enemy"),
        other: named("top"),
    };
    assert_eq!(plan.problems, [problem]);
    let error = error_of(trial.add("top").await);
    assert_eq!(error.message, say("mods.changed"));
    assert_eq!(trial.names(), ["enemy.jar"]);

    let id = trial.begin("top", true).await;
    assert_eq!(trial.end_of(id).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["enemy.jar", "top.jar"]);
}

#[tokio::test]
async fn two_mods_at_the_same_time_share_their_library() {
    let other: Mod = ("other", "one more", needs("sodium"));
    let trial = Trial::new(&[iris(), other, sodium()], &[]);
    // From the second question on, Modrinth knows the file that the first mod has brought.
    trial.knows_sodium();

    let (one, two) = tokio::join!(trial.begin("iris", false), trial.begin("other", false));
    for id in [one, two] {
        assert_eq!(trial.end_of(id).await.state, TaskState::Finished);
    }

    assert_eq!(trial.names(), ["iris.jar", "other.jar", "sodium.jar"]);
    let asked = trial.server.requests();
    let fetched = asked.iter().filter(|one| one.path == "/sodium.jar");
    assert_eq!(fetched.count(), 1);
}

#[tokio::test]
async fn a_failed_mod_stays_in_the_list_when_another_one_begins() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.server.serve("/sodium.jar", [Answer::status(404)]);
    let failed = trial.add("iris").await.id;

    trial
        .server
        .serve("/sodium.jar", [Answer::status(200).body("a mod")]);
    trial.add("sodium").await;
    assert!(
        trial
            .core
            .tasks()
            .list()
            .iter()
            .any(|task| task.id == failed)
    );

    // The next try of the same mod takes its place.
    trial.knows_sodium();
    trial.add("iris").await;
    assert!(
        trial
            .core
            .tasks()
            .list()
            .iter()
            .all(|task| task.id != failed)
    );
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn nothing_begins_for_a_vanilla_instance_or_beside_a_copy() {
    let trial = Trial::new(&[sodium()], &[]);
    let _copy = trial.core.busy.begin("modded", InstanceWork::Copy).ok();
    let begun = trial.core.add_mod("modded", "sodium", false).await;
    assert_eq!(begun.unwrap(), Begun::InTheWay(InstanceWork::Copy));

    let file = root_of(&trial).join("instance.json");
    let kept = json!({ "schema": 1, "name": "Modded", "game": { "version": "26.4.1", "type": "release" } });
    fs::write(file, kept.to_string()).unwrap();
    let error = trial.plan("sodium").await.unwrap_err();
    assert_eq!(error.message, say("mods.no-loader"));
}

#[tokio::test]
async fn a_mod_that_is_cancelled_leaves_nothing() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    let half = Answer::status(200).body("a mod").stall_after(2);
    trial.server.serve("/sodium.jar", [half]);
    let id = trial.begin("iris", false).await;
    let began = Instant::now();
    while trial.server.requests_for("/sodium.jar").is_empty() {
        assert!(began.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    trial.core.tasks().cancel(id);

    assert_eq!(trial.end_of(id).await.state, TaskState::Cancelled);
    assert_eq!(trial.names(), Vec::<String>::new());
    assert!(trial.is_nothing_aside());
}

/// Which mods the lockfile names: the file, why it is there and whether it is on.
pub(crate) fn locked(trial: &Trial) -> Vec<(String, Reason, bool)> {
    let lock = Lock::read(&root_of(trial)).unwrap();
    let entries = lock.content.into_iter();
    entries
        .map(|one| (one.file, one.reason, one.enabled))
        .collect()
}

pub(crate) fn needed_by(id: &str) -> Reason {
    Reason::Dependency { id: id.into() }
}

#[tokio::test]
async fn the_lockfile_says_what_came_and_why() {
    let trial = Trial::new(&[iris(), sodium()], &[]);

    trial.add("iris").await;

    let lock = Lock::read(&root_of(&trial)).unwrap();
    let sodium = lock.content.iter().find(|one| one.project == "sodium");
    let sodium = sodium.unwrap();
    let names = [&sodium.version, &sodium.name, &sodium.version_name];
    assert_eq!(names, ["sodium1", "SODIUM", "1"]);
    let hash = hash::<Sha512>("a mod");
    assert_eq!((sodium.size, &sodium.sha512), (5, &hash));
    let expected = [
        ("mods/sodium.jar".into(), needed_by("iris"), true),
        ("mods/iris.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);

    // Now the player wants the library itself.
    let task = trial.add("sodium").await;
    assert_eq!(&*task.stage, "It is in this instance already");
    assert_eq!(locked(&trial)[0].1, Reason::User);
}

#[tokio::test]
async fn a_mod_that_is_turned_on_again_is_on_in_the_lockfile() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("sodium").await;
    // By hand, with another name.
    let off = trial.mods().join("mine.jar.disabled");
    fs::rename(trial.mods().join("sodium.jar"), off).unwrap();
    trial.knows_sodium();

    trial.add("iris").await;

    assert_eq!(trial.names(), ["iris.jar", "mine.jar"]);
    let expected = [
        // It is there because of the player still.
        ("mods/mine.jar".into(), Reason::User, true),
        ("mods/iris.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);
}

#[tokio::test]
async fn a_file_put_there_by_hand_joins_the_lockfile_when_it_is_turned_on() {
    let trial = Trial::new(&[iris(), sodium()], &[("my-sodium.jar.disabled", sodium())]);

    trial.add("iris").await;

    let expected = [
        ("mods/my-sodium.jar".into(), Reason::User, true),
        ("mods/iris.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);
}

#[tokio::test]
async fn a_lockfile_that_cannot_be_written_keeps_the_mods_out() {
    let trial = Trial::new(&[iris(), sodium()], &[("off.jar.disabled", sodium())]);
    // A folder with this name is no file, and cannot be replaced by one.
    let file = root_of(&trial).join("content.lock.json.tmp");
    fs::create_dir_all(file.join("in the way")).unwrap();

    let error = error_of(trial.add("iris").await);

    assert!(error.message.ends_with("Nothing was added."));
    assert_eq!(trial.names(), ["off.jar.disabled"]);
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn an_empty_instance_is_rebuilt_from_its_lockfile() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    // One of them is off, and the player has written that down as the launcher does.
    let file = root_of(&trial).join(super::super::lock::FILE);
    let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    kept["content"][0]["enabled"] = json!(false);
    fs::write(&file, kept.to_string()).unwrap();
    fs::remove_dir_all(root_of(&trial).join(".minecraft")).unwrap();
    let before = fs::read(&file).unwrap();
    let restore = || async {
        let begun = trial.core.restore_mods("modded").unwrap();
        trial.end_of(begun.task().expect("it begins")).await
    };

    trial.knows(&[iris(), sodium()]);
    let task = restore().await;
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.stage, "Every mod is back");
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar.disabled"]);
    assert_eq!(fs::read(trial.mods().join("iris.jar")).unwrap(), b"shaders");
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(trial.is_nothing_aside());

    // A file with another name is there, and one that the player has put in its place is theirs.
    let other = trial.mods().join("other name.jar");
    fs::rename(trial.mods().join("iris.jar"), other).unwrap();
    fs::write(trial.mods().join("sodium.jar.disabled"), "my own").unwrap();
    assert_eq!(&*restore().await.stage, "No mod was missing");
    assert_eq!(trial.names(), ["other name.jar", "sodium.jar.disabled"]);
}

#[tokio::test]
async fn nothing_is_brought_back_when_modrinth_has_not_all_of_it() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    fs::remove_dir_all(trial.mods()).unwrap();
    trial.knows_sodium();

    let begun = trial.core.restore_mods("modded").unwrap();
    let error = error_of(trial.end_of(begun.task().unwrap()).await);

    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(error.message.contains(": IRIS."), "{}", error.message);
    assert!(!trial.mods().exists());
}

#[tokio::test]
async fn the_mods_that_are_there_are_known_by_their_projects() {
    let hand: Mod = ("hand", "by hand", json!([]));
    let trial = Trial::new(&[iris(), sodium()], &[("hand.jar.disabled", hand)]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    trial.add("iris").await;
    let there = || async { trial.core.mods_there("modded").await.unwrap() };
    assert_eq!(there().await, ["hand", "iris", "sodium"]);

    // The lockfile knows its own without Modrinth.
    let gone = Answer::status(500);
    trial.server.serve("/v2/version_files", [gone]);
    // Another question than before, whose answer is not kept.
    fs::remove_file(trial.mods().join("mine.jar")).unwrap();
    assert_eq!(there().await, ["iris", "sodium"]);
    fs::remove_file(trial.mods().join("iris.jar")).unwrap();
    assert_eq!(there().await, ["sodium"]);

    // A damaged one says nothing, and the files are asked about.
    fs::write(root_of(&trial).join(super::super::lock::FILE), "{").unwrap();
    trial.knows_sodium();
    assert_eq!(there().await, ["sodium"]);
}

/// Turns a mod off by hand, or gives its file another name.
pub(crate) fn renamed(trial: &Trial, from: &str, to: &str) {
    fs::rename(trial.mods().join(from), trial.mods().join(to)).unwrap();
}

#[tokio::test]
async fn a_library_that_the_player_adds_is_theirs() {
    let base: Mod = ("base", "a base", json!([]));
    let sodium: Mod = ("sodium", "a mod", needs("base"));
    let trial = Trial::new(&[iris(), sodium.clone(), base], &[]);
    trial.add("iris").await;
    trial.knows(&[iris(), sodium]);
    let reason_of = |project: &str| {
        let lock = Lock::read(&root_of(&trial)).unwrap();
        let mut content = lock.content.into_iter();
        content.find(|one| one.project == project).unwrap().reason
    };
    assert_eq!(reason_of("sodium"), needed_by("iris"));

    // It is there, and something that it needs is not.
    fs::remove_file(trial.mods().join("base.jar")).unwrap();
    trial.add("sodium").await;
    assert_eq!(trial.names(), ["base.jar", "iris.jar", "sodium.jar"]);
    assert_eq!(reason_of("sodium"), Reason::User);
    assert_eq!(reason_of("base"), needed_by("sodium"));
}

#[tokio::test]
async fn a_library_that_is_off_is_theirs_too_when_they_add_it() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("iris").await;
    renamed(&trial, "sodium.jar", "sodium.jar.disabled");
    trial.knows_sodium();

    trial.add("sodium").await;

    let sodium = ("mods/sodium.jar".into(), Reason::User, true);
    assert_eq!(locked(&trial)[0], sodium);
}

#[tokio::test]
async fn a_mod_that_was_turned_off_by_hand_is_off_in_the_lockfile_after_the_next_change() {
    let other: Mod = ("other", "one more", json!([]));
    let trial = Trial::new(&[sodium(), other], &[]);
    trial.add("sodium").await;
    renamed(&trial, "sodium.jar", "sodium.jar.disabled");

    trial.add("other").await;

    let expected = [
        ("mods/sodium.jar".into(), Reason::User, false),
        ("mods/other.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);
}

#[tokio::test]
async fn a_file_that_took_the_place_of_a_mod_takes_its_entry_when_it_is_turned_on() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("sodium").await;
    fs::remove_file(trial.mods().join("sodium.jar")).unwrap();
    fs::write(trial.mods().join("old.jar.disabled"), "an older one").unwrap();
    trial.knows(&[("sodium", "an older one", json!([]))]);

    trial.add("iris").await;

    let lock = Lock::read(&root_of(&trial)).unwrap();
    let entry = lock.content.iter().find(|one| one.project == "sodium");
    let entry = entry.unwrap();
    let hash = hash::<Sha512>("an older one");
    assert_eq!((&*entry.file, &entry.sha512), ("mods/old.jar", &hash));
    assert_eq!(entry.size, 12);
}

#[tokio::test]
async fn a_name_that_the_lockfile_cannot_hold_does_not_damage_it() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("sodium").await;
    renamed(&trial, "sodium.jar", "so\u{200b}dium.jar");
    trial.add("iris").await;
    let expected = [
        ("mods/sodium.jar".into(), Reason::User, true),
        ("mods/iris.jar".into(), Reason::User, true),
    ];
    assert_eq!(locked(&trial), expected);

    // One that the player has put there has no entry.
    let there = [("so\u{200b}dium.jar.disabled", sodium())];
    let trial = Trial::new(&[iris(), sodium()], &there);
    trial.add("iris").await;
    assert_eq!(trial.names(), ["iris.jar", "so\u{200b}dium.jar"]);
    assert_eq!(locked(&trial).len(), 1);
}

#[tokio::test]
async fn a_file_that_only_the_lockfile_knows_is_not_turned_on() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    trial.add("sodium").await;
    fs::remove_file(trial.mods().join("sodium.jar")).unwrap();
    fs::write(trial.mods().join("strange.jar.disabled"), "strange").unwrap();
    let file = root_of(&trial).join(super::super::lock::FILE);
    let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    kept["content"][0]["sha512"] = json!(hash::<Sha512>("strange"));
    fs::write(&file, kept.to_string()).unwrap();

    trial.add("iris").await;

    let names = ["iris.jar", "sodium.jar", "strange.jar.disabled"];
    assert_eq!(trial.names(), names);
}
