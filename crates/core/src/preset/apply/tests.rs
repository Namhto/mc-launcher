use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha2::Sha512;

use super::*;
use crate::busy::InstanceWork;
use crate::content::add::tests::{
    Mod, Trial, build, error_of, hash, is_vanilla, loader_of, root_of, says,
};
use crate::content::lock::{Entry, Lock};
use crate::content::packs::PackKind;
use crate::loader::LoaderKind;
use crate::preset::plan::tests::build as a_build;
use crate::task::{Task, TaskState};

/// Three mods. The first one needs the last one.
fn three() -> [Mod; 3] {
    let needs = json!([{ "project_id": "lib", "dependency_type": "required" }]);
    [
        ("one", "first", needs),
        ("two", "second", json!([])),
        ("lib", "a library", json!([])),
    ]
}

/// Writes the preset "mine" with these entries: a project, and the build that it names.
fn preset(trial: &Trial, entries: &[(&str, Option<&str>)]) {
    preset_as(trial, "mine", entries);
}

fn preset_as(trial: &Trial, id: &str, entries: &[(&str, Option<&str>)]) {
    let entries = entries.iter().map(|(project, version)| {
        json!({ "source": "modrinth", "project": project, "version": version })
    });
    let entries: Vec<Value> = entries.collect();
    let all = json!({ "schema": 1, "name": "Mine", "loader": "fabric", "entries": entries });
    let folder = trial.root.path().join("presets");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{id}.json")), all.to_string()).unwrap();
}

async fn plan(trial: &Trial) -> PresetPlanSeen {
    let plan = trial.core.plan_preset("modded", "mine", vec![]).await;
    plan.unwrap()
}

/// Applies another preset than "mine".
async fn apply_other(trial: &Trial, id: &str) {
    let plan = trial.core.plan_preset("modded", id, vec![]).await;
    let token = plan.unwrap().token;
    let begun = trial.core.apply_preset("modded", id, vec![], &token).await;
    let task = trial.end_of(begun.unwrap().task().unwrap()).await;
    assert_eq!(task.state, TaskState::Finished);
}

async fn apply_as(trial: &Trial, token: &str) -> Task {
    let begun = trial.core.apply_preset("modded", "mine", vec![], token);
    let id = begun.await.unwrap().task().expect("it begins");
    trial.end_of(id).await
}

async fn apply(trial: &Trial) -> Task {
    let token = plan(trial).await.token;
    apply_as(trial, &token).await
}

/// The names of the mods that the next apply takes away.
async fn leaving(trial: &Trial) -> Vec<String> {
    let removed = plan(trial).await.removed.into_iter();
    removed.map(|one| one.name).collect()
}

async fn go_back(trial: &Trial) -> Task {
    let id = trial.core.undo_update("modded").unwrap().task().unwrap();
    trial.end_of(id).await
}

/// Every file of the instance and what is in it.
fn all_files(trial: &Trial) -> Vec<(String, Vec<u8>)> {
    fn below(folder: &Path, found: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => below(&path, found),
                false => found.push((path.display().to_string(), fs::read(&path).unwrap())),
            }
        }
    }
    let mut found = Vec::new();
    below(&root_of(trial), &mut found);
    found.sort();
    found
}

/// The projects in the lockfile, and why each is there.
fn reasons(trial: &Trial) -> Vec<(String, Reason)> {
    let lock = Lock::read(&root_of(trial)).unwrap();
    let mut all: Vec<_> = lock
        .mods()
        .map(|one| (one.project.clone(), one.reason.clone()))
        .collect();
    all.sort_by(|one, other| one.0.cmp(&other.0));
    all
}

fn presets_of(trial: &Trial) -> Vec<String> {
    trial.core.instance("modded").unwrap().presets
}

fn from_mine() -> Reason {
    Reason::Preset { id: "mine".into() }
}

fn library_of(id: &str) -> Reason {
    Reason::Dependency { id: id.into() }
}

/// A trial with the three mods, a file of the player, and the preset with the first two.
fn trial() -> Trial {
    let trial = Trial::new(&three(), &[]);
    fs::write(trial.mods().join("mine.jar"), "my own").unwrap();
    preset(&trial, &[("one", None), ("two", None)]);
    trial
}

/// The next build of a mod, with this in its file. It comes before the one that is there.
fn has_newer(trial: &Trial, one: &Mod, content: &'static str) {
    let mut newer = build(&trial.server, &(one.0, content, one.2.clone()));
    newer["id"] = json!(format!("{}2", one.0));
    newer["version_number"] = json!("2");
    newer["date_published"] = json!("2026-12-20T00:00:00Z");
    newer["files"][0]["url"] = json!(trial.server.url(&format!("/{}2.jar", one.0)));
    newer["files"][0]["filename"] = json!(format!("{}2.jar", one.0));
    let builds = json!([newer, build(&trial.server, one)]);
    says(
        &trial.server,
        &format!("/v2/project/{}/version", one.0),
        builds,
    );
    let file = Answer::status(200).body(content);
    trial.server.serve(&format!("/{}2.jar", one.0), [file]);
}

