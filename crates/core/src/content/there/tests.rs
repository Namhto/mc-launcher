use std::fs;

use serde_json::{Value, json};
use sha2::Sha512;

use super::*;
use crate::content::add::tests::{
    Mod as AMod, Trial, build, hash, is_vanilla, old_sodium, root_of, says, sodium,
};
use crate::content::iris::tests::{iris, old_iris};
use crate::content::iris::{IrisPlan, PROJECT as IRIS};
use crate::content::lock::Reason;
use crate::preset::packs::tests::{SUN, apply, plan as plan_preset, preset, trial};
use crate::task::TaskState;

/// How somebody gets Iris into an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    AddMods,
    IrisButton,
    /// One with a shader pack.
    Preset,
}

/// A file in the folder, the mod that it is, and the version of the game that Modrinth has it for.
type There = (&'static str, AMod, &'static str);

/// What is in an instance before.
struct Case {
    what: &'static str,
    is_vanilla: bool,
    files: Vec<There>,
    content: Vec<Value>,
    waiting: Vec<Value>,
}

/// What comes of it: the mods that give way, the files afterwards, and why Sodium is there.
type Answer = (Vec<String>, Vec<String>, Option<Reason>);

/// A case, and the three parts of its answer.
type Expected<'a> = (Case, &'a [&'a str], &'a [&'a str], Option<Reason>);

const FITS: &str = "26.4.1";
const OLD: &str = "26.3";

fn zoom() -> AMod {
    ("zoom", "a mod that zooms", json!([]))
}

/// An entry of the lockfile that calls the file with this content this mod.
fn entry(project: &str, content: &str, reason: &Reason) -> Value {
    json!({ "kind": "mod", "source": "modrinth", "project": project, "version": format!("{project}0"),
        "name": "a name that somebody made up", "versionName": "0", "file": format!("mods/{project}.jar"),
        "size": content.len(), "sha512": hash::<Sha512>(content), "reason": reason, "enabled": true })
}

fn instance(case: &Case) -> Trial {
    let trial = trial(&[iris(), sodium(), zoom()], &[SUN]);
    if case.is_vanilla {
        is_vanilla(&trial, &[FITS]);
    }
    let mut known = serde_json::Map::new();
    for (name, one, game) in &case.files {
        fs::write(trial.mods().join(name), one.1).unwrap();
        let mut build = build(&trial.server, one);
        build["game_versions"] = json!([game]);
        known.insert(hash::<Sha512>(one.1), build);
    }
    says(&trial.server, "/v2/version_files", Value::Object(known));
    let lock = json!({ "schema": 1, "content": case.content, "waiting": case.waiting });
    fs::write(root_of(&trial).join("content.lock.json"), lock.to_string()).unwrap();
    preset(&trial, &[], &[SUN]);
    trial
}

async fn answer(case: &Case, way: Way) -> Answer {
    let trial = instance(case);
    let core = &trial.core;
    let replaced = match way {
        Way::AddMods => {
            let plan = core.plan_mod("modded", IRIS).await.unwrap();
            assert_eq!(trial.add(IRIS).await.state, TaskState::Finished);
            plan.replaces
        }
        Way::IrisButton => {
            let IrisPlan::Ready(comes) = core.plan_iris("modded").await.unwrap() else {
                panic!("Iris does not come: {}", case.what);
            };
            let begun = core.add_iris("modded", false).await.unwrap();
            let task = trial.end_of(begun.task().unwrap()).await;
            assert_eq!(task.state, TaskState::Finished);
            comes.replaced
        }
        Way::Preset => {
            let plan = plan_preset(&trial).await;
            apply(&trial).await;
            plan.turned_off
        }
    };
    let lock = Lock::read(&root_of(&trial)).unwrap();
    let why = lock.mods().find(|one| one.project == "sodium");
    let why = why.map(|one| one.reason.clone());
    (replaced, trial.names(), why)
}

/// Every way to Iris sees the same mods and turns the same ones off.
#[tokio::test]
async fn every_way_in_gives_the_same_answer() {
    let case = |what, files: &[There]| Case {
        what,
        is_vanilla: false,
        files: files.to_vec(),
        content: vec![],
        waiting: vec![],
    };
    let iris_jar = format!("{IRIS}.jar");
    let iris_jar = iris_jar.as_str();
    let by_hand = Some(Reason::User);
    let library = || Reason::Dependency { id: IRIS.into() };
    let lamps = || Reason::Dependency { id: "lamps".into() };
    let waits =
        json!({ "file": "sodium.jar", "sha512": hash::<Sha512>(sodium().1), "change": "turnOff" });
    let cases: [Expected; 8] = [
        (
            Case {
                content: vec![entry("sodium", sodium().1, &lamps())],
                waiting: vec![waits],
                ..case(
                    "a file that waits to be turned off",
                    &[("sodium.jar", sodium(), FITS)],
                )
            },
            &[],
            &[iris_jar, "sodium.jar"],
            Some(lamps()),
        ),
        (
            case(
                "a library that fits beside one for another version, both on",
                &[("a.jar", old_sodium(), OLD), ("b.jar", sodium(), FITS)],
            ),
            &["SODIUM"],
            &[iris_jar, "a.jar.disabled", "b.jar"],
            None,
        ),
        (
            Case {
                // The first one names a file that is not there.
                content: vec![
                    entry("sodium", "nothing", &lamps()),
                    entry("sodium", old_sodium().1, &Reason::User),
                ],
                ..case(
                    "two entries of one project",
                    &[("old.jar", old_sodium(), OLD)],
                )
            },
            &["SODIUM"],
            &[iris_jar, "old.jar.disabled", "sodium.jar"],
            by_hand.clone(),
        ),
        (
            case(
                "two files of one mod for another version",
                &[("a.jar", old_sodium(), OLD), ("b.jar", old_sodium(), OLD)],
            ),
            &["SODIUM"],
            &[iris_jar, "a.jar.disabled", "b.jar.disabled", "sodium.jar"],
            by_hand,
        ),
        (
            Case {
                content: vec![entry("sodium", zoom().1, &lamps())],
                ..case(
                    "a lockfile that calls a file Sodium",
                    &[("zoom.jar", zoom(), OLD)],
                )
            },
            &[],
            &[iris_jar, "sodium.jar", "zoom.jar"],
            Some(library()),
        ),
        (
            Case {
                content: vec![entry(IRIS, zoom().1, &lamps())],
                ..case(
                    "a lockfile that calls a file Iris",
                    &[("zoom.jar", zoom(), FITS)],
                )
            },
            &[],
            &[iris_jar, "sodium.jar", "zoom.jar"],
            Some(library()),
        ),
        (
            Case {
                is_vanilla: true,
                ..case(
                    "one that fits beside one for another version, both on",
                    &[("a.jar", old_iris(), OLD), ("b.jar", iris(), FITS)],
                )
            },
            &["Iris"],
            &["a.jar.disabled", "b.jar", "sodium.jar"],
            Some(library()),
        ),
        (
            Case {
                is_vanilla: true,
                ..case(
                    "the same where nothing has to come",
                    &[
                        ("a.jar", old_iris(), OLD),
                        ("b.jar", iris(), FITS),
                        ("sodium.jar", sodium(), FITS),
                    ],
                )
            },
            &["Iris"],
            &["a.jar.disabled", "b.jar", "sodium.jar"],
            None,
        ),
    ];
    for (case, replaced, names, why) in cases {
        let expected = (
            replaced.iter().map(|one| (*one).to_owned()).collect(),
            names.iter().map(|one| (*one).to_owned()).collect(),
            why,
        );
        for way in [Way::AddMods, Way::IrisButton, Way::Preset] {
            // An instance without a mod loader has no Add mods.
            if case.is_vanilla && way == Way::AddMods {
                continue;
            }
            assert_eq!(answer(&case, way).await, expected, "{}, {way:?}", case.what);
        }
    }
}

/// The name of its file does not decide.
#[tokio::test]
async fn of_two_files_that_are_off_the_one_that_fits_is_turned_on() {
    let (a, b) = ("a.jar.disabled", "b.jar.disabled");
    for (old, fits, expected) in [(a, b, [a, "b.jar"]), (b, a, ["a.jar", b])] {
        let trial = instance(&Case {
            what: "both off",
            is_vanilla: false,
            files: vec![(old, old_sodium(), OLD), (fits, sodium(), FITS)],
            content: vec![],
            waiting: vec![],
        });
        preset(&trial, &["sodium"], &[]);
        apply(&trial).await;
        assert_eq!(trial.names(), expected);
    }
}
