use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};

use super::*;
use crate::busy::InstanceWork;
use crate::content::about::tests::a_mod;
use crate::content::add::tests::{
    Mod, Trial, are_known_for, build, error_of, is_vanilla, loader_of, named, needs, old_sodium,
    root_of, says, sodium,
};
use crate::content::lock::{Lock, Reason};
use crate::error::ErrorCode;
use crate::loader::LoaderKind;
use crate::task::{Task, TaskState};

pub(crate) fn iris() -> Mod {
    (PROJECT, "shaders", needs("sodium"))
}

/// An instance without a mod loader, whose version of the game Fabric supports. Modrinth has Iris and Sodium.
fn vanilla() -> Trial {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    is_vanilla(&trial, &["26.4.1"]);
    trial
}

async fn plan(trial: &Trial) -> IrisPlan {
    trial.core.plan_iris("modded").await.unwrap()
}

async fn comes(trial: &Trial) -> IrisComes {
    match plan(trial).await {
        IrisPlan::Ready(comes) => comes,
        other => panic!("{other:?}"),
    }
}

async fn add(trial: &Trial, despite: bool) -> Task {
    let begun = trial.core.add_iris("modded", despite).await;
    trial.end_of(begun.unwrap().task().unwrap()).await
}

async fn has_iris(trial: &Trial) -> bool {
    trial.core.has_iris("modded").await.unwrap()
}

/// From now on this is what Modrinth has of a mod for the instance.
fn has_builds(trial: &Trial, (project, ..): &Mod, builds: Value) {
    says(
        &trial.server,
        &format!("/v2/project/{project}/version"),
        builds,
    );
}

#[tokio::test]
async fn a_vanilla_instance_gets_fabric_iris_and_sodium_in_one_step() {
    let trial = vanilla();
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    assert!(!has_iris(&trial).await);

    let expected = IrisComes {
        adds_fabric: true,
        mods: vec!["Iris".into(), "SODIUM".into()],
        bytes: ("shaders".len() + "a mod".len()) as u64,
        wakes: 1,
        replaced: vec![],
        problems: vec![],
    };
    assert_eq!(comes(&trial).await, expected);
    assert_eq!(
        (loader_of(&trial), trial.names()),
        (None, vec!["mine.jar".into()])
    );

    let task = add(&trial, false).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: adding Iris");
    assert_eq!(
        &*task.stage,
        "Added. Shader packs work from the next start of the game on."
    );
    let of = task.instance.unwrap();
    assert_eq!(
        (of.work, of.project.as_deref()),
        (InstanceWork::Mods, Some(PROJECT))
    );
    assert_eq!(loader_of(&trial).as_deref(), Some("0.20.1"));
    assert_eq!(
        trial.names(),
        [&format!("{PROJECT}.jar"), "mine.jar", "sodium.jar"]
    );
    assert!(has_iris(&trial).await);
    assert_eq!(plan(&trial).await, IrisPlan::There);
    // Iris is what the player wanted, and Sodium goes when nothing needs it.
    let lock = Lock::read(&root_of(&trial)).unwrap();
    let why: Vec<_> = lock
        .mods()
        .map(|one| (&*one.project, one.reason.clone()))
        .collect();
    let id = PROJECT.to_owned();
    assert_eq!(
        why,
        [
            ("sodium", Reason::Dependency { id }),
            (PROJECT, Reason::User)
        ]
    );
}

#[tokio::test]
async fn an_instance_with_fabric_keeps_its_loader() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();

    let comes = comes(&trial).await;
    assert_eq!((comes.adds_fabric, comes.wakes), (false, 0));
    add(&trial, false).await;

    assert!(has_iris(&trial).await);
    // Nobody asked Fabric for one.
    let asked = trial.server.requests();
    assert!(asked.iter().all(|one| !one.path.starts_with("/fabric")));
}