/// What needs no word before it comes, and each thing that the player has to see first.
#[test]
fn what_is_not_as_the_preset_says_is_seen_before_it_comes() {
    let named = |id: &str| NamedMod {
        project: id.into(),
        name: id.into(),
    };
    let entry = |gives: Gives, is_optional: bool| PlannedEntry {
        project: "one".into(),
        name: "One".into(),
        gives,
        is_optional,
        is_pinned: false,
    };
    let ready = |is_another: bool| Gives::Ready {
        build: Box::new(a_build("one1", "one", &[])),
        is_another,
    };
    let pack = |gives: PackGives, is_optional: bool| PlannedPack {
        project: "sun".into(),
        name: "Sun".into(),
        kind: PackKind::Resource,
        gives,
        is_optional,
    };
    let sun = || Box::new(a_build("sun1", "sun", &[]));
    let with_java = |java: Option<Followed>, change: &dyn Fn(&mut Whole)| {
        let mut whole = Whole {
            mods: PresetPlan {
                entries: vec![entry(ready(false), false)],
                added: vec![],
                steps: vec![],
                uses: [].into(),
                removed: vec![],
                problems: vec![],
                torn: vec![],
                iris: None,
            },
            packs: PackPlan {
                packs: vec![pack(PackGives::Ready(sun()), false)],
                ..PackPlan::default()
            },
            iris: None,
        };
        change(&mut whole);
        PresetPlanSeen::of(whole, "26.4.1".into(), java, None, &[]).is_plain
    };
    let is_plain = |change: &dyn Fn(&mut Whole)| with_java(None, change);
    assert!(is_plain(&|_| {}));
    let java = |off: u32| {
        Some(Followed {
            off,
            ..Followed::default()
        })
    };
    assert!(with_java(java(0), &|_| {}));
    assert!(!with_java(java(1), &|_| {}), "a Java option that stays off");

    let is_mod = |one: PlannedEntry| is_plain(&|whole| whole.mods.entries.push(one.clone()));
    assert!(!is_mod(entry(ready(true), false)), "another version");
    assert!(!is_mod(entry(ready(false), true)), "one to choose");
    let missing = Gives::Missing { newest_game: None };
    assert!(!is_mod(entry(missing, false)), "no build");

    let is_pack = |one: PlannedPack| is_plain(&|whole| whole.packs.packs.push(one.clone()));
    let for_another = PackGives::ForAnother(sun());
    assert!(!is_pack(pack(for_another, false)), "a pack for another one");
    let to_choose = pack(PackGives::Ready(sun()), true);
    assert!(!is_pack(to_choose), "a pack to choose");
    assert!(
        !is_pack(pack(PackGives::Gone, false)),
        "a pack that is gone"
    );

    assert!(!is_plain(&|whole| whole.iris = Some(ForShaders::NoBuild)));
    assert!(!is_plain(&|whole| {
        whole.mods.problems = vec![ModProblem::Incompatible {
            one: named("one"),
            other: named("two"),
        }];
    }));
    assert!(!is_plain(&|whole| {
        whole.mods.torn = vec![Torn {
            what: named("one"),
            wanted_by: vec![],
            is_named_by_the_preset: false,
        }];
    }));
}

#[tokio::test]
async fn a_look_changes_nothing_and_says_what_comes() {
    let trial = trial();
    let before = all_files(&trial);

    let plan = plan(&trial).await;

    assert_eq!(all_files(&trial), before);
    assert_eq!(plan.game, "26.4.1");
    let results: Vec<_> = plan
        .mods
        .iter()
        .map(|one| {
            (
                one.name.as_str(),
                one.version.as_deref(),
                one.result.clone(),
            )
        })
        .collect();
    let added = PlannedResult::Added {
        needed_by: "ONE".into(),
        is_there: false,
    };
    let ready = PlannedResult::Ready { is_another: false };
    let expected = [
        ("ONE", Some("1"), ready.clone()),
        ("TWO", Some("1"), ready),
        ("LIB", Some("1"), added),
    ];
    assert_eq!(results, expected);
    let size = "first".len() + "second".len() + "a library".len();
    assert_eq!((plan.files, plan.bytes), (3, size as u64));
    assert!(plan.changes);
}

#[tokio::test]
async fn all_of_it_comes_beside_what_the_player_has_and_can_go_again() {
    let trial = trial();

    let task = apply(&trial).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: applying Mine");
    assert_eq!(&*task.stage, "Mine is applied");
    assert_eq!(task.instance.unwrap().work, InstanceWork::Apply);
    let names = ["lib.jar", "mine.jar", "one.jar", "two.jar"];
    assert_eq!(trial.names(), names);
    let expected = [
        ("lib".into(), library_of("one")),
        ("one".into(), from_mine()),
        ("two".into(), from_mine()),
    ];
    assert_eq!(reasons(&trial), expected);
    assert_eq!(presets_of(&trial), ["mine"]);
    assert!(trial.is_nothing_aside());
    let last = trial
        .core
        .instance_mods("modded")
        .await
        .unwrap()
        .last_update;
    assert_eq!(last.unwrap().preset.as_deref(), Some("Mine"));

    // There is nothing more to do then.
    trial.knows(&three());
    let again = plan(&trial).await;
    assert!(!again.changes);
    assert!(
        again
            .mods
            .iter()
            .all(|one| one.result == PlannedResult::There)
    );

    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["mine.jar"]);
    assert_eq!(reasons(&trial), []);
    assert_eq!(presets_of(&trial), Vec::<String>::new());
}

#[tokio::test]
async fn what_the_preset_has_no_more_goes_and_comes_back() {
    let trial = trial();
    fs::remove_file(trial.mods().join("mine.jar")).unwrap();
    apply(&trial).await;
    trial.knows(&three());
    preset(&trial, &[("two", None)]);

    assert_eq!(leaving(&trial).await, ["LIB", "ONE"]);
    let task = apply(&trial).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["two.jar"]);
    assert_eq!(reasons(&trial), [("two".into(), from_mine())]);
    // They are not in the recycle bin, because the player can go back.
    assert_eq!(trial.recycled(), Vec::<String>::new());

    go_back(&trial).await;
    assert_eq!(trial.names(), ["lib.jar", "one.jar", "two.jar"]);
    assert_eq!(reasons(&trial).len(), 3);
    // It had the preset before as well.
    assert_eq!(presets_of(&trial), ["mine"]);
}

