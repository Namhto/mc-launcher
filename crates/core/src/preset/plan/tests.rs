use std::collections::BTreeMap;

use mc_launcher_test_server::{Answer, Server};
use serde::Deserialize;
use serde_json::{Value, json};

use super::*;
use crate::content::modrinth::recorded;
use crate::content::{SourceId, Stage};
use crate::error::ErrorCode;
use crate::loader::LoaderKind;
use crate::preset::Entry;
use crate::store::DataFolder;
use crate::{Core, Outside};

/// The example preset, with the name of the page of each mod.
const EXAMPLE: [&str; 12] = [
    "fabric-api",
    "sodium",
    "lithium",
    "ferrite-core",
    "entityculling",
    "immediatelyfast",
    "iris",
    "appleskin",
    "xaeros-minimap",
    "modmenu",
    "zoomify",
    "betterf3",
];

/// The versions of the game that matter here, the newest first.
const GAMES: [&str; 6] = ["26.4.1", "26.4", "26.3", "1.21.11", "1.20.1", "1.20"];

/// What Modrinth said about the mods of the example and what they need, as `README.md` beside it tells.
#[derive(Deserialize)]
struct Recorded {
    projects: Vec<Page>,
    builds: BTreeMap<String, Vec<Value>>,
}

#[derive(Deserialize)]
struct Page {
    id: String,
    slug: String,
    title: String,
}

impl Recorded {
    fn read() -> Self {
        let file = include_str!("../../../tests/fixtures/modrinth/example-preset.json");
        serde_json::from_str(file).unwrap()
    }

    fn id(&self, slug: &str) -> String {
        let page = self.projects.iter().find(|one| one.slug == slug);
        page.unwrap().id.clone()
    }

    /// All that the source would say for a version of the game.
    fn told(&self, game: &str) -> Told {
        let mut told = Told::default();
        for page in &self.projects {
            let id = &page.id;
            told.names.insert(id.clone(), Some(page.title.clone()));
            let mut builds = recorded(self.builds[id].clone());
            let games = builds.iter().flat_map(|build| build.games.clone());
            told.games.insert(id.clone(), games.collect());
            builds.retain(|build| build.games.iter().any(|one| one == game));
            told.builds.insert(id.clone(), builds);
        }
        told
    }

    fn example(&self) -> Preset {
        let entries = EXAMPLE.map(|slug| Entry::new(SourceId::Modrinth, self.id(slug)));
        preset(entries)
    }
}

fn preset(entries: impl IntoIterator<Item = Entry>) -> Preset {
    let mut preset = Preset::new("Example", LoaderKind::Fabric);
    preset.entries = entries.into_iter().collect();
    preset
}

/// The plan, from answers that are all there.
fn planned(preset: &Preset, told: &Told, there: &HashMap<String, Present>) -> PresetPlan {
    let games = GAMES.map(String::from);
    match work_out(preset, there, &games, told).unwrap() {
        Worked::Out(plan) => plan,
        Worked::Asks(questions) => panic!("still to ask: {questions:?}"),
    }
}

/// The names of the entries that give this.
fn names(plan: &PresetPlan, is_it: impl Fn(&Gives) -> bool) -> Vec<&str> {
    let entries = plan.entries.iter().filter(|one| is_it(&one.gives));
    entries.map(|one| one.name.as_str()).collect()
}

fn added(plan: &PresetPlan) -> Vec<(&str, &str)> {
    let added = plan.added.iter();
    added
        .map(|one| (one.name.as_str(), one.needed_by.name.as_str()))
        .collect()
}