#[tokio::test]
async fn what_has_no_build_for_the_version_is_named() {
    let trial = vanilla();
    // It has builds for other versions, and the second question is for which.
    let mut other = build(&trial.server, &sodium());
    other["game_versions"] = json!(["26.3"]);
    let answers = [json!([]), json!([other])].map(|all| Answer::status(200).body(all.to_string()));
    trial.server.serve("/v2/project/sodium/version", answers);
    assert_eq!(plan(&trial).await, IrisPlan::NoBuild(vec!["SODIUM".into()]));
    let error = error_of(add(&trial, true).await);
    assert!(error.message.contains("SODIUM has no build"), "{error}");
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));

    let trial = vanilla();
    has_builds(&trial, &iris(), json!([]));
    assert_eq!(plan(&trial).await, IrisPlan::NoBuild(vec!["Iris".into()]));

    // Whoever asks for it all the same gets nothing of it.
    let error = error_of(add(&trial, true).await);
    assert!(error.message.contains("has no build"), "{error}");
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));
}

#[tokio::test]
async fn a_version_that_fabric_does_not_run_with_is_told() {
    let trial = Trial::new(&[iris(), sodium()], &[]);
    is_vanilla(&trial, &["26.3"]);
    assert_eq!(plan(&trial).await, IrisPlan::NoFabric);
    assert!(matches!(
        add(&trial, true).await.state,
        TaskState::Failed(_)
    ));
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));
}

#[tokio::test]
async fn iris_that_the_player_put_there_counts_when_it_is_loaded() {
    let trial = Trial::new(&[], &[]);
    let file = trial.mods().join("my-shaders.jar");
    fs::write(
        &file,
        a_mod(r#"{ "schemaVersion": 1, "id": "iris", "version": "1.9" }"#),
    )
    .unwrap();
    assert!(has_iris(&trial).await);
    assert_eq!(plan(&trial).await, IrisPlan::There);

    let off = trial.mods().join("my-shaders.jar.disabled");
    fs::rename(&file, &off).unwrap();
    assert!(!has_iris(&trial).await);
    fs::rename(&off, &file).unwrap();
    is_vanilla(&trial, &["26.4.1"]);
    assert!(!has_iris(&trial).await);
}

#[tokio::test]
async fn mods_that_are_in_a_vanilla_instance_already_get_fabric_alone() {
    let there = [("iris.jar", iris()), ("sodium.jar", sodium())];
    let trial = Trial::new(&[iris(), sodium()], &there);
    is_vanilla(&trial, &["26.4.1"]);
    are_known_for(&trial, "26.4.1", &[iris(), sodium()]);
    let comes = comes(&trial).await;
    // Sodium is the other one that loads from then on.
    assert_eq!((comes.adds_fabric, comes.bytes, comes.wakes), (true, 0, 1));
    assert_eq!(comes.mods, Vec::<String>::new());

    assert_eq!(add(&trial, false).await.state, TaskState::Finished);

    assert_eq!(loader_of(&trial).as_deref(), Some("0.20.1"));
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_unfinished_iris_waits_for_the_word_of_the_player() {
    let trial = vanilla();
    let mut beta = build(&trial.server, &iris());
    beta["version_type"] = json!("beta");
    has_builds(&trial, &iris(), json!([beta]));

    let needed = NamedMod {
        project: PROJECT.into(),
        name: "Iris".into(),
    };
    let problem = ModProblem::Unfinished {
        needed,
        stage: Stage::Beta,
    };
    assert_eq!(comes(&trial).await.problems, [problem]);

    let error = error_of(add(&trial, false).await);
    assert_eq!(error.message, say("iris.changed"));
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));
    assert_eq!(add(&trial, true).await.state, TaskState::Finished);
    assert!(has_iris(&trial).await);
}

#[tokio::test]
async fn a_mod_that_does_not_go_with_it_is_told_before() {
    let against = json!([{ "project_id": "sodium", "dependency_type": "incompatible" }]);
    let lamps: Mod = ("lamps", "lamps", against);
    let mods = [iris(), sodium(), lamps.clone()];
    let trial = Trial::new(&mods, &[("lamps.jar", lamps)]);
    is_vanilla(&trial, &["26.4.1"]);

    let problem = ModProblem::Incompatible {
        one: named("lamps"),
        other: named("sodium"),
    };
    assert_eq!(comes(&trial).await.problems, [problem]);
    error_of(add(&trial, false).await);
    assert_eq!(
        (loader_of(&trial), trial.names()),
        (None, vec!["lamps.jar".into()])
    );
    assert_eq!(add(&trial, true).await.state, TaskState::Finished);
    assert_eq!(trial.names().len(), 3);
}