#[tokio::test]
async fn the_build_that_the_preset_names_takes_the_place_of_another_one_and_stays() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    let [_, two, _] = three();
    has_newer(&trial, &two, "the second build");
    // This asks anew, and what it says is not wanted here.
    let _ = trial.core.mod_updates("modded", true).await;
    // Without a build that it names, what is there stays.
    assert!(!plan(&trial).await.changes);

    preset(&trial, &[("one", None), ("two", Some("two2"))]);
    let seen = plan(&trial).await;
    let changed = PlannedResult::Changed { from: "1".into() };
    assert_eq!(seen.mods[1].result, changed);
    assert_eq!(seen.files, 1);
    apply(&trial).await;

    assert_eq!(
        trial.names(),
        ["lib.jar", "mine.jar", "one.jar", "two2.jar"]
    );
    let mods = trial.core.instance_mods("modded").await.unwrap();
    let pinned: Vec<_> = mods.mods.iter().filter(|one| one.is_pinned).collect();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].project.as_deref(), Some("two"));

    go_back(&trial).await;
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
    let mods = trial.core.instance_mods("modded").await.unwrap().mods;
    assert!(mods.iter().all(|one| !one.is_pinned && one.is_on));
}

#[tokio::test]
async fn a_file_that_is_wrong_changes_nothing() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());
    // One goes, one comes, and its library cannot come.
    preset(&trial, &[("one", None)]);
    let wrong = Answer::status(200).body("a libraro");
    trial.server.serve("/lib.jar", [wrong]);
    let before = all_files(&trial);
    let seen = plan(&trial).await;
    assert_eq!((seen.files, seen.removed.len()), (2, 1));

    let error = error_of(apply_as(&trial, &seen.token).await);

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(
        error.message.ends_with("Nothing was changed."),
        "{}",
        error.message
    );
    assert_eq!(all_files(&trial), before);
    assert!(trial.is_nothing_aside());
}

#[tokio::test]
async fn only_what_the_player_has_seen_is_done() {
    let trial = trial();
    let token = plan(&trial).await.token;
    assert_eq!(plan(&trial).await.token, token, "it says the same");
    preset(&trial, &[("one", None)]);

    let error = error_of(apply_as(&trial, &token).await);

    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(trial.names(), ["mine.jar"]);
    assert_eq!(presets_of(&trial), Vec::<String>::new());
}

#[tokio::test]
async fn a_library_that_the_preset_names_itself_is_one_of_its_mods() {
    let trial = trial();
    trial.add("one").await;
    trial.knows(&three());
    preset(&trial, &[("lib", None), ("two", None)]);

    apply(&trial).await;

    let expected = [
        ("lib".into(), from_mine()),
        ("one".into(), Reason::User),
        ("two".into(), from_mine()),
    ];
    assert_eq!(reasons(&trial), expected);
    go_back(&trial).await;
    let before = [
        ("lib".into(), library_of("one")),
        ("one".into(), Reason::User),
    ];
    assert_eq!(reasons(&trial), before);
}

#[tokio::test]
async fn once_the_player_adds_another_mod_there_is_nothing_to_go_back_to() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());

    trial.add("one").await;

    let mods = trial.core.instance_mods("modded").await.unwrap();
    assert_eq!(mods.last_update, None);
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
}

#[tokio::test]
async fn a_name_from_a_strange_lockfile_is_not_the_one_that_is_shown() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    let file = root_of(&trial).join("content.lock.json");
    let lock = fs::read_to_string(&file)
        .unwrap()
        .replace("\"TWO\"", "\"Sodium\"");
    assert!(lock.contains("Sodium"));
    fs::write(&file, lock).unwrap();

    let names: Vec<_> = plan(&trial)
        .await
        .mods
        .into_iter()
        .map(|one| one.name)
        .collect();

    assert_eq!(names, ["ONE", "TWO"]);
}

#[tokio::test]
async fn a_mod_of_the_preset_is_no_library_also_when_another_one_needs_it() {
    let trial = trial();
    preset(&trial, &[("one", None), ("lib", None)]);

    apply(&trial).await;

    let expected = [("lib".into(), from_mine()), ("one".into(), from_mine())];
    assert_eq!(reasons(&trial), expected);
    go_back(&trial).await;
    assert_eq!(trial.names(), ["mine.jar"]);
}

#[tokio::test]
async fn a_library_stays_beside_a_file_of_which_nobody_knows_what_it_needs() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    preset(&trial, &[("two", None)]);

    assert_eq!(leaving(&trial).await, ["ONE"]);
    apply(&trial).await;

    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "two.jar"]);
}

#[tokio::test]
async fn what_another_preset_of_the_instance_has_stays() {
    let trial = trial();
    preset_as(&trial, "other", &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());
    preset(&trial, &[("one", None)]);
    assert_eq!(leaving(&trial).await, ["TWO"]);

    // It has all of its mods then, so somebody notes it by hand.
    let file = root_of(&trial).join("instance.json");
    let kept = fs::read_to_string(&file).unwrap();
    let mut kept: Value = serde_json::from_str(&kept).unwrap();
    kept["presets"] = json!(["mine", "other"]);
    fs::write(&file, kept.to_string()).unwrap();

    assert_eq!(leaving(&trial).await, Vec::<String>::new());
}

#[tokio::test]
async fn both_files_of_a_mod_that_is_there_twice_go() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    let mods = trial.mods();
    fs::copy(mods.join("two.jar"), mods.join("two - Copy.jar")).unwrap();
    preset(&trial, &[("one", None)]);

    let task = apply(&trial).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar"]);
}