#[test]
fn the_example_preset_gives_nine_mods_one_beta_and_one_library_on_26_4_1() {
    let recorded = Recorded::read();

    let plan = planned(
        &recorded.example(),
        &recorded.told("26.4.1"),
        &HashMap::new(),
    );

    let ready = names(&plan, |gives| matches!(gives, Gives::Ready { .. }));
    let expected = [
        "Fabric API",
        "Sodium",
        "Lithium",
        "FerriteCore",
        "Entity Culling",
        "ImmediatelyFast",
        "Iris Shaders",
        "AppleSkin",
        "Xaero's Minimap",
    ];
    assert_eq!(ready, expected);
    let beta = |gives: &Gives| matches!(gives, Gives::Unfinished(build) if build.stage == Stage::Beta && build.version == "22.0.0-rc.3");
    assert_eq!(names(&plan, beta), ["Mod Menu"]);
    let missing = |gives: &Gives| matches!(gives, Gives::Missing { newest_game: Some(game) } if game == "26.3");
    assert_eq!(names(&plan, missing), ["Zoomify (Zoom)", "BetterF3"]);
    assert_eq!(added(&plan), [("Text Placeholder API", "Mod Menu")]);
    assert_eq!((plan.problems, plan.torn), (vec![], vec![]));
}

#[test]
fn the_example_preset_gives_everything_on_older_versions() {
    let recorded = Recorded::read();
    for game in ["26.3", "1.21.11", "1.20.1"] {
        let plan = planned(&recorded.example(), &recorded.told(game), &HashMap::new());

        let ready = names(&plan, |gives| matches!(gives, Gives::Ready { .. }));
        assert_eq!(ready.len(), EXAMPLE.len(), "{game}: {:?}", plan.entries);
        // Zoomify names a library for another loader too, which is none of a player of Fabric's business.
        assert_eq!(plan.problems, [], "{game}");
        assert!(
            added(&plan)
                .iter()
                .all(|(name, _)| *name != "Kotlin Lang Forge")
        );
    }
}

#[test]
fn a_chosen_build_is_taken_where_it_fits() {
    let recorded = Recorded::read();
    let sodium = recorded.id("sodium");
    let builds = recorded.told("1.20.1").builds[&sodium].clone();
    let old = builds.last().unwrap();
    assert_ne!(old.id, builds[0].id, "there are two");
    let mut entry = Entry::new(SourceId::Modrinth, &*sodium);
    entry.version = Some(old.id.clone());
    let preset = preset([entry]);

    let gives = |game: &str| {
        let plan = planned(&preset, &recorded.told(game), &HashMap::new());
        plan.entries[0].gives.clone()
    };

    let Gives::Ready { build, is_another } = gives("1.20.1") else {
        panic!("not ready");
    };
    assert_eq!((build.id, is_another), (old.id.clone(), false));
    let Gives::Ready { build, is_another } = gives("26.4.1") else {
        panic!("not ready");
    };
    assert_ne!(build.id, old.id);
    assert!(is_another);
}

#[test]
fn what_is_there_what_is_gone_and_what_is_no_mod_is_said() {
    let recorded = Recorded::read();
    let mut told = recorded.told("26.4.1");
    told.names.insert("gone".into(), None);
    told.builds.insert("gone".into(), vec![]);
    let sodium = recorded.id("sodium");
    let present = Present {
        file: "mods/sodium.jar".into(),
        is_on: true,
        name: None,
        build: told.builds[&sodium][0].clone(),
        is_new: false,
    };
    let mut pack = Entry::new(SourceId::Modrinth, "pack");
    pack.kind = Kind::DataPack;
    told.names.insert("pack".into(), Some("A pack".into()));
    let entries = [
        Entry::new(SourceId::Modrinth, &*sodium),
        Entry::new(SourceId::Modrinth, "gone"),
        pack,
    ];

    let plan = planned(&preset(entries), &told, &by_project(vec![present]));

    let gives: Vec<_> = plan
        .entries
        .into_iter()
        .map(|one| (one.name, one.gives))
        .collect();
    let expected = [
        ("Sodium".into(), Gives::There),
        ("gone".into(), Gives::Gone),
        ("A pack".into(), Gives::NotAMod),
    ];
    assert_eq!(gives, expected);
}

/// A build of a project that is for 26.4.1, and what it needs: a project and one build of it, or any.
fn build(id: &str, project: &str, needs: &[(&str, Option<&str>)]) -> Build {
    recorded(vec![sent(id, project, needs)]).remove(0)
}