/// Begins to add Iris, chooses another version of the loader while Sodium is on its way, and waits for the end.
async fn choose_a_loader_meanwhile(trial: &Trial) -> Task {
    let is_chosen = Arc::new(AtomicBool::new(false));
    let sodium = Answer::status(200).body("a mod").once(&is_chosen);
    trial.server.serve("/sodium.jar", [sodium]);
    let begun = trial.core.add_iris("modded", false).await;
    let limit = Instant::now() + Duration::from_secs(20);
    while trial.server.requests_for("/sodium.jar").is_empty() {
        assert!(Instant::now() < limit, "nobody asks for Sodium");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(loader_of(trial), None);
    let chosen = Loader {
        kind: LoaderKind::Fabric,
        version: "0.19.3".into(),
    };
    let change = crate::InstanceChange::Loader(Some(chosen));
    trial.core.change_instance("modded", change).unwrap();
    is_chosen.store(true, Ordering::SeqCst);
    trial.end_of(begun.unwrap().task().unwrap()).await
}

#[tokio::test]
async fn a_loader_that_the_player_has_chosen_since_stays() {
    use std::os::windows::fs::OpenOptionsExt;

    let trial = vanilla();
    let task = choose_a_loader_meanwhile(&trial).await;
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(loader_of(&trial).as_deref(), Some("0.19.3"));

    // It stays as well when nothing is added in the end.
    let trial = vanilla();
    let lock = root_of(&trial).join("content.lock.json");
    fs::write(&lock, json!({ "schema": 1, "content": [] }).to_string()).unwrap();
    let open = fs::File::options().read(true).share_mode(1).open(&lock);
    error_of(choose_a_loader_meanwhile(&trial).await);
    drop(open.unwrap());
    assert_eq!(loader_of(&trial).as_deref(), Some("0.19.3"));
    assert_eq!(trial.names().len(), 0);
}

#[tokio::test]
async fn what_says_that_it_is_iris_is_counted_unless_modrinth_says_so_too() {
    let trial = vanilla();
    let about = r#"{ "schemaVersion": 1, "id": "iris", "version": "1.9" }"#;
    fs::write(trial.mods().join("strange.jar"), a_mod(about)).unwrap();
    let comes = comes(&trial).await;
    assert_eq!((comes.mods.len(), comes.wakes), (2, 1));
}

#[tokio::test]
async fn iris_that_is_turned_off_is_turned_on_also_when_no_build_is_listed() {
    let trial = Trial::new(&[iris(), sodium()], &[("iris.jar.disabled", iris())]);
    has_builds(&trial, &iris(), json!([]));
    are_known_for(&trial, "26.4.1", &[iris()]);
    assert_eq!(comes(&trial).await.mods, ["Iris", "SODIUM"]);
    assert_eq!(add(&trial, false).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_iris_for_another_version_does_not_hide_that_there_is_no_build() {
    let no_build = IrisPlan::NoBuild(vec!["Iris".into()]);
    let trial = Trial::new(&[iris(), sodium()], &[("iris.jar.disabled", iris())]);
    has_builds(&trial, &iris(), json!([]));
    are_known_for(&trial, "26.3", &[iris()]);
    assert_eq!(plan(&trial).await, no_build);
    error_of(add(&trial, true).await);
    assert_eq!(trial.names(), ["iris.jar.disabled"]);

    let trial = Trial::new(&[iris(), sodium()], &[("iris.jar", iris())]);
    is_vanilla(&trial, &["26.4.1"]);
    has_builds(&trial, &iris(), json!([]));
    are_known_for(&trial, "26.3", &[iris()]);
    assert_eq!(plan(&trial).await, no_build);
    error_of(add(&trial, true).await);
    assert_eq!(loader_of(&trial), None);
}

#[tokio::test]
async fn iris_does_not_come_when_what_it_needs_is_gone() {
    // Modrinth does not know Sodium at all.
    let trial = Trial::new(&[iris()], &[]);
    assert_eq!(plan(&trial).await, IrisPlan::NoBuild(vec!["Iris".into()]));
}

#[tokio::test]
async fn an_instance_stays_vanilla_when_not_all_of_it_comes() {
    use std::os::windows::fs::OpenOptionsExt;

    let trial = vanilla();
    trial.server.serve("/sodium.jar", [Answer::status(404)]);
    let error = error_of(add(&trial, false).await);
    assert!(error.message.ends_with("Nothing was added."), "{error}");
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));

    // The files are there, and nobody can write them down.
    let trial = vanilla();
    let lock = root_of(&trial).join("content.lock.json");
    fs::write(&lock, json!({ "schema": 1, "content": [] }).to_string()).unwrap();
    let open = fs::File::options().read(true).share_mode(1).open(&lock);
    let error = error_of(add(&trial, false).await);
    drop(open.unwrap());
    assert_ne!(error.code, ErrorCode::Internal);
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));
}