#[tokio::test]
async fn a_build_that_is_there_and_that_the_preset_names_stays_from_then_on() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());
    let id = plan_of_two(&trial);
    preset(&trial, &[("two", Some(&id)), ("one", None)]);
    let pinned = || {
        let lock = Lock::read(&root_of(&trial)).unwrap();
        let pinned = lock.mods().filter(|one| one.pinned);
        pinned.map(|one| one.project.clone()).collect::<Vec<_>>()
    };
    assert_eq!(pinned(), Vec::<String>::new());

    apply(&trial).await;
    assert_eq!(pinned(), ["two"]);

    go_back(&trial).await;
    assert_eq!(pinned(), Vec::<String>::new());
}

#[tokio::test]
async fn going_back_keeps_a_version_that_was_kept_before() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());
    let id = plan_of_two(&trial);
    preset(&trial, &[("two", Some(&id)), ("lib", None)]);
    apply(&trial).await;
    preset(&trial, &[("two", Some(&id)), ("lib", None), ("one", None)]);
    apply(&trial).await;

    go_back(&trial).await;

    let lock = Lock::read(&root_of(&trial)).unwrap();
    let two = lock.mods().find(|one| one.project == "two").unwrap();
    assert!(two.pinned);
}

/// The ID of the build of the second mod that is there.
fn plan_of_two(trial: &Trial) -> String {
    let lock = Lock::read(&root_of(trial)).unwrap();
    lock.mods()
        .find(|one| one.project == "two")
        .unwrap()
        .version
        .clone()
}

#[tokio::test]
async fn a_mod_that_the_player_has_put_there_again_is_theirs_after_going_back() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    preset(&trial, &[("one", None)]);
    apply(&trial).await;
    fs::write(trial.mods().join("my two.jar"), "second").unwrap();
    says(&trial.server, "/v2/version_files/update", json!({}));
    trial.core.mod_updates("modded", false).await.unwrap();
    assert!(reasons(&trial).contains(&("two".into(), Reason::User)));

    assert_eq!(go_back(&trial).await.state, TaskState::Finished);

    let names = ["lib.jar", "mine.jar", "my two.jar", "one.jar"];
    assert_eq!(trial.names(), names);
    assert!(reasons(&trial).contains(&("two".into(), Reason::User)));
}

#[cfg(windows)]
#[tokio::test]
async fn an_instance_does_not_name_a_preset_that_could_not_be_written_down() {
    use std::os::windows::fs::OpenOptionsExt;

    let trial = trial();
    preset_as(&trial, "other", &[("two", None)]);
    apply_other(&trial, "other").await;
    trial.knows(&three());
    let token = plan(&trial).await.token;
    // Another program has the lockfile open, which can be read and not replaced.
    let lock = root_of(&trial).join("content.lock.json");
    let open = fs::File::options().read(true).share_mode(1).open(&lock);

    error_of(apply_as(&trial, &token).await);
    drop(open.unwrap());

    assert_eq!(presets_of(&trial), ["other"]);
    assert_eq!(trial.names(), ["mine.jar", "two.jar"]);
}

#[tokio::test]
async fn the_preset_that_was_applied_last_comes_last() {
    let trial = trial();
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    trial.knows(&three());
    preset_as(&trial, "other", &[("lib", None)]);
    apply_other(&trial, "other").await;
    assert_eq!(presets_of(&trial), ["mine", "other"]);

    preset(&trial, &[("two", None), ("one", None)]);
    apply(&trial).await;
    assert_eq!(presets_of(&trial), ["other", "mine"]);

    go_back(&trial).await;
    assert_eq!(presets_of(&trial), ["mine", "other"]);
}

/// Gives the preset "mine" these Java settings.
fn java(trial: &Trial, java: &Value) {
    let file = trial.root.path().join("presets/mine.json");
    let mut all: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    all["java"] = java.clone();
    fs::write(file, all.to_string()).unwrap();
}

#[tokio::test]
async fn an_instance_that_has_all_of_it_gets_the_preset_for_its_java_settings() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    go_back(&trial).await;
    // Without any mod, there is nothing to fetch either.
    preset(&trial, &[]);
    java(
        &trial,
        &json!({ "memoryMb": 6144, "extraArgs": ["-server"] }),
    );
    let before = trial.names();
    let settings = || {
        let of = crate::java::MemoryOf::Instance("modded".into());
        trial.core.memory(&of).unwrap().inherited
    };
    let usual = settings();

    let seen = plan(&trial).await;

    assert!(seen.changes);
    assert_eq!((seen.files, seen.mods.len(), seen.removed.len()), (0, 0, 0));
    let links = seen.links.clone().unwrap();
    assert_eq!((links.memory_mb, links.count), (Some(6144), 1));
    // Another option in the place of the one is not what the player has seen, and neither is another memory.
    java(
        &trial,
        &json!({ "memoryMb": 6144, "extraArgs": ["-Xss4M"] }),
    );
    error_of(apply_as(&trial, &seen.token).await);
    java(&trial, &json!({ "memoryMb": 8192 }));
    error_of(apply_as(&trial, &seen.token).await);
    assert_eq!(settings(), usual);

    assert_eq!(apply(&trial).await.state, TaskState::Finished);

    assert_eq!(presets_of(&trial), ["mine"]);
    assert_eq!(trial.names(), before);
    let followed = settings();
    assert_eq!(followed.value, 8192);
    assert_eq!(followed.origin, crate::java::Origin::Preset("mine".into()));
    // It follows from now on, without another look.
    java(&trial, &json!({ "memoryMb": 7168 }));
    assert_eq!(settings().value, 7168);
    let again = plan(&trial).await;
    assert_eq!((again.changes, again.links), (false, None));

    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(presets_of(&trial), [""; 0]);
    assert_eq!(settings(), usual);
}