/// The same as Modrinth sends it.
fn sent(id: &str, project: &str, needs: &[(&str, Option<&str>)]) -> Value {
    let needs = needs.iter().map(|(project, build)| {
        json!({ "project_id": project, "version_id": build, "dependency_type": "required" })
    });
    let needs: Vec<Value> = needs.collect();
    let hashes = json!({ "sha1": "0".repeat(40), "sha512": "0".repeat(128) });
    json!({
        "id": id,
        "project_id": project,
        "version_number": id,
        "version_type": "release",
        // The last sign of the ID is the day.
        "date_published": format!("2026-12-0{}T00:00:00Z", id.chars().last().unwrap()),
        "game_versions": ["26.4.1"],
        "dependencies": needs,
        "files": [{
            "url": format!("https://cdn.modrinth.com/{id}.jar"),
            "filename": format!("{id}.jar"),
            "size": 1,
            "primary": true,
            "hashes": hashes,
        }],
    })
}

/// What the source says when it has these alone. The newest build of each comes first.
fn told_of(builds: impl IntoIterator<Item = Build>) -> Told {
    let mut told = Told::default();
    for build in builds {
        let project = &build.project;
        told.names
            .insert(project.clone(), Some(project.to_uppercase()));
        told.games.insert(project.clone(), build.games.clone());
        let list = told.builds.entry(project.clone()).or_default();
        list.push(build);
        list.sort_by_key(|build| std::cmp::Reverse(build.published));
    }
    told
}

fn entry(project: &str, version: Option<&str>) -> Entry {
    let mut entry = Entry::new(SourceId::Modrinth, project);
    entry.version = version.map(Into::into);
    entry
}

