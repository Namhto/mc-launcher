use std::fs;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mc_launcher_test_server::{Answer, Server};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sha2::Sha512;
use tempfile::TempDir;

use super::*;
use crate::busy::{Begun, InstanceWork};
use crate::content::plan::ModProblem;
use crate::event::Event;
use crate::store::DataFolder;
use crate::task::{Task, TaskState};
use crate::{Core, Outside};

/// A mod that the stand-in for Modrinth has: its project, the content of its file, and what it says of others.
type Mod = (&'static str, &'static str, Value);

/// A core with an instance "modded" beside a stand-in for Modrinth.
struct Trial {
    server: Server,
    core: Core,
    root: TempDir,
    _events: mpsc::Receiver<Event>,
}

fn hash<D: Digest>(content: &str) -> String {
    let hash = D::digest(content.as_bytes());
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn needs(project: &str) -> Value {
    json!([{ "project_id": project, "dependency_type": "required" }])
}

fn build(server: &Server, (id, content, others): &Mod) -> Value {
    let hashes = json!({ "sha1": hash::<Sha1>(content), "sha512": hash::<Sha512>(content) });
    let file = json!({ "url": server.url(&format!("/{id}.jar")), "filename": format!("{id}.jar"),
        "size": content.len(), "hashes": hashes });
    json!({ "id": format!("{id}1"), "project_id": id, "version_number": "1", "version_type": "release",
        "date_published": "2026-12-01T00:00:00Z", "game_versions": [], "files": [file],
        "dependencies": others })
}

fn says(server: &Server, path: &str, answer: Value) {
    server.serve(path, [Answer::status(200).body(answer.to_string())]);
}

impl Trial {
    /// `there` are the mods in the folder that Modrinth knows, with the names of their files.
    fn new(mods: &[Mod], there: &[(&str, Mod)]) -> Self {
        let server = Server::start();
        for one in mods {
            let (id, content, _) = one;
            says(
                &server,
                &format!("/v2/project/{id}"),
                json!({ "id": id, "slug": id,
                "title": id.to_uppercase(), "description": "", "downloads": 1, "game_versions": [],
                "updated": "2026-12-01T00:00:00Z" }),
            );
            let builds = json!([build(&server, one)]);
            says(&server, &format!("/v2/project/{id}/version"), builds);
            server.serve(&format!("/{id}.jar"), [Answer::status(200).body(*content)]);
        }
        let known = there.iter();
        let known = known.map(|(_, one)| (hash::<Sha512>(one.1), build(&server, one)));
        says(&server, "/v2/version_files", Value::Object(known.collect()));

        let root = tempfile::tempdir().unwrap();
        let mut outside = Outside::default();
        outside.net.http_to_this_computer = true;
        outside.net.tries = 1;
        outside.content.modrinth = server.url("/v2");
        outside.content.hosts = vec!["127.0.0.1".into()];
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
        let known = json!({ hash::<Sha512>("a mod"): build(&self.server, &sodium()) });
        says(&self.server, "/v2/version_files", known);
    }

    fn mods(&self) -> PathBuf {
        root_of(self).join(".minecraft/mods")
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(self.mods()).unwrap().flatten();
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
    async fn end_of(&self, id: u32) -> Task {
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

    async fn add(&self, project: &str) -> Task {
        let id = self.begin(project, false).await;
        self.end_of(id).await
    }

    fn is_nothing_aside(&self) -> bool {
        let aside = fs::read_dir(self.root.path().join(MODS));
        aside.map_or(true, |mut left| left.next().is_none())
    }
}

fn root_of(trial: &Trial) -> PathBuf {
    trial.root.path().join("instances/modded")
}

fn error_of(task: Task) -> Error {
    match task.state {
        TaskState::Failed(error) => error,
        other => panic!("{other:?}"),
    }
}

fn iris() -> Mod {
    ("iris", "shaders", needs("sodium"))
}

fn sodium() -> Mod {
    ("sodium", "a mod", json!([]))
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
        one: "ENEMY".into(),
        other: "TOP".into(),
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