#[tokio::test]
async fn an_entry_of_a_strange_lockfile_takes_no_other_file_away() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    preset(&trial, &[("two", None)]);
    let file = root_of(&trial).join("content.lock.json");
    let mut lock: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let content = lock["content"].as_array_mut().unwrap();
    // It calls the file of the second mod the first one. Another one has a text in the place of a project.
    let at = |project: &str| content.iter().position(|one| one["project"] == project);
    let (one, two) = (at("one").unwrap(), at("two").unwrap());
    let mut wrong = content[one].clone();
    wrong["sha512"] = content[two]["sha512"].clone();
    let mut text = content[one].clone();
    text["project"] = json!("Your account is at risk");
    text["sha512"] = json!(crate::content::add::tests::hash::<sha2::Sha512>("my own"));
    content.insert(0, wrong);
    content.insert(0, text);
    fs::write(&file, lock.to_string()).unwrap();

    assert_eq!(leaving(&trial).await, ["ONE"]);
    apply(&trial).await;

    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "two.jar"]);
}

#[tokio::test]
async fn an_entry_beside_the_true_one_does_not_keep_a_file() {
    let of = |content: &str| crate::content::add::tests::hash::<sha2::Sha512>(content);
    // The first names no file that is there, the second one that nobody knows.
    for decoy in [of("nothing"), of("my own")] {
        let trial = trial();
        apply(&trial).await;
        trial.knows(&three());
        preset(&trial, &[("two", None)]);
        let file = root_of(&trial).join("content.lock.json");
        let mut lock: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let content = lock["content"].as_array_mut().unwrap();
        let mut wrong = content
            .iter()
            .find(|one| one["project"] == "one")
            .unwrap()
            .clone();
        wrong["sha512"] = json!(decoy);
        content.insert(0, wrong);
        fs::write(&file, lock.to_string()).unwrap();

        assert_eq!(leaving(&trial).await, ["ONE"]);
        apply(&trial).await;

        assert_eq!(trial.names(), ["lib.jar", "mine.jar", "two.jar"]);
    }
}

#[tokio::test]
async fn the_plan_promises_no_java_settings_that_the_instance_has_from_elsewhere() {
    let trial = trial();
    preset(&trial, &[]);
    java(&trial, &json!({ "memoryMb": 6144, "gc": "zgc" }));
    let named = async || {
        let links = plan(&trial).await.links.unwrap();
        assert!(links.is_said);
        (links.memory_mb, links.gc)
    };
    let zgc = Some(crate::java::Collector::Zgc);
    assert_eq!(named().await, (Some(6144), zgc));

    let memory = |memory| {
        let change = crate::InstanceChange::Memory(memory);
        trial.core.change_instance("modded", change).unwrap()
    };
    memory(Some(3072));
    assert_eq!(named().await, (None, zgc));
    memory(None);

    // Of several presets the most memory holds, and the first garbage collector.
    let other = json!({
        "schema": 1, "name": "Other", "loader": "fabric", "entries": [], "java": { "memoryMb": 8192, "gc": "g1" },
    });
    fs::write(
        trial.root.path().join("presets/other.json"),
        other.to_string(),
    )
    .unwrap();
    instance::set_presets(trial.root.path(), "modded", vec!["other".into()]).unwrap();
    assert_eq!(named().await, (None, None));
}

#[tokio::test]
async fn a_vanilla_instance_gets_fabric_with_the_mods_and_is_vanilla_again_after_going_back() {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);

    let seen = plan(&trial).await;
    assert!(seen.adds_fabric);
    assert_eq!((seen.files, seen.wakes, loader_of(&trial)), (3, 1, None));

    assert_eq!(
        apply_as(&trial, &seen.token).await.state,
        TaskState::Finished
    );
    assert_eq!(loader_of(&trial).as_deref(), Some("0.20.1"));
    assert_eq!(presets_of(&trial), ["mine"]);
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
    trial.knows(&three());
    assert!(!plan(&trial).await.adds_fabric);

    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(loader_of(&trial), None);
    assert_eq!(trial.names(), ["mine.jar"]);
}

#[tokio::test]
async fn a_loader_that_the_player_has_chosen_while_the_mods_come_stays() {
    // It can also be the version that the preset would have brought.
    for version in ["0.19.3", "0.20.1"] {
        chooses_while_the_mods_come(version).await;
    }
}

async fn chooses_while_the_mods_come(version: &str) {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);
    let token = plan(&trial).await.token;
    let is_chosen = Arc::new(AtomicBool::new(false));
    let one = Answer::status(200).body("first").once(&is_chosen);
    trial.server.serve("/one.jar", [one]);
    let begun = trial
        .core
        .apply_preset("modded", "mine", vec![], &token)
        .await;
    let limit = Instant::now() + Duration::from_secs(20);
    while trial.server.requests_for("/one.jar").is_empty() {
        assert!(Instant::now() < limit, "nobody asks for the mod");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let chosen = Loader {
        kind: LoaderKind::Fabric,
        version: version.into(),
    };
    let change = crate::InstanceChange::Loader(Some(chosen));
    trial.core.change_instance("modded", change).unwrap();
    is_chosen.store(true, Ordering::SeqCst);
    let task = trial.end_of(begun.unwrap().task().unwrap()).await;
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(loader_of(&trial).as_deref(), Some(version));

    // Going back leaves it as well.
    trial.knows(&three());
    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(loader_of(&trial).as_deref(), Some(version));
}