/// The build that comes for an entry.
fn comes(plan: &PresetPlan, project: &str) -> String {
    let entry = plan.entries.iter().find(|one| one.project == project);
    match &entry.unwrap().gives {
        Gives::Ready { build, .. } | Gives::Unfinished(build) => build.id.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_builds_of_one_mod_that_are_wanted_at_once_are_a_conflict() {
    let named = |project: &str| NamedMod {
        project: project.into(),
        name: project.to_uppercase(),
    };
    let told = told_of([
        build("lib1", "lib", &[]),
        build("lib2", "lib", &[]),
        build("lib3", "lib", &[]),
        build("one1", "one", &[("lib", Some("lib1"))]),
        build("two1", "two", &[("lib", Some("lib2"))]),
        // This one takes any, and this one asks for one that is not for this version of the game.
        build("any1", "any", &[("lib", None)]),
        build("odd1", "odd", &[("lib", Some("lib9"))]),
    ]);
    let all = ["one", "two", "any", "odd"].map(|project| entry(project, None));

    let plan = planned(&preset(all.clone()), &told, &HashMap::new());

    let torn = |is_named_by_the_preset| Torn {
        what: named("lib"),
        wanted_by: vec![named("one"), named("two")],
        is_named_by_the_preset,
    };
    assert_eq!(plan.torn, [torn(false)]);
    assert_eq!(plan.added.len(), 1);
    assert_eq!(plan.added[0].build.as_ref().unwrap().id, "lib2");
    assert_eq!(plan.added[0].needed_by, named("one"));

    // The one that the player chose comes, whatever a mod names.
    let [one, two, any, odd] = all;
    let with_lib = preset([
        one.clone(),
        two,
        any.clone(),
        odd.clone(),
        entry("lib", Some("lib1")),
    ]);
    let plan = planned(&with_lib, &told, &HashMap::new());
    assert_eq!(comes(&plan, "lib"), "lib1");
    assert_eq!(plan.torn, [torn(true)]);
    assert_eq!(plan.added, []);

    // One that does not fit has no say.
    let [_, two, ..] = ["one", "two"].map(|project| entry(project, None));
    let in_vain = preset([one.clone(), two, entry("lib", Some("lib9"))]);
    let plan = planned(&in_vain, &told, &HashMap::new());
    assert_eq!(comes(&plan, "lib"), "lib2");
    assert_eq!(plan.torn, [torn(false)]);

    // One wish alone is none, also beside mods that take any.
    let plan = planned(
        &preset([one, any, odd, entry("lib", None)]),
        &told,
        &HashMap::new(),
    );
    assert_eq!(comes(&plan, "lib"), "lib1");
    assert_eq!(plan.torn, []);
}

#[test]
fn a_preset_that_takes_betas_takes_the_newest_one_without_a_question() {
    let mut beta = build("lib2", "lib", &[]);
    beta.stage = Stage::Beta;
    let mut alpha = build("lib3", "lib", &[]);
    alpha.stage = Stage::Alpha;
    let told = told_of([build("lib1", "lib", &[]), beta, alpha]);
    let mut preset = preset([entry("lib", None)]);

    for (builds, expected) in [
        (Stage::Release, "lib1"),
        (Stage::Beta, "lib2"),
        (Stage::Alpha, "lib3"),
    ] {
        preset.builds = builds;
        let plan = planned(&preset, &told, &HashMap::new());
        assert_eq!(comes(&plan, "lib"), expected);
        assert!(matches!(plan.entries[0].gives, Gives::Ready { .. }));
    }
}

/// The same build, less finished.
fn beta(mut build: Build) -> Build {
    build.stage = Stage::Beta;
    build
}

#[test]
fn only_the_preset_can_say_that_an_unfinished_build_will_do() {
    let betas = ["lib1", "lib2"].map(|id| beta(build(id, "lib", &[])));
    let names_one = build("one1", "one", &[("lib", Some("lib1"))]);
    let told = told_of(betas.clone().into_iter().chain([names_one.clone()]));
    let gives = |version: Option<&str>, told: &Told| {
        let preset = preset([entry("lib", version), entry("one", None)]);
        planned(&preset, told, &HashMap::new())
            .entries
            .remove(0)
            .gives
    };

    // The preset names it.
    let ready = |build: &Build| Gives::Ready {
        build: Box::new(build.clone()),
        is_another: false,
    };
    assert_eq!(gives(Some("lib1"), &told), ready(&betas[0]));
    // Another mod names it, and there is nothing finished.
    let unfinished = Gives::Unfinished(Box::new(betas[0].clone()));
    assert_eq!(gives(None, &told), unfinished);
    // There is a finished one too.
    let all = betas
        .clone()
        .into_iter()
        .chain([names_one, build("lib3", "lib", &[])]);
    assert_eq!(gives(None, &told_of(all)), ready(&betas[0]));
}

#[test]
fn a_library_is_as_finished_as_the_preset_asks_for() {
    let told = told_of([
        beta(build("lib1", "lib", &[])),
        build("one1", "one", &[("lib", None)]),
    ]);
    let mut preset = preset([entry("one", None)]);

    let plan = planned(&preset, &told, &HashMap::new());
    assert!(
        matches!(plan.problems[..], [ModProblem::Unfinished { .. }]),
        "{:?}",
        plan.problems
    );

    preset.builds = Stage::Beta;
    let plan = planned(&preset, &told, &HashMap::new());
    assert_eq!(plan.problems, []);
    assert_eq!(plan.added.len(), 1);
}

#[test]
fn a_mod_that_cannot_be_had_is_a_problem_for_the_one_that_needs_it() {
    let mut told = told_of([build("top1", "top", &[("none", None)])]);
    told.names.insert("none".into(), Some("NONE".into()));
    told.builds.insert("none".into(), vec![]);
    told.games.insert(
        "none".into(),
        vec!["1.20".into(), "26.3".into(), "26.4".into()],
    );

    // It is in the preset too, and stands before the other one.
    let plan = planned(
        &preset([entry("none", None), entry("top", None)]),
        &told,
        &HashMap::new(),
    );

    let newest_game = Some("26.4".into());
    assert_eq!(plan.entries[0].gives, Gives::Missing { newest_game });
    let named = |project: &str| NamedMod {
        project: project.into(),
        name: project.to_uppercase(),
    };
    let missing = ModProblem::Missing {
        needed: named("none"),
        needed_by: named("top"),
    };
    assert_eq!(plan.problems, [missing]);
}

#[test]
fn what_is_not_known_yet_is_asked_for_and_nothing_twice() {
    let asks =
        |told: &Told| match work_out(&preset([entry("top", None)]), &HashMap::new(), &[], told)
            .unwrap()
        {
            Worked::Asks(questions) => format!("{questions:?}"),
            Worked::Out(plan) => format!("{plan:?}"),
        };
    let all = told_of([
        build("top1", "top", &[("lib", None)]),
        build("lib1", "lib", &[]),
    ]);
    let mut told = Told::default();

    assert_eq!(asks(&told), r#"{Name("top"), Builds("top")}"#);
    told.names.insert("top".into(), Some("TOP".into()));
    told.builds.insert("top".into(), all.builds["top"].clone());
    assert_eq!(asks(&told), r#"{Name("lib"), Builds("lib")}"#);
    told.names.insert("lib".into(), Some("LIB".into()));
    told.builds.insert("lib".into(), all.builds["lib"].clone());
    assert!(asks(&told).starts_with("PresetPlan"));
}

#[tokio::test]
async fn the_core_asks_for_the_version_and_the_loader_and_names_the_newest_version_there_is() {
    let server = Server::start();
    let says = |path: &str, answers: Vec<Value>| {
        let answers = answers.into_iter();
        server.serve(path, answers.map(|one| Answer::file(one.to_string())));
    };
    let versions = ["26.4.1", "26.3", "1.20.1"].map(|id| {
        json!({ "id": id, "type": "release", "url": server.url("/version.json"),
            "sha1": "0".repeat(40), "releaseTime": "2026-12-01T00:00:00+00:00", "complianceLevel": 1 })
    });
    let latest = json!({ "release": "26.4.1", "snapshot": "26.4.1" });
    says(
        "/versions.json",
        vec![json!({ "latest": latest, "versions": versions })],
    );
    let page = |id: &str| json!({ "id": id, "slug": id, "title": id.to_uppercase(), "description": "", "downloads": 1 });
    says("/v2/projects", vec![json!([page("ready"), page("later")])]);
    let sent = |id: &str, project: &str, games: &[&str]| {
        let mut sent = sent(id, project, &[]);
        sent["game_versions"] = json!(games);
        sent["files"][0]["url"] = json!(server.url("/a.jar"));
        sent
    };
    let mut beta = sent("ready2", "ready", &["26.4.1"]);
    beta["version_type"] = json!("beta");
    says(
        "/v2/project/ready/version",
        vec![json!([sent("ready1", "ready", &["26.4.1"]), beta])],
    );
    // Nothing for the version, and then what it has for any other.
    let others = json!([
        sent("later2", "later", &["1.20.1"]),
        sent("later1", "later", &["26.3"])
    ]);
    says("/v2/project/later/version", vec![json!([]), others]);

    let root = tempfile::tempdir().unwrap();
    let mut outside = Outside::default();
    outside.net.http_to_this_computer = true;
    outside.net.tries = 1;
    outside.meta.versions = server.url("/versions.json");
    outside.content.modrinth = server.url("/v2");
    outside.content.hosts = vec!["127.0.0.1".into()];
    let core = Core::with_outside(DataFolder::open(root.path()).unwrap(), outside, |_| {});
    let mut wanted = preset([entry("ready", None), entry("later", None)]);
    wanted.builds = Stage::Beta;
    let id = crate::preset::create(root.path(), wanted).unwrap().id;

    let plan = core.plan_preset(&id, "26.4.1").await.unwrap();

    assert_eq!(comes(&plan, "ready"), "ready2");
    let newest_game = Some("26.3".into());
    assert_eq!(plan.entries[1].gives, Gives::Missing { newest_game });
    let asked = server.requests_for("/v2/project/ready/version");
    let asked = &asked[0].path;
    for part in ["fabric", "26.4.1"] {
        assert!(asked.contains(part), "{asked}");
    }
    let gone = core.plan_preset("none", "26.4.1").await.unwrap_err();
    assert_eq!(gone.code, ErrorCode::InvalidInput);
}