pub(crate) fn old_iris() -> Mod {
    (PROJECT, "shaders of before", json!([]))
}

#[tokio::test]
async fn an_iris_for_another_version_gives_way_to_one_that_fits() {
    // In a Vanilla instance it would load from now on. It has the name that the new one brings.
    let name = format!("{PROJECT}.jar");
    let there = [(name.as_str(), old_iris()), ("old.jar", old_sodium())];
    let trial = Trial::new(&[iris(), sodium()], &there);
    is_vanilla(&trial, &["26.4.1"]);
    are_known_for(&trial, "26.3", &[old_iris(), old_sodium()]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    let seen = comes(&trial).await;
    assert_eq!(seen.mods, ["Iris", "SODIUM"]);
    assert_eq!(seen.replaced, ["Iris", "SODIUM"]);
    assert_eq!(seen.bytes, ("shaders".len() + "a mod".len()) as u64);
    // Those that are turned off do not load.
    assert_eq!(seen.wakes, 1);

    assert_eq!(add(&trial, false).await.state, TaskState::Finished);
    let off = format!("{name}.disabled");
    assert_eq!(
        trial.names(),
        [&name, &off, "mine.jar", "old.jar.disabled", "sodium.jar"]
    );
    assert_eq!(fs::read(trial.mods().join(&name)).unwrap(), b"shaders");
    assert!(has_iris(&trial).await);

    // One that is off stays where it is.
    let trial = Trial::new(&[iris(), sodium()], &[("old.jar.disabled", old_iris())]);
    are_known_for(&trial, "26.3", &[old_iris()]);
    let seen = comes(&trial).await;
    assert_eq!((seen.mods.len(), seen.replaced.len()), (2, 0));
    assert_eq!(add(&trial, false).await.state, TaskState::Finished);
    assert_eq!(trial.names(), [&name, "old.jar.disabled", "sodium.jar"]);
}

#[tokio::test]
async fn all_files_of_a_mod_for_another_version_give_way_and_it_is_named_once() {
    let there = [
        ("iris-a.jar", old_iris()),
        ("iris-b.jar", old_iris()),
        ("sodium-a.jar", old_sodium()),
        ("sodium-b.jar", old_sodium()),
    ];
    let trial = Trial::new(&[iris(), sodium()], &there);
    are_known_for(&trial, "26.3", &[old_iris(), old_sodium()]);
    assert_eq!(comes(&trial).await.replaced, ["Iris", "SODIUM"]);
    assert_eq!(add(&trial, false).await.state, TaskState::Finished);
    let new = format!("{PROJECT}.jar");
    let expected = [
        new.as_str(),
        "iris-a.jar.disabled",
        "iris-b.jar.disabled",
        "sodium-a.jar.disabled",
        "sodium-b.jar.disabled",
        "sodium.jar",
    ];
    assert_eq!(trial.names(), expected);
}

#[tokio::test]
async fn what_gives_way_is_back_when_not_all_of_it_comes() {
    let trial = Trial::new(&[iris(), sodium()], &[("old.jar", old_iris())]);
    is_vanilla(&trial, &["26.4.1"]);
    are_known_for(&trial, "26.3", &[old_iris()]);
    fs::write(trial.mods().join("sodium.jar"), "of the player").unwrap();
    error_of(add(&trial, false).await);
    assert_eq!(trial.names(), ["old.jar", "sodium.jar"]);
    assert_eq!(loader_of(&trial), None);
}

#[tokio::test]
async fn a_sodium_for_another_version_does_not_hide_that_there_is_no_build() {
    for file in ["sodium.jar", "sodium.jar.disabled"] {
        let trial = Trial::new(&[iris(), sodium()], &[(file, old_sodium())]);
        is_vanilla(&trial, &["26.4.1"]);
        are_known_for(&trial, "26.3", &[old_sodium()]);
        let mut other = build(&trial.server, &old_sodium());
        other["game_versions"] = json!(["26.3"]);
        let answers = [json!([]), json!([other])];
        let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
        trial.server.serve("/v2/project/sodium/version", answers);

        let no_build = IrisPlan::NoBuild(vec!["SODIUM".into()]);
        assert_eq!(plan(&trial).await, no_build, "{file}");
        error_of(add(&trial, true).await);
        assert_eq!(
            (loader_of(&trial), trial.names()),
            (None, vec![file.into()])
        );
    }
}

#[tokio::test]
async fn a_file_that_gives_way_waits_for_the_end_of_the_game() {
    let there = [("old.jar", old_iris())];
    let trial = Trial::new(&[iris(), sodium()], &there);
    are_known_for(&trial, "26.3", &[old_iris()]);
    let game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    let error = error_of(add(&trial, false).await);
    assert_eq!(error.code, ErrorCode::GameRunning);
    // It is said before anything is fetched.
    assert!(trial.server.requests_for("/sodium.jar").is_empty());
    assert_eq!(trial.names(), ["old.jar"]);
    drop(game);
    assert_eq!(add(&trial, false).await.state, TaskState::Finished);

    // The game of a Vanilla instance has no mod open.
    let trial = Trial::new(&[iris(), sodium()], &there);
    is_vanilla(&trial, &["26.4.1"]);
    are_known_for(&trial, "26.3", &[old_iris()]);
    let _game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    assert_eq!(add(&trial, false).await.state, TaskState::Finished);
}

#[tokio::test]
async fn a_mod_that_waits_to_be_turned_off_hides_no_other_one() {
    let trial = Trial::new(&[iris(), sodium()], &[("old.jar", old_sodium())]);
    are_known_for(&trial, "26.3", &[old_sodium()]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    let game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    let old = vec!["old.jar".to_owned()];
    let turned = trial
        .core
        .change_mods("modded", old, crate::ModChange::TurnOff);
    turned.await.unwrap();
    is_vanilla(&trial, &["26.4.1"]);
    assert_eq!(comes(&trial).await.wakes, 1);
    drop(game);
}

/// The lockfile can come from somebody else.
#[tokio::test]
async fn a_lockfile_hides_no_mod_that_loads_from_now_on() {
    let evil = crate::content::add::tests::hash::<sha2::Sha512>("evil");
    let off = json!({ "file": "evil.jar", "sha512": evil, "change": "turnOff" });
    let stays_off = json!({ "file": "evil.jar.disabled", "sha512": evil, "change": "turnOff" });
    let on = json!({ "file": "evil.jar.disabled", "sha512": evil, "change": "turnOn" });
    // It waits for a file that is gone.
    let gone = crate::content::add::tests::hash::<sha2::Sha512>("gone");
    let of_another = json!({ "file": "evil.jar.disabled", "sha512": gone, "change": "turnOn" });
    let (jar, disabled) = ("evil.jar", "evil.jar.disabled");
    for (files, waiting, wakes) in [
        (&[jar][..], json!([]), 1),
        // Its place is taken, so it cannot be turned off.
        (&[jar, disabled], json!([off]), 1),
        (&[jar], json!([off, on]), 1),
        (&[disabled], json!([on]), 1),
        (&[disabled], json!([stays_off, on]), 1),
        (&[disabled], json!([stays_off]), 0),
        (&[disabled], json!([of_another]), 0),
        (&[disabled], json!([]), 0),
    ] {
        let trial = vanilla();
        for file in files {
            fs::write(trial.mods().join(file), "evil").unwrap();
        }
        let lock = json!({ "schema": 1, "content": [], "waiting": waiting });
        fs::write(root_of(&trial).join("content.lock.json"), lock.to_string()).unwrap();
        assert_eq!(comes(&trial).await.wakes, wakes, "{files:?} {waiting}");
    }
}