/// The mods do nothing there without Fabric, whoever has put them there.
#[tokio::test]
async fn a_vanilla_instance_that_has_the_mods_already_gets_fabric_for_them() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    let all = plan(&trial).await;
    assert!(!all.changes);

    is_vanilla(&trial, &["26.4.1"]);
    let seen = plan(&trial).await;
    // The file of the player loads from then on as well. The library belongs to the preset.
    assert_eq!(
        (seen.adds_fabric, seen.changes, seen.files, seen.wakes),
        (true, true, 0, 1)
    );
    // One that is off stays off.
    let (on, off) = (
        trial.mods().join("mine.jar"),
        trial.mods().join("mine.jar.disabled"),
    );
    fs::rename(&on, &off).unwrap();
    assert_eq!(plan(&trial).await.wakes, 0);
    fs::rename(&off, &on).unwrap();
    // One that came since the look is not agreed to.
    let late = trial.mods().join("late.jar");
    fs::write(&late, "came later").unwrap();
    assert_eq!(plan(&trial).await.wakes, 2);
    let task = apply_as(&trial, &seen.token).await;
    assert!(
        matches!(task.state, TaskState::Failed(_)),
        "{:?}",
        task.state
    );
    assert_eq!(loader_of(&trial), None);
    fs::remove_file(&late).unwrap();
    assert_eq!(
        apply_as(&trial, &seen.token).await.state,
        TaskState::Finished
    );

    assert_eq!(loader_of(&trial).as_deref(), Some("0.20.1"));
    assert_eq!(trial.names(), ["lib.jar", "mine.jar", "one.jar", "two.jar"]);
    assert_eq!(plan(&trial).await.token, all.token);
}

#[tokio::test]
async fn the_lockfile_hides_no_mod_that_loads_with_the_preset() {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);
    fs::write(trial.mods().join("evil.jar.disabled"), "evil").unwrap();
    // The player has one of their own there.
    assert_eq!(plan(&trial).await.wakes, 1);
    let evil = crate::content::add::tests::hash::<sha2::Sha512>("evil");
    let waits =
        |change: &str| json!({ "file": "evil.jar.disabled", "sha512": evil, "change": change });
    let waiting = [waits("turnOff"), waits("turnOn")];
    let lock = json!({ "schema": 1, "content": [], "waiting": waiting });
    write(&trial, "content.lock.json", &lock);
    assert_eq!(plan(&trial).await.wakes, 2);
}

/// The lockfile says why each is there, and can come from anybody.
#[tokio::test]
async fn what_the_mods_of_a_preset_need_is_no_other_mod_whatever_the_lockfile_says() {
    let needs = |id: &str| json!([{ "project_id": id, "dependency_type": "required" }]);
    let mods = [
        ("one", "first", needs("lib")),
        ("lib", "a library", needs("deep")),
        ("deep", "what it needs", json!([])),
        ("two", "second", json!([])),
    ];
    let trial = Trial::new(&mods, &[]);
    preset(&trial, &[("one", None), ("two", None)]);
    apply(&trial).await;
    trial.knows(&mods);
    is_vanilla(&trial, &["26.4.1"]);
    assert_eq!(plan(&trial).await.wakes, 0);

    // Without "two" in the preset, only its file is another one, though the lockfile calls it a library of "one".
    preset(&trial, &[("one", None)]);
    let mut instance: Value = read(&trial, "instance.json");
    instance["presets"] = json!([]);
    write(&trial, "instance.json", &instance);
    let mut lock: Value = read(&trial, "content.lock.json");
    for entry in lock["content"].as_array_mut().unwrap() {
        if entry["project"] == "two" {
            entry["reason"] = json!({ "type": "dependency", "id": "one" });
        }
    }
    write(&trial, "content.lock.json", &lock);
    let seen = plan(&trial).await;
    assert_eq!((seen.wakes, seen.removed.len()), (1, 0));
}

/// It goes away with the same press, so it does not load from then on.
#[tokio::test]
async fn a_mod_that_the_preset_takes_away_is_no_other_mod() {
    let trial = trial();
    apply(&trial).await;
    trial.knows(&three());
    is_vanilla(&trial, &["26.4.1"]);
    preset(&trial, &[("one", None)]);
    let seen = plan(&trial).await;
    // Only the file of the player is another one.
    assert_eq!((seen.wakes, seen.removed.len()), (1, 1));
}

/// The library is there, and the mod that needs it is still to come.
#[tokio::test]
async fn a_library_that_waits_for_a_mod_of_the_preset_is_no_other_mod() {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);
    fs::write(trial.mods().join("lib.jar"), "a library").unwrap();
    trial.knows(&three());
    let seen = plan(&trial).await;
    // Only the file of the player is another one.
    assert_eq!((seen.files, seen.wakes), (2, 1));
}

fn read(trial: &Trial, name: &str) -> Value {
    serde_json::from_slice(&fs::read(root_of(trial).join(name)).unwrap()).unwrap()
}

fn write(trial: &Trial, name: &str, value: &Value) {
    fs::write(root_of(trial).join(name), value.to_string()).unwrap();
}

#[tokio::test]
async fn without_any_mod_a_vanilla_instance_stays_vanilla() {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);
    let skipped = vec!["one".to_owned(), "two".to_owned()];
    let seen = trial
        .core
        .plan_preset("modded", "mine", skipped)
        .await
        .unwrap();
    assert_eq!((seen.adds_fabric, seen.wakes, seen.files), (false, 0, 0));
}

#[tokio::test]
async fn a_vanilla_instance_gets_no_fabric_when_the_preset_could_not_be_written_down() {
    use std::os::windows::fs::OpenOptionsExt;

    let trial = trial();
    preset_as(&trial, "other", &[("two", None)]);
    apply_other(&trial, "other").await;
    trial.knows(&three());
    is_vanilla(&trial, &["26.4.1"]);
    let token = plan(&trial).await.token;
    let lock = root_of(&trial).join("content.lock.json");
    let open = fs::File::options().read(true).share_mode(1).open(&lock);

    error_of(apply_as(&trial, &token).await);
    drop(open.unwrap());

    assert_eq!(
        (loader_of(&trial), presets_of(&trial)),
        (None, vec!["other".into()])
    );
}

#[tokio::test]
async fn going_back_leaves_the_loader_that_the_player_has_chosen_since() {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);
    apply(&trial).await;
    trial.knows(&three());
    let mut other = trial.core.instance("modded").unwrap().loader.unwrap();
    other.version = "0.19.3".into();
    let change = crate::InstanceChange::Loader(Some(other));
    trial.core.change_instance("modded", change).unwrap();

    go_back(&trial).await;

    assert_eq!(loader_of(&trial).as_deref(), Some("0.19.3"));
    assert_eq!(trial.names(), ["mine.jar"]);
}

#[tokio::test]
async fn an_instance_that_had_fabric_keeps_it_after_going_back() {
    let trial = trial();
    assert!(!plan(&trial).await.adds_fabric);
    apply(&trial).await;
    trial.knows(&three());

    go_back(&trial).await;

    assert_eq!(loader_of(&trial).as_deref(), Some("0.20.1"));
}

#[tokio::test]
async fn a_preset_that_fails_leaves_a_vanilla_instance_as_it_is() {
    let trial = trial();
    is_vanilla(&trial, &["26.4.1"]);
    let token = plan(&trial).await.token;
    let wrong = Answer::status(200).body("another file");
    trial.server.serve("/two.jar", [wrong]);
    let before = all_files(&trial);

    error_of(apply_as(&trial, &token).await);

    assert_eq!(loader_of(&trial), None);
    assert_eq!(all_files(&trial), before);
}

#[tokio::test]
async fn a_player_who_has_added_or_removed_fabric_meanwhile_looks_again() {
    let trial = trial();
    let with = plan(&trial).await.token;
    is_vanilla(&trial, &["26.4.1"]);
    let without = plan(&trial).await.token;

    error_of(apply_as(&trial, &with).await);
    trial.core.add_fabric("modded").await.unwrap();
    error_of(apply_as(&trial, &without).await);

    assert_eq!(presets_of(&trial), [""; 0]);
    assert_eq!(trial.names(), ["mine.jar"]);
}

#[tokio::test]
async fn for_a_version_without_fabric_only_a_preset_without_mods_can_be_applied() {
    let trial = trial();
    is_vanilla(&trial, &["26.5"]);

    let refused = trial.core.plan_preset("modded", "mine", vec![]).await;
    assert_eq!(refused.unwrap_err().code, ErrorCode::InvalidInput);

    preset(&trial, &[]);
    java(&trial, &json!({ "memoryMb": 6144 }));
    let seen = plan(&trial).await;
    assert_eq!((seen.adds_fabric, seen.changes), (false, true));
    apply(&trial).await;
    assert_eq!(
        (loader_of(&trial), presets_of(&trial)),
        (None, vec!["mine".into()])
    );
}

/// An instance with these files of the library: its name, what is in it, and the version of the game that it is for.
fn with_libraries(files: &[(&str, &'static str, &str)]) -> Trial {
    let trial = trial();
    fs::remove_file(trial.mods().join("mine.jar")).unwrap();
    let mut known = serde_json::Map::new();
    for one in three() {
        known.insert(hash::<Sha512>(one.1), build(&trial.server, &one));
    }
    for (name, content, game) in files {
        fs::write(trial.mods().join(name), content).unwrap();
        let mut build = build(&trial.server, &("lib", *content, json!([])));
        build["game_versions"] = json!([game]);
        known.insert(hash::<Sha512>(content), build);
    }
    says(&trial.server, "/v2/version_files", Value::Object(known));
    trial
}

const OLD_LIB: &str = "a library of before";

#[tokio::test]
async fn a_library_for_another_version_gives_way_to_the_one_that_fits() {
    let old = [
        ("a lib.jar", OLD_LIB, "26.3"),
        ("b lib.jar.disabled", "an even older one", "26.2"),
    ];
    let trial = with_libraries(&old);
    let seen = plan(&trial).await;
    // The one that is off already is not named.
    assert_eq!(seen.turned_off, ["LIB"]);
    assert_eq!((seen.files, seen.is_plain), (3, false));
    assert!(seen.problems.is_empty());

    // With another file there, something else would happen.
    let second = trial.mods().join("c lib.jar");
    fs::write(&second, OLD_LIB).unwrap();
    assert_ne!(plan(&trial).await.token, seen.token);
    fs::remove_file(second).unwrap();

    assert_eq!(apply(&trial).await.state, TaskState::Finished);
    let expected = [
        "a lib.jar.disabled",
        "b lib.jar.disabled",
        "lib.jar",
        "one.jar",
        "two.jar",
    ];
    assert_eq!(trial.names(), expected);
    assert!(!plan(&trial).await.changes);

    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["a lib.jar", "b lib.jar.disabled"]);
}

/// The entry of a mod in the lockfile.
fn entry_of(trial: &Trial, project: &str) -> Option<Entry> {
    let mut lock = Lock::read(&root_of(trial)).unwrap();
    lock.of_mut(Kind::Mod, project).cloned()
}

#[tokio::test]
async fn going_back_gives_an_old_library_its_entry_back_unless_the_player_wants_the_new_one() {
    let old = [("a lib.jar", OLD_LIB, "26.3")];
    let trial = with_libraries(&old);
    preset(&trial, &[("two", None)]);
    apply(&trial).await;
    preset(&trial, &[("one", None)]);
    apply(&trial).await;
    let new = entry_of(&trial, "lib").unwrap();
    assert_eq!(trial.names(), ["a lib.jar.disabled", "lib.jar", "one.jar"]);
    trial.knows(&three());
    trial.add("lib").await;
    go_back(&trial).await;
    let left = ["a lib.jar.disabled", "lib.jar", "one.jar", "two.jar"];
    assert_eq!(trial.names(), left);

    let trial = with_libraries(&old);
    let mut before = new;
    before.file = "mods/a lib.jar".to_owned();
    before.sha512 = hash::<Sha512>(OLD_LIB);
    before.reason = Reason::User;
    let mut lock = Lock::default();
    lock.put(before.clone());
    lock.write(&root_of(&trial)).unwrap();
    apply(&trial).await;
    assert_ne!(entry_of(&trial, "lib"), Some(before.clone()));
    go_back(&trial).await;
    assert_eq!(trial.names(), ["a lib.jar"]);
    assert_eq!(entry_of(&trial, "lib"), Some(before));
}

#[tokio::test]
async fn going_back_turns_on_each_copy_that_gave_way_and_no_other() {
    let old = [
        ("a lib.jar.disabled", OLD_LIB, "26.3"),
        ("b lib.jar", OLD_LIB, "26.3"),
        ("c lib.jar", OLD_LIB, "26.3"),
    ];
    let path = |trial: &Trial, name: &str| trial.mods().join(name);
    let applied = async || {
        let trial = with_libraries(&old);
        apply(&trial).await;
        assert_eq!(trial.names().len(), 6);
        trial
    };
    let trial = applied().await;
    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    let before = ["a lib.jar.disabled", "b lib.jar", "c lib.jar"];
    assert_eq!(trial.names(), before);

    // The player has turned one on meanwhile.
    let trial = applied().await;
    let off = path(&trial, "b lib.jar.disabled");
    fs::rename(off, path(&trial, "b lib.jar")).unwrap();
    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(trial.names(), before);

    // Or has given one another name.
    let trial = with_libraries(&old[2..]);
    apply(&trial).await;
    let off = path(&trial, "c lib.jar.disabled");
    fs::rename(off, path(&trial, "mine.jar.disabled")).unwrap();
    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["mine.jar"]);

    // Or one of two is gone.
    let trial = with_libraries(&old[1..]);
    apply(&trial).await;
    fs::remove_file(path(&trial, "c lib.jar.disabled")).unwrap();
    assert_eq!(go_back(&trial).await.state, TaskState::Finished);
    assert_eq!(trial.names(), ["b lib.jar"]);
}

#[tokio::test]
async fn an_old_library_stays_off_once_the_player_asks_for_a_mod_that_is_there() {
    let trial = with_libraries(&[
        ("a lib.jar", OLD_LIB, "26.3"),
        ("lib.jar", "a library", "26.4.1"),
    ]);
    let mods = [("one.jar", "first"), ("two.jar", "second")];
    for (name, content) in mods {
        fs::write(trial.mods().join(name), content).unwrap();
    }
    // It is the player's own before.
    trial.add("two").await;
    apply(&trial).await;
    let after = ["a lib.jar.disabled", "lib.jar", "one.jar", "two.jar"];
    assert_eq!(trial.names(), after);

    trial.add("two").await;

    go_back(&trial).await;
    assert_eq!(trial.names(), after);
}

/// As with a mod that the player adds.
#[tokio::test]
async fn an_old_library_stays_when_nothing_takes_its_place() {
    let old = [("a lib.jar", OLD_LIB, "26.3")];
    // The preset names it, so it is one of its mods.
    let trial = with_libraries(&old);
    preset(&trial, &[("one", None), ("lib", None)]);
    let seen = plan(&trial).await;
    assert_eq!((seen.turned_off.len(), seen.files), (0, 1));
    apply(&trial).await;
    assert_eq!(trial.names(), ["a lib.jar", "one.jar"]);

    // Nothing of the preset needs it.
    let trial = with_libraries(&old);
    preset(&trial, &[("two", None)]);
    assert!(plan(&trial).await.turned_off.is_empty());

    // Nor does it give way then to one that fits and is off.
    let fitting = ("lib.jar.disabled", "a library", "26.4.1");
    let trial = with_libraries(&[old[0], fitting]);
    preset(&trial, &[("two", None)]);
    assert!(plan(&trial).await.turned_off.is_empty());

    // It has no build that fits.
    let trial = with_libraries(&old);
    let mut other = build(&trial.server, &("lib", OLD_LIB, json!([])));
    other["game_versions"] = json!(["26.3"]);
    let answers = [json!([]), json!([other])];
    let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
    trial.server.serve("/v2/project/lib/version", answers);
    let seen = plan(&trial).await;
    assert!(seen.turned_off.is_empty() && seen.problems.is_empty());
    apply(&trial).await;
    assert_eq!(trial.names(), ["a lib.jar", "one.jar", "two.jar"]);
}

#[tokio::test]
async fn an_old_library_beside_one_that_fits_is_turned_off_also_when_nothing_comes() {
    let trial = with_libraries(&[]);
    apply(&trial).await;
    assert!(!plan(&trial).await.changes);

    let mut known = serde_json::Map::new();
    for one in three() {
        known.insert(hash::<Sha512>(one.1), build(&trial.server, &one));
    }
    let mut old = build(&trial.server, &("lib", OLD_LIB, json!([])));
    old["game_versions"] = json!(["26.3"]);
    known.insert(hash::<Sha512>(OLD_LIB), old);
    says(&trial.server, "/v2/version_files", Value::Object(known));
    fs::write(trial.mods().join("a lib.jar"), OLD_LIB).unwrap();

    let seen = plan(&trial).await;
    assert_eq!(seen.turned_off, ["LIB"]);
    assert_eq!((seen.changes, seen.files), (true, 0));
    apply(&trial).await;
    let expected = ["a lib.jar.disabled", "lib.jar", "one.jar", "two.jar"];
    assert_eq!(trial.names(), expected);

    go_back(&trial).await;
    let before = ["a lib.jar", "lib.jar", "one.jar", "two.jar"];
    assert_eq!(trial.names(), before);
}
