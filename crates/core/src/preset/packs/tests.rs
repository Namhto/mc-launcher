use std::fs;

use mc_launcher_test_server::{Answer, Server};
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::Sha512;

use super::*;
use crate::busy::InstanceWork;
use crate::content::add::tests::{
    Mod, Trial, are_known_for, build, error_of, hash, is_vanilla, loader_of, needs, old_sodium,
    root_of, says, sodium,
};
use crate::content::change::ModChange;
use crate::content::iris::PROJECT as IRIS;
use crate::content::iris::tests::{iris, old_iris};
use crate::content::lock::Reason;
use crate::content::packs::tests::{a_pack, a_shader_pack};
use crate::content::plan::ModProblem;
use crate::content::portable::PresetOf;
use crate::content::{Kind, Stage};
use crate::preset::PresetChange;
use crate::preset::apply::{ForShaders, PackResult, PlannedResult, PresetPlanSeen};
use crate::preset::matrix::Cell;
use crate::task::{Task, TaskState};

/// A pack that the stand-in for Modrinth has: its project, its kind, and the version of the game that its build is for.
pub(crate) type Pack = (&'static str, PackKind, &'static str);

const FANCY: Pack = ("fancy", PackKind::Resource, "26.4.1");
const PLAIN: Pack = ("plain", PackKind::Resource, "26.4.1");
const OLD: Pack = ("old", PackKind::Resource, "1.20.1");
pub(crate) const SUN: Pack = ("sun", PackKind::Shader, "26.4.1");
const MIST: Pack = ("mist", PackKind::Shader, "1.21.1");

fn content((project, kind, _): Pack) -> Vec<u8> {
    kind.pick(a_pack(project, 88), a_shader_pack(project))
}

/// The build of a pack as Modrinth sends it.
fn build_of(server: &Server, one: Pack) -> Value {
    let (project, _, game) = one;
    let content = content(one);
    let hashes = json!({ "sha1": hash::<Sha1>(&content), "sha512": hash::<Sha512>(&content) });
    let file = json!({ "url": server.url(&format!("/{project}.zip")), "filename": format!("{project}.zip"),
        "size": content.len(), "hashes": hashes });
    json!({ "id": format!("{project}1"), "project_id": project, "version_number": "v1",
        "version_type": "release", "date_published": "2026-12-01T00:00:00Z",
        "game_versions": [game], "files": [file] })
}

/// Modrinth has these mods and packs, and knows the files of all of them.
pub(crate) fn trial(mods: &[Mod], packs: &[Pack]) -> Trial {
    let trial = Trial::new(mods, &[]);
    let about = |project: &str| {
        json!({ "id": project, "slug": project, "title": project.to_uppercase(), "description": "",
            "downloads": 1, "game_versions": [], "updated": "2026-12-01T00:00:00Z" })
    };
    let mut known = serde_json::Map::new();
    let mut all: Vec<Value> = Vec::new();
    for one in mods {
        says(
            &trial.server,
            &format!("/v2/project/{}", one.0),
            about(one.0),
        );
        known.insert(hash::<Sha512>(one.1), build(&trial.server, one));
        all.push(about(one.0));
    }
    for one in packs {
        let project = one.0;
        let content = content(*one);
        let build = build_of(&trial.server, *one);
        says(
            &trial.server,
            &format!("/v2/project/{project}/version"),
            json!([build]),
        );
        known.insert(hash::<Sha512>(&content), build);
        let path = format!("/{project}.zip");
        trial
            .server
            .serve(&path, [Answer::status(200).body(content)]);
        all.push(about(project));
    }
    says(&trial.server, "/v2/version_files", Value::Object(known));
    says(&trial.server, "/v2/projects", json!(all));
    trial
}

/// The preset "mine" with these mods, and then with these packs.
pub(crate) fn preset(trial: &Trial, mods: &[&str], packs: &[Pack]) {
    let mods = mods
        .iter()
        .map(|project| json!({ "source": "modrinth", "project": project }));
    let packs = packs.iter().map(|(project, kind, _)| {
        json!({ "source": "modrinth", "project": project, "kind": kind.pick("resourcepack", "shaderpack") })
    });
    let entries: Vec<Value> = mods.chain(packs).collect();
    let all = json!({ "schema": 1, "name": "Mine", "loader": "fabric", "entries": entries });
    let folder = trial.root.path().join("presets");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("mine.json"), all.to_string()).unwrap();
}

async fn plan_without(trial: &Trial, skipped: &[&str]) -> PresetPlanSeen {
    let skipped = skipped.iter().map(|one| (*one).to_owned()).collect();
    trial
        .core
        .plan_preset("modded", "mine", skipped)
        .await
        .unwrap()
}

pub(crate) async fn plan(trial: &Trial) -> PresetPlanSeen {
    plan_without(trial, &[]).await
}

async fn apply_without(trial: &Trial, skipped: &[&str]) -> Task {
    let token = plan_without(trial, skipped).await.token;
    let skipped = skipped.iter().map(|one| (*one).to_owned()).collect();
    let begun = trial
        .core
        .apply_preset("modded", "mine", skipped, &token)
        .await;
    trial.end_of(begun.unwrap().task().unwrap()).await
}

pub(crate) async fn apply(trial: &Trial) -> Task {
    let task = apply_without(trial, &[]).await;
    assert_eq!(task.state, TaskState::Finished, "{}", &*task.stage);
    task
}

/// What becomes of each pack.
fn results(plan: &PresetPlanSeen) -> Vec<(&str, PackResult)> {
    let packs = plan.packs.iter();
    packs
        .map(|one| (one.project.as_str(), one.result.clone()))
        .collect()
}

/// The packs that are on, beginning with the one that wins.
async fn on(trial: &Trial, kind: PackKind) -> Vec<String> {
    let packs = trial.core.instance_packs("modded", kind).await.unwrap();
    let packs = packs.into_iter().filter(|pack| pack.is_on);
    packs.map(|pack| pack.name).collect()
}

fn folder(trial: &Trial, kind: PackKind) -> PathBuf {
    instance::packs_of(trial.root.path(), "modded", kind).unwrap()
}

/// The names of the shader packs in the folder.
fn packs_there(trial: &Trial) -> Vec<String> {
    let files = fs::read_dir(folder(trial, PackKind::Shader)).unwrap();
    let names = files.map(|one| one.unwrap().file_name().into_string().unwrap());
    names.collect()
}

/// The player has put this file there.
fn put(trial: &Trial, name: &str, one: Pack) {
    let folder = folder(trial, one.1);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(name), content(one)).unwrap();
}

fn listed(trial: &Trial, files: &str) {
    let options = root_of(trial).join(".minecraft/options.txt");
    fs::write(options, format!("resourcePacks:[{files}]\n")).unwrap();
}

fn for_another(game: &str) -> PackResult {
    PackResult::ForAnother {
        game: Some(game.to_owned()),
    }
}

#[tokio::test]
async fn resource_packs_come_into_a_vanilla_instance_in_the_order_of_the_preset() {
    let trial = trial(&[], &[FANCY, OLD]);
    is_vanilla(&trial, &[]);
    preset(&trial, &[], &[OLD, FANCY]);
    put(&trial, "Own.zip", PLAIN);
    listed(&trial, "\"file/Own.zip\"");

    let seen = plan(&trial).await;
    // One without a build for the version comes in its newest one, and the plan says which version that is for.
    let expected = [("old", for_another("1.20.1")), ("fancy", PackResult::Ready)];
    assert_eq!(results(&seen), expected);
    assert_eq!((seen.files, seen.changes, seen.is_plain), (2, true, false));
    let size = |one| content(one).len() as u64;
    assert_eq!(seen.bytes, size(OLD) + size(FANCY));
    assert_eq!((seen.iris, seen.adds_fabric), (None, false));
    assert!(!folder(&trial, PackKind::Resource).join("old.zip").exists());

    let task = apply(&trial).await;
    assert_eq!(&*task.stage, "Mine is applied");
    assert_eq!(
        on(&trial, PackKind::Resource).await,
        ["OLD", "FANCY", "Own"]
    );
    assert_eq!(loader_of(&trial), None);
    assert_eq!(trial.core.instance("modded").unwrap().presets, ["mine"]);

    let seen = plan(&trial).await;
    let there = [("old", PackResult::There), ("fancy", PackResult::There)];
    assert_eq!(results(&seen), there);
    assert!(!seen.changes);
}

#[tokio::test]
async fn a_pack_can_be_left_out() {
    let trial = trial(&[], &[FANCY, OLD]);
    preset(&trial, &[], &[OLD, FANCY]);
    let seen = plan_without(&trial, &["old"]).await;
    let skipped = PackResult::Skipped {
        is_for_another: true,
        game: Some("1.20.1".to_owned()),
    };
    assert_eq!(
        results(&seen),
        [("old", skipped), ("fancy", PackResult::Ready)]
    );
    assert_eq!(seen.files, 1);

    apply_without(&trial, &["old"]).await;
    assert_eq!(on(&trial, PackKind::Resource).await, ["FANCY"]);
}

#[tokio::test]
async fn packs_that_are_there_come_on_and_into_the_order_of_the_preset() {
    let trial = trial(&[], &[FANCY, PLAIN]);
    preset(&trial, &[], &[FANCY, PLAIN]);
    // Nobody has told the launcher what these files are, and they do not come twice.
    put(&trial, "Mine.zip", FANCY);
    put(&trial, "Other.zip", PLAIN);
    listed(&trial, "\"file/Mine.zip\"");
    let seen = plan(&trial).await;
    let expected = [
        ("fancy", PackResult::There),
        ("plain", PackResult::TurnedOn),
    ];
    assert_eq!(results(&seen), expected);
    assert_eq!((seen.files, seen.sorts_packs), (0, false));
    apply(&trial).await;
    assert_eq!(on(&trial, PackKind::Resource).await, ["Mine", "Other"]);

    // The last one of the list wins.
    listed(&trial, "\"file/Mine.zip\",\"file/Other.zip\"");
    let seen = plan(&trial).await;
    assert_eq!((seen.sorts_packs, seen.changes), (true, true));
    apply(&trial).await;
    assert_eq!(on(&trial, PackKind::Resource).await, ["Mine", "Other"]);
    let folder = fs::read_dir(folder(&trial, PackKind::Resource)).unwrap();
    assert_eq!(folder.count(), 2);
}

#[tokio::test]
async fn the_plan_says_when_the_packs_go_above_those_of_the_player() {
    let trial = trial(&[], &[FANCY, OLD]);
    preset(&trial, &[], &[FANCY, OLD]);
    // Nothing of the player's own is on.
    put(&trial, "Own.zip", PLAIN);
    assert!(!plan(&trial).await.packs_go_above);
    listed(&trial, "\"file/Own.zip\"");
    assert!(plan(&trial).await.packs_go_above);
    apply(&trial).await;
    assert_eq!(
        on(&trial, PackKind::Resource).await,
        ["FANCY", "OLD", "Own"]
    );
    // The player has put it at the top, and it stays there.
    listed(
        &trial,
        "\"file/old.zip\",\"file/fancy.zip\",\"file/Own.zip\"",
    );
    assert!(!plan(&trial).await.packs_go_above);
}

#[tokio::test]
async fn packs_that_are_there_go_above_as_well_the_first_time() {
    let trial = trial(&[], &[FANCY]);
    preset(&trial, &[], &[FANCY]);
    put(&trial, "Mine.zip", FANCY);
    put(&trial, "Own.zip", PLAIN);
    listed(&trial, "\"file/Own.zip\",\"file/Mine.zip\"");
    assert!(!plan(&trial).await.packs_go_above);
    listed(&trial, "\"file/Mine.zip\",\"file/Own.zip\"");
    let seen = plan(&trial).await;
    assert_eq!(results(&seen), [("fancy", PackResult::There)]);
    assert_eq!((seen.packs_go_above, seen.changes), (true, true));
    apply(&trial).await;
    assert_eq!(on(&trial, PackKind::Resource).await, ["Mine", "Own"]);
}

#[tokio::test]
async fn a_mod_that_is_new_in_the_preset_does_not_move_the_packs() {
    let own: Mod = ("one", "first", json!([]));
    let trial = trial(&[own], &[FANCY, OLD]);
    preset(&trial, &[], &[FANCY, OLD]);
    put(&trial, "Own.zip", PLAIN);
    apply(&trial).await;
    // The player wants another one to win.
    listed(
        &trial,
        "\"file/old.zip\",\"file/fancy.zip\",\"file/Own.zip\"",
    );
    preset(&trial, &["one"], &[FANCY, OLD]);
    assert!(!plan(&trial).await.sorts_packs);
    apply(&trial).await;
    assert_eq!(trial.names(), ["one.jar"]);
    assert_eq!(
        on(&trial, PackKind::Resource).await,
        ["Own", "FANCY", "OLD"]
    );
}

#[tokio::test]
async fn where_the_pack_is_chosen_in_the_game_there_is_no_order() {
    let trial = trial(&[], &[FANCY, PLAIN]);
    is_for(&trial, "1.6.4");
    preset(&trial, &[], &[FANCY, PLAIN]);
    apply(&trial).await;
    // A list from another version of the game says nothing here.
    listed(&trial, "\"file/fancy.zip\",\"file/plain.zip\"");
    let seen = plan(&trial).await;
    let there = [("fancy", PackResult::There), ("plain", PackResult::There)];
    assert_eq!(results(&seen), there);
    assert_eq!((seen.sorts_packs, seen.changes), (false, false));
    // There is no other one to go above either.
    put(&trial, "Own.zip", OLD);
    listed(&trial, "\"file/fancy.zip\",\"file/Own.zip\"");
    assert!(!plan(&trial).await.packs_go_above);
}

/// Gives the instance another version of the game.
fn is_for(trial: &Trial, game: &str) {
    let file = root_of(trial).join("instance.json");
    let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    kept["game"]["version"] = json!(game);
    fs::write(file, kept.to_string()).unwrap();
}

#[tokio::test]
async fn shader_packs_bring_iris_and_fabric_and_the_first_is_in_use() {
    let trial = trial(&[iris(), sodium()], &[SUN, MIST]);
    is_vanilla(&trial, &["26.4.1"]);
    preset(&trial, &[], &[MIST, SUN]);
    let seen = plan(&trial).await;
    let expected = [("mist", for_another("1.21.1")), ("sun", PackResult::Ready)];
    assert_eq!(results(&seen), expected);
    let comes = ForShaders::Comes {
        project: IRIS.to_owned(),
        version: Some("1".to_owned()),
        stage: Some(Stage::Release),
        bytes: Some("shaders".len() as u64),
    };
    assert_eq!(seen.iris, Some(comes));
    assert_eq!(seen.shader.as_deref(), Some("MIST"));
    // Iris has a place of its own, and what it needs is among the mods.
    let mods: Vec<&str> = seen.mods.iter().map(|one| one.project.as_str()).collect();
    assert_eq!(
        (mods, seen.files, seen.adds_fabric),
        (vec!["sodium"], 4, true)
    );

    apply(&trial).await;
    assert!(loader_of(&trial).is_some());
    assert!(trial.core.has_iris("modded").await.unwrap());
    assert_eq!(on(&trial, PackKind::Shader).await, ["MIST"]);
    // It is a mod of the player's own, so another version of the preset does not take it away.
    let lock = Lock::read(&root_of(&trial)).unwrap();
    let why = |project: &str| {
        lock.mods()
            .find(|one| one.project == project)
            .unwrap()
            .reason
            .clone()
    };
    assert_eq!(why(IRIS), Reason::User);
    assert_eq!(why("sodium"), Reason::Dependency { id: IRIS.into() });
    let seen = plan(&trial).await;
    assert_eq!((seen.changes, seen.iris), (false, None));
    preset(&trial, &[], &[]);
    assert!(plan(&trial).await.removed.is_empty());
}

#[tokio::test]
async fn once_the_instance_has_the_preset_the_player_chooses_the_shader_pack() {
    let trial = trial(&[iris(), sodium()], &[SUN, MIST]);
    preset(&trial, &[], &[MIST, SUN]);
    apply(&trial).await;
    let turn_on = crate::content::change::ModChange::TurnOn;
    trial
        .core
        .change_pack("modded", PackKind::Shader, "sun.zip", turn_on)
        .await
        .unwrap();
    let seen = plan(&trial).await;
    assert_eq!((seen.changes, seen.shader), (false, None));
}

#[tokio::test]
async fn shader_packs_come_without_iris_too() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    is_vanilla(&trial, &["26.4.1"]);
    preset(&trial, &[], &[SUN]);
    let seen = plan_without(&trial, &[IRIS]).await;
    let skipped = ForShaders::Skipped {
        project: IRIS.to_owned(),
    };
    assert_eq!(
        (seen.iris, seen.adds_fabric, seen.files),
        (Some(skipped), false, 1)
    );

    // Iris does not start without Sodium, which has builds for other versions alone.
    let mut old = build(&trial.server, &sodium());
    old["game_versions"] = json!(["1.21.1"]);
    // Each plan asks for this version, and then for which it has builds. There are three plans.
    let one = || [json!([]), json!([old])].map(|all| Answer::status(200).body(all.to_string()));
    let answers = [one(), one(), one()].concat();
    trial.server.serve("/v2/project/sodium/version", answers);
    let seen = plan(&trial).await;
    assert_eq!(
        (seen.iris, seen.mods.len(), seen.files),
        (Some(ForShaders::NoBuild), 0, 1)
    );

    apply(&trial).await;
    assert_eq!(on(&trial, PackKind::Shader).await, ["SUN"]);
    assert_eq!((loader_of(&trial), trial.names().len()), (None, 0));
}

#[tokio::test]
async fn shader_packs_come_where_no_mod_runs() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    is_vanilla(&trial, &["1.21.1"]);
    preset(&trial, &[], &[SUN]);
    let seen = plan(&trial).await;
    assert_eq!(
        (seen.iris, seen.files, seen.adds_fabric),
        (Some(ForShaders::NoFabric), 1, false)
    );
    apply(&trial).await;
    assert_eq!(on(&trial, PackKind::Shader).await, ["SUN"]);
}

#[tokio::test]
async fn iris_that_the_preset_or_the_instance_has_is_not_offered() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    preset(&trial, &[IRIS], &[SUN]);
    let seen = plan(&trial).await;
    assert_eq!((seen.iris, seen.mods[0].project.as_str()), (None, IRIS));

    preset(&trial, &[], &[SUN]);
    fs::write(trial.mods().join("iris.jar"), iris().1).unwrap();
    assert_eq!(plan(&trial).await.iris, None);
}

#[tokio::test]
async fn nothing_changes_when_a_mod_or_a_pack_cannot_be_fetched() {
    let own: Mod = ("one", "first", json!([]));
    let trial = trial(&[own], &[FANCY]);
    preset(&trial, &["one"], &[FANCY]);
    for path in ["/one.jar", "/fancy.zip"] {
        trial.server.serve(path, [Answer::status(404)]);
        let error = error_of(apply_without(&trial, &[]).await);
        assert!(error.message.ends_with("was changed."), "{error:?}");
        assert!(trial.names().is_empty());
        assert!(on(&trial, PackKind::Resource).await.is_empty());
        let files = fs::read_dir(folder(&trial, PackKind::Resource));
        assert_eq!(files.map_or(0, Iterator::count), 0);
        let lock = Lock::read(&root_of(&trial)).unwrap();
        assert!(lock.content.is_empty());
        assert!(trial.core.instance("modded").unwrap().presets.is_empty());
        trial
            .server
            .serve("/one.jar", [Answer::status(200).body(own_content())]);
    }
    let aside = fs::read_dir(trial.root.path().join(PACKS));
    assert_eq!(aside.map_or(0, Iterator::count), 0);
}

/// The file of a pack is gone, and so the pack comes again, but not when the mods fail.
#[tokio::test]
async fn what_the_lockfile_said_about_a_pack_is_there_again_after_a_failure() {
    let own: Mod = ("one", "first", json!([]));
    let trial = trial(&[own], &[FANCY]);
    preset(&trial, &[], &[FANCY]);
    apply(&trial).await;
    fs::remove_file(folder(&trial, PackKind::Resource).join("fancy.zip")).unwrap();
    let before = Lock::read(&root_of(&trial)).unwrap().content;
    assert_eq!(before.len(), 1);

    preset(&trial, &["one"], &[FANCY]);
    trial.server.serve("/one.jar", [Answer::status(404)]);
    let seen = plan(&trial).await;
    assert_eq!(results(&seen), [("fancy", PackResult::Ready)]);
    error_of(apply_without(&trial, &[]).await);
    assert_eq!(Lock::read(&root_of(&trial)).unwrap().content, before);
}

fn own_content() -> &'static str {
    "first"
}

#[tokio::test]
async fn packs_alone_leave_the_way_back_as_it_was() {
    let own: Mod = ("one", "first", json!([]));
    let trial = trial(&[own], &[FANCY]);
    preset(&trial, &["one"], &[]);
    apply(&trial).await;
    let last = Lock::read(&root_of(&trial)).unwrap().last_update;
    assert!(last.is_some());
    preset(&trial, &["one"], &[FANCY]);
    apply(&trial).await;
    let lock = Lock::read(&root_of(&trial)).unwrap();
    assert_eq!(lock.last_update, last);
    assert_eq!(lock.packs(PackKind::Resource).count(), 1);
}

#[tokio::test]
async fn a_new_instance_hears_the_same_before_it_is_there() {
    let trial = trial(&[iris(), sodium()], &[FANCY, SUN]);
    is_vanilla(&trial, &["26.4.1"]);
    preset(&trial, &[], &[FANCY]);
    let plan = || trial.core.plan_new_instance("mine", "26.4.1");
    let seen = plan().await.unwrap();
    assert_eq!(results(&seen), [("fancy", PackResult::Ready)]);
    assert!(seen.is_plain);

    preset(&trial, &[], &[SUN]);
    let seen = plan().await.unwrap();
    assert!(matches!(seen.iris, Some(ForShaders::Comes { .. })));
    // The player decides about Iris.
    assert!(!seen.is_plain);
    let seen = trial.core.plan_new_instance("mine", "1.8.9").await.unwrap();
    assert_eq!(seen.iris, Some(ForShaders::NoFabric));
}

/// The entries of a preset in its order.
fn entries(trial: &Trial, id: &str) -> Vec<String> {
    let all = trial.core.presets().unwrap().all;
    let one = all.into_iter().find(|one| one.id == id).unwrap();
    one.entries.into_iter().map(|one| one.project).collect()
}

#[tokio::test]
async fn the_packs_of_an_instance_go_into_its_preset_when_the_player_wants_them() {
    let own: Mod = ("one", "first", json!([]));
    let trial = trial(&[own], &[FANCY, OLD, SUN, MIST]);
    preset(&trial, &["one"], &[OLD, FANCY, MIST, SUN]);
    apply_without(&trial, &[IRIS]).await;
    fs::write(
        folder(&trial, PackKind::Resource).join("Own.zip"),
        a_pack("own", 88),
    )
    .unwrap();

    let told = trial.core.mods_for_preset("modded").await.unwrap().packs;
    let told: Vec<_> = told
        .iter()
        .map(|one| (one.kind, one.known.join(" "), one.off.join(" ")))
        .collect();
    let expected = [
        (
            PackKind::Resource,
            "OLD FANCY".to_owned(),
            "Own.zip".to_owned(),
        ),
        // The one in use stands first.
        (PackKind::Shader, "MIST SUN".to_owned(), String::new()),
    ];
    assert_eq!(told, expected);

    let save = |name: &'static str, of| trial.core.save_as_preset("modded", name, of);
    save("Without", PresetOf::Mods).await.unwrap();
    save("With", PresetOf::ModsAndPacks).await.unwrap();
    save("Alone", PresetOf::Packs).await.unwrap();
    assert_eq!(entries(&trial, "alone"), ["old", "fancy", "mist", "sun"]);
    assert_eq!(entries(&trial, "without"), ["one"]);
    assert_eq!(
        entries(&trial, "with"),
        ["one", "old", "fancy", "mist", "sun"]
    );

    let off = ModChange::TurnOff;
    let turned = trial
        .core
        .change_pack("modded", PackKind::Resource, "old.zip", off);
    turned.await.unwrap();
    let told = trial.core.mods_for_preset("modded").await.unwrap().packs;
    assert_eq!(told[0].known, ["FANCY"]);
    assert_eq!(told[0].off, ["OLD", "Own.zip"]);
    assert!(told.iter().all(|one| one.local.is_empty()));

    // A second file of a pack that is on is not said to stay out.
    put(&trial, "fancy again.zip", FANCY);
    let told = trial.core.mods_for_preset("modded").await.unwrap().packs;
    assert_eq!(told[0].off, ["OLD", "Own.zip"]);
}

#[tokio::test]
async fn packs_that_are_all_off_are_named_as_well() {
    let trial = trial(&[], &[]);
    put(&trial, "Own\u{202e} pack.zip", PLAIN);

    let told = trial.core.mods_for_preset("modded").await.unwrap();

    let [packs] = &told.packs[..] else {
        panic!("{told:?}")
    };
    // The signs that nobody can see are left out.
    assert_eq!(packs.off, ["Own pack.zip"]);
    assert!(packs.known.is_empty() && packs.local.is_empty());
}

#[tokio::test]
async fn where_the_pack_is_chosen_in_the_game_none_is_off_and_all_go_into_a_preset() {
    let trial = trial(&[], &[FANCY, PLAIN]);
    is_for(&trial, "1.6.4");
    preset(&trial, &[], &[FANCY, PLAIN]);
    apply(&trial).await;

    let told = trial.core.mods_for_preset("modded").await.unwrap().packs;
    assert_eq!(told[0].known, ["FANCY", "PLAIN"]);
    assert!(told[0].off.is_empty());
    let saved = trial
        .core
        .save_as_preset("modded", "All", PresetOf::ModsAndPacks);
    saved.await.unwrap();
    assert_eq!(entries(&trial, "all"), ["fancy", "plain"]);
}

#[tokio::test]
async fn a_new_pack_stands_where_it_does_the_least_harm_and_can_be_moved() {
    let trial = trial(&[], &[FANCY, PLAIN, SUN, MIST]);
    preset(&trial, &[], &[]);
    let kind = |one: Pack| one.1.pick(Kind::ResourcePack, Kind::ShaderPack);
    for one in [FANCY, SUN, PLAIN, MIST] {
        let added = trial.core.add_to_preset("mine", one.0, kind(one));
        added.await.unwrap();
    }
    // The newest resource pack wins, and the shader pack that is in use stays the one.
    let of = |wanted: Kind| {
        let one = trial.core.presets().unwrap().all.remove(0);
        let entries = one.entries.into_iter().filter(|one| one.kind == wanted);
        entries.map(|one| one.project).collect::<Vec<_>>()
    };
    assert_eq!(of(Kind::ResourcePack), ["plain", "fancy"]);
    assert_eq!(of(Kind::ShaderPack), ["sun", "mist"]);

    let moves = |one: Pack, is_up| {
        let change = PresetChange::Move {
            project: one.0.to_owned(),
            kind: kind(one),
            is_up,
        };
        trial.core.change_preset("mine", change).unwrap();
    };
    moves(MIST, true);
    moves(PLAIN, false);
    assert_eq!(of(Kind::ResourcePack), ["fancy", "plain"]);
    assert_eq!(of(Kind::ShaderPack), ["mist", "sun"]);
    // At the end of the list nothing happens.
    moves(MIST, true);
    moves(PLAIN, false);
    assert_eq!(of(Kind::ResourcePack), ["fancy", "plain"]);
    assert_eq!(of(Kind::ShaderPack), ["mist", "sun"]);
}

#[tokio::test]
async fn the_table_says_for_which_version_the_newest_build_of_a_pack_is() {
    let trial = trial(&[], &[FANCY, OLD, SUN]);
    preset(&trial, &[], &[FANCY, OLD, SUN]);
    says(&trial.server, "/v2/project/sun/version", json!([]));
    // Nobody has asked yet.
    let seen = trial.core.preset_games("mine", false).await.unwrap();
    assert!(seen.entries.iter().all(|one| one.cells == [Cell::NotKnown]));

    let expected = [
        Cell::Ready {
            version: "v1".into(),
            stage: Stage::Release,
        },
        Cell::ForAnother {
            version: "v1".into(),
            stage: Stage::Release,
            game: Some("1.20.1".into()),
        },
        Cell::Missing,
    ];
    // The answers are kept.
    for asks in [true, false] {
        let seen = trial.core.preset_games("mine", asks).await.unwrap();
        assert!(seen.problem.is_none());
        assert_eq!(seen.mods, 0);
        let cells: Vec<Cell> = seen.entries.into_iter().flat_map(|one| one.cells).collect();
        assert_eq!(cells, expected);
    }
}

#[tokio::test]
async fn the_table_goes_with_the_build_that_the_preset_names() {
    let trial = trial(&[], &[FANCY]);
    let path = "/v2/project/fancy/version";
    let newer = build_of(&trial.server, FANCY);
    let mut older = newer.clone();
    older["id"] = json!("fancy0");
    older["version_number"] = json!("v0");
    older["game_versions"] = json!(["1.20.1"]);
    older["date_published"] = json!("2025-12-01T00:00:00Z");
    says(&trial.server, path, json!([newer, older]));
    preset(&trial, &[], &[FANCY]);
    let cells = async |asks: bool| {
        let seen = trial.core.preset_games("mine", asks).await.unwrap();
        seen.entries[0].cells.clone()
    };
    let is_new = |cells: &[Cell]| matches!(cells, [Cell::Ready { version, .. }] if version == "v1");
    assert!(is_new(&cells(true).await));

    let file = trial.root.path().join("presets/mine.json");
    let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    kept["entries"][0]["version"] = json!("fancy0");
    fs::write(file, kept.to_string()).unwrap();
    // What was kept is about another build, so it says nothing here, and the source is asked again.
    assert_eq!(cells(false).await, [Cell::NotKnown]);
    let old = cells(true).await;
    assert!(matches!(&old[..], [Cell::ForAnother { version, .. }] if version == "v0"));
}

/// Why a mod is there, as the lockfile says it.
fn why(trial: &Trial, project: &str) -> Option<Reason> {
    let lock = Lock::read(&root_of(trial)).unwrap();
    let mut mods = lock.mods();
    mods.find(|one| one.project == project)
        .map(|one| one.reason.clone())
}

fn is_turned_on() -> ForShaders {
    ForShaders::Comes {
        project: IRIS.to_owned(),
        version: None,
        stage: None,
        bytes: None,
    }
}

#[tokio::test]
async fn iris_that_is_off_is_turned_on_for_the_shader_packs() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    preset(&trial, &[], &[SUN]);
    fs::write(trial.mods().join("iris.jar.disabled"), iris().1).unwrap();
    fs::write(trial.mods().join("sodium.jar"), sodium().1).unwrap();
    let seen = plan(&trial).await;
    assert_eq!((seen.iris, seen.is_plain), (Some(is_turned_on()), false));
    apply(&trial).await;
    assert_eq!(trial.names(), ["iris.jar", "sodium.jar"]);
}

/// The preset had Iris itself before, or a mod that needs it.
#[tokio::test]
async fn iris_stays_for_the_shader_packs_when_the_preset_does_not_have_it_any_more() {
    let addon: Mod = ("addon", "an addon", needs(IRIS));
    for with_it in [IRIS, "addon"] {
        let trial = trial(&[iris(), sodium(), addon.clone()], &[SUN]);
        preset(&trial, &[with_it], &[SUN]);
        apply(&trial).await;
        assert!(trial.core.has_iris("modded").await.unwrap());

        preset(&trial, &[], &[SUN]);
        let seen = plan(&trial).await;
        let removed: Vec<&str> = seen
            .removed
            .iter()
            .map(|one| one.project.as_str())
            .collect();
        let expected: &[&str] = if with_it == IRIS { &[] } else { &["addon"] };
        assert_eq!((removed.as_slice(), seen.iris), (expected, None));
        apply(&trial).await;
        assert!(trial.core.has_iris("modded").await.unwrap(), "{with_it}");

        // Without shader packs it goes like any other mod that came with the preset.
        if with_it == IRIS {
            preset(&trial, &[], &[]);
            apply(&trial).await;
            assert!(trial.names().is_empty());
        }
    }
}

/// The player has agreed to it.
#[tokio::test]
async fn iris_that_was_turned_on_is_a_mod_of_the_player() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    preset(&trial, &[IRIS], &[]);
    apply(&trial).await;
    let mine = Reason::Preset { id: "mine".into() };
    assert_eq!(why(&trial, IRIS), Some(mine));
    let off = ModChange::TurnOff;
    let file = trial.names().into_iter().next().unwrap();
    trial
        .core
        .change_mods("modded", vec![file], off)
        .await
        .unwrap();

    preset(&trial, &[], &[SUN]);
    assert_eq!(plan(&trial).await.iris, Some(is_turned_on()));
    apply(&trial).await;
    assert_eq!(why(&trial, IRIS), Some(Reason::User));
    preset(&trial, &[], &[]);
    assert!(plan(&trial).await.removed.is_empty());
}

/// They would stop the game at its start.
#[tokio::test]
async fn iris_and_sodium_for_another_version_give_way() {
    for has_it in [false, true] {
        let trial = trial(&[iris(), sodium()], &[SUN]);
        is_vanilla(&trial, &["26.4.1"]);
        for (name, old) in [("iris.jar", old_iris()), ("sodium.jar", old_sodium())] {
            fs::write(trial.mods().join(name), old.1).unwrap();
        }
        are_known_for(&trial, "26.3", &[old_iris(), old_sodium()]);
        let mods: &[&str] = if has_it { &[IRIS] } else { &[] };
        preset(&trial, mods, &[SUN]);

        let seen = plan(&trial).await;
        assert_eq!(seen.turned_off, ["Iris", "SODIUM"]);
        assert_eq!((seen.adds_fabric, seen.wakes, seen.files), (true, 0, 3));
        assert_eq!(seen.iris.is_some(), !has_it);

        // With another file there, something else would happen.
        let late = trial.mods().join("iris.jar");
        fs::remove_file(&late).unwrap();
        assert_ne!(plan(&trial).await.token, seen.token);
        fs::write(&late, old_iris().1).unwrap();

        apply(&trial).await;
        let iris = format!("{IRIS}.jar");
        let expected = [
            iris.as_str(),
            "iris.jar.disabled",
            "sodium.jar",
            "sodium.jar.disabled",
        ];
        assert_eq!(trial.names(), expected);
        assert_eq!(fs::read(trial.mods().join(&iris)).unwrap(), b"shaders");
        assert_eq!(why(&trial, IRIS), Some(Reason::User));
    }
}

/// The build that the preset names needs other mods than the newest one, so an old library is left as it is.
#[tokio::test]
async fn an_old_library_that_nothing_takes_the_place_of_stays() {
    let files = [("iris.jar", old_iris()), ("sodium.jar", old_sodium())];
    let trial = with_old(false, &files);
    let newest = build(&trial.server, &iris());
    let mut alone = newest.clone();
    alone["id"] = json!("alone");
    alone["dependencies"] = json!([]);
    alone["date_published"] = json!("2026-01-01T00:00:00Z");
    let all = format!("/v2/project/{IRIS}/version");
    says(&trial.server, &all, json!([newest, alone]));
    let iris = json!({ "source": "modrinth", "project": IRIS, "version": "alone" });
    let sun = json!({ "source": "modrinth", "project": "sun", "kind": "shaderpack" });
    let all = json!({ "schema": 1, "name": "Mine", "loader": "fabric", "entries": [iris, sun] });
    fs::write(trial.root.path().join("presets/mine.json"), all.to_string()).unwrap();

    let seen = plan(&trial).await;
    assert_eq!(seen.turned_off, ["Iris"]);
    apply(&trial).await;
    let new = format!("{IRIS}.jar");
    let expected = [new.as_str(), "iris.jar.disabled", "sodium.jar"];
    assert_eq!(trial.names(), expected);
}

/// An instance with these files, which are for another version of the game, and a preset with a shader pack.
fn with_old(vanilla: bool, files: &[(&str, Mod)]) -> Trial {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    if vanilla {
        is_vanilla(&trial, &["26.4.1"]);
    }
    for (name, old) in files {
        fs::write(trial.mods().join(name), old.1).unwrap();
    }
    let mut known = serde_json::Map::new();
    for (game, mods) in [
        ("26.3", [old_iris(), old_sodium()]),
        ("26.4.1", [iris(), sodium()]),
    ] {
        for one in mods {
            let mut build = build(&trial.server, &one);
            build["game_versions"] = json!([game]);
            known.insert(hash::<Sha512>(one.1), build);
        }
    }
    known.insert(hash::<Sha512>(&content(SUN)), build_of(&trial.server, SUN));
    says(&trial.server, "/v2/version_files", Value::Object(known));
    preset(&trial, &[], &[SUN]);
    trial
}

#[tokio::test]
async fn an_old_iris_is_never_turned_on_where_no_build_fits() {
    for (vanilla, name) in [
        (false, "iris.jar.disabled"),
        (true, "iris.jar.disabled"),
        (true, "iris.jar"),
    ] {
        for lacking in [old_iris(), old_sodium()] {
            let trial = with_old(vanilla, &[(name, old_iris()), ("sodium.jar", old_sodium())]);
            // Asked for this version of the game it has none, and asked for any it has this one.
            let mut other = build(&trial.server, &lacking);
            other["game_versions"] = json!(["26.3"]);
            let answers = [json!([]), json!([other])];
            let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
            let path = format!("/v2/project/{}/version", lacking.0);
            trial.server.serve(&path, answers);
            let seen = plan(&trial).await;
            assert_eq!(seen.iris, Some(ForShaders::NoBuild), "{name} {}", lacking.0);
            assert_eq!((seen.files, seen.adds_fabric), (1, false));
            assert!(seen.turned_off.is_empty());
            apply(&trial).await;
            assert_eq!(trial.names(), [name, "sodium.jar"]);
            assert_eq!(packs_there(&trial), ["sun.zip"]);
        }
    }
    // Nor is one that the preset names and the player leaves out.
    let trial = with_old(false, &[("iris.jar.disabled", old_iris())]);
    preset(&trial, &[IRIS], &[SUN]);
    let left_out = plan_without(&trial, &[IRIS]).await;
    assert!(matches!(left_out.iris, Some(ForShaders::Skipped { .. })));
    assert_eq!(left_out.files, 1);
}

/// The player reads that Sodium is missing, and no two files of Iris are on.
#[tokio::test]
async fn an_iris_that_the_preset_names_comes_beside_no_old_one() {
    let files = [("iris.jar", old_iris()), ("sodium.jar", old_sodium())];
    let trial = with_old(false, &files);
    preset(&trial, &[IRIS], &[SUN]);
    let mut other = build(&trial.server, &old_sodium());
    other["game_versions"] = json!(["26.3"]);
    let answers = [json!([]), json!([other])];
    let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
    trial.server.serve("/v2/project/sodium/version", answers);
    let seen = plan(&trial).await;
    assert_eq!(seen.turned_off, ["Iris"]);
    assert!(
        matches!(&seen.problems[..], [ModProblem::Missing { needed, .. }] if needed.project == "sodium")
    );
    apply(&trial).await;
    let new = format!("{IRIS}.jar");
    assert_eq!(trial.names(), [&new, "iris.jar.disabled", "sodium.jar"]);
}

/// Nor for a mod of the preset that needs it.
#[tokio::test]
async fn an_old_iris_that_a_mod_of_the_preset_needs_stays_off_where_no_build_fits() {
    let addon: Mod = ("addon", "an addon", needs(IRIS));
    let trial = trial(&[iris(), sodium(), addon], &[SUN]);
    fs::write(trial.mods().join("iris.jar.disabled"), old_iris().1).unwrap();
    are_known_for(&trial, "26.3", &[old_iris()]);
    let mut other = build(&trial.server, &old_iris());
    other["game_versions"] = json!(["26.3"]);
    let answers = [json!([]), json!([other])];
    let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
    let path = format!("/v2/project/{IRIS}/version");
    trial.server.serve(&path, answers);
    preset(&trial, &["addon"], &[SUN]);
    assert_eq!(plan(&trial).await.iris, Some(ForShaders::NoBuild));
    apply(&trial).await;
    assert_eq!(trial.names(), ["addon.jar", "iris.jar.disabled"]);
}

/// An old library counts for a mod of the preset as it does without shader packs.
#[tokio::test]
async fn without_iris_the_other_old_files_count_as_before() {
    let trial = with_old(false, &[("sodium.jar", old_sodium())]);
    preset(&trial, &["sodium"], &[SUN]);
    let mut other = build(&trial.server, &old_sodium());
    other["game_versions"] = json!(["26.3"]);
    let answers = [json!([]), json!([other])];
    let answers = answers.map(|all| Answer::status(200).body(all.to_string()));
    trial.server.serve("/v2/project/sodium/version", answers);
    let seen = plan(&trial).await;
    assert_eq!(seen.iris, Some(ForShaders::NoBuild));
    assert_eq!(seen.mods[0].result, PlannedResult::There);
}

#[tokio::test]
async fn only_old_files_that_are_on_are_turned_off_and_all_of_them() {
    let files = [
        ("iris.jar.disabled", old_iris()),
        ("sodium-a.jar", old_sodium()),
        ("sodium-b.jar", old_sodium()),
    ];
    let trial = with_old(true, &files);
    let seen = plan(&trial).await;
    assert_eq!(seen.turned_off, ["SODIUM"]);
    apply(&trial).await;
    let iris = format!("{IRIS}.jar");
    let expected = [
        iris.as_str(),
        "iris.jar.disabled",
        "sodium-a.jar.disabled",
        "sodium-b.jar.disabled",
        "sodium.jar",
    ];
    assert_eq!(trial.names(), expected);
}

#[tokio::test]
async fn an_iris_that_fits_and_is_off_is_better_than_an_old_one_that_is_on() {
    let trial = with_old(true, &[("a.jar", old_iris()), ("b.jar.disabled", iris())]);
    let seen = plan(&trial).await;
    assert_eq!(seen.turned_off, ["Iris"]);
    // The shader pack and Sodium.
    assert_eq!(seen.files, 2);
    apply(&trial).await;
    assert_eq!(trial.names(), ["a.jar.disabled", "b.jar", "sodium.jar"]);
}

#[tokio::test]
async fn an_iris_that_modrinth_does_not_know_gets_no_second_one() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    preset(&trial, &[], &[SUN]);
    let about = r#"{ "schemaVersion": 1, "id": "iris", "version": "1.9" }"#;
    let own = crate::content::about::tests::a_mod(about);
    fs::write(trial.mods().join("my-shaders.jar"), own).unwrap();
    assert_eq!(plan(&trial).await.iris, None);
    apply(&trial).await;
    assert_eq!(trial.names(), ["my-shaders.jar"]);
}

/// Nobody has chosen its version, so an update may take its place.
#[tokio::test]
async fn an_iris_that_takes_the_place_of_an_old_one_is_not_held() {
    let trial = with_old(false, &[]);
    preset(&trial, &[IRIS], &[SUN]);
    apply(&trial).await;
    // Another version of the game came since, and Fabric went.
    let file = trial.mods().join(format!("{IRIS}.jar"));
    fs::write(&file, old_iris().1).unwrap();
    let mut lock = Lock::read(&root_of(&trial)).unwrap();
    let entry = lock.of_mut(Kind::Mod, IRIS).unwrap();
    entry.sha512 = hash::<Sha512>(old_iris().1);
    lock.write(&root_of(&trial)).unwrap();
    is_vanilla(&trial, &["26.4.1"]);
    assert_eq!(plan(&trial).await.turned_off, ["Iris"]);
    apply(&trial).await;
    let lock = Lock::read(&root_of(&trial)).unwrap();
    let entry = lock.mods().find(|one| one.project == IRIS).unwrap();
    assert_eq!(entry.sha512, hash::<Sha512>(iris().1));
    assert!(!entry.pinned);
}

#[tokio::test]
async fn going_back_takes_out_what_came_for_the_shader_packs() {
    let old = [("iris.jar", old_iris()), ("sodium.jar", old_sodium())];
    for (vanilla, old) in [(false, &[][..]), (true, &[][..]), (true, &old[..])] {
        let trial = with_old(vanilla, old);
        apply(&trial).await;
        assert_eq!(why(&trial, IRIS), Some(Reason::User));
        let id = trial.core.undo_update("modded").unwrap().task().unwrap();
        assert_eq!(trial.end_of(id).await.state, TaskState::Finished);
        // What gave way is on again.
        let before: Vec<&str> = old.iter().map(|(name, _)| *name).collect();
        assert_eq!(trial.names(), before);
        assert_eq!(packs_there(&trial), ["sun.zip"]);
    }
}

/// When Iris cannot come, what is there stays.
#[tokio::test]
async fn nothing_gives_way_to_an_iris_that_does_not_come() {
    let trial = trial(&[iris(), sodium()], &[SUN]);
    is_vanilla(&trial, &["26.4.1"]);
    fs::write(trial.mods().join("old.jar"), old_sodium().1).unwrap();
    are_known_for(&trial, "26.3", &[old_sodium()]);
    says(
        &trial.server,
        &format!("/v2/project/{IRIS}/version"),
        json!([]),
    );
    preset(&trial, &[], &[SUN]);
    let seen = plan(&trial).await;
    assert_eq!(seen.iris, Some(ForShaders::NoBuild));
    assert!(seen.turned_off.is_empty());
    let left_out = plan_without(&trial, &[IRIS]).await;
    assert!(left_out.turned_off.is_empty());
    apply(&trial).await;
    assert_eq!(trial.names(), ["old.jar"]);
}

#[tokio::test]
async fn the_plan_says_when_the_iris_of_the_preset_does_not_come() {
    let with_iris = || {
        let trial = trial(&[iris(), sodium()], &[SUN]);
        preset(&trial, &[IRIS], &[SUN]);
        trial
    };
    let skipped = ForShaders::Skipped {
        project: IRIS.to_owned(),
    };
    let left_out = plan_without(&with_iris(), &[IRIS]).await;
    assert_eq!(left_out.iris, Some(skipped));
    let trial = with_iris();
    says(
        &trial.server,
        &format!("/v2/project/{IRIS}/version"),
        json!([]),
    );
    assert_eq!(plan(&trial).await.iris, Some(ForShaders::NoBuild));
    // One that is there does.
    fs::write(trial.mods().join("iris.jar"), iris().1).unwrap();
    assert_eq!(plan(&trial).await.iris, None);
}

/// A preset that changes after the player has seen the plan does nothing.
#[tokio::test]
async fn the_packs_and_iris_belong_to_what_the_player_has_seen() {
    let trial = trial(&[iris(), sodium()], &[FANCY, OLD, SUN]);
    preset(&trial, &[], &[FANCY]);
    let packs = plan(&trial).await.token;
    preset(&trial, &[], &[SUN]);
    let iris = plan_without(&trial, &[IRIS]).await.token;
    for (then, token) in [(vec![OLD, FANCY], packs), (vec![SUN], iris)] {
        preset(&trial, &[], &then);
        let begun = trial
            .core
            .apply_preset("modded", "mine", vec![], &token)
            .await;
        error_of(trial.end_of(begun.unwrap().task().unwrap()).await);
        for kind in KINDS {
            assert!(on(&trial, kind).await.is_empty());
        }
        assert!(trial.names().is_empty());
    }
}

#[tokio::test]
async fn two_packs_whose_files_have_the_same_name_both_come() {
    let trial = trial(&[], &[FANCY, PLAIN]);
    for one in [FANCY, PLAIN] {
        let mut build = build_of(&trial.server, one);
        build["files"][0]["filename"] = json!("pack.zip");
        let path = format!("/v2/project/{}/version", one.0);
        says(&trial.server, &path, json!([build]));
    }
    preset(&trial, &[], &[FANCY, PLAIN]);
    apply(&trial).await;
    assert_eq!(on(&trial, PackKind::Resource).await, ["FANCY", "PLAIN"]);
}

/// It can come from somebody else.
#[tokio::test]
async fn a_lockfile_that_calls_a_pack_another_one_is_not_believed() {
    let trial = trial(&[], &[FANCY, PLAIN]);
    preset(&trial, &[], &[FANCY]);
    apply(&trial).await;
    let packs = folder(&trial, PackKind::Resource);
    fs::remove_file(packs.join("fancy.zip")).unwrap();
    put(&trial, "fancy.zip", PLAIN);
    Lock::change_packs(&root_of(&trial), |lock| {
        let entry = lock.of_mut(Kind::ResourcePack, "fancy").unwrap();
        entry.sha512 = hash::<Sha512>(&content(PLAIN));
    })
    .unwrap();
    assert_eq!(results(&plan(&trial).await), [("fancy", PackResult::Ready)]);
}

/// Another program has the lockfile open.
#[cfg(windows)]
#[tokio::test]
async fn a_pack_goes_again_when_the_lockfile_cannot_be_written() {
    use std::os::windows::fs::OpenOptionsExt;

    let trial = trial(&[], &[FANCY]);
    preset(&trial, &[], &[]);
    apply(&trial).await;
    preset(&trial, &[], &[FANCY]);
    let file = root_of(&trial).join("content.lock.json");
    fs::write(&file, json!({ "schema": 1, "content": [] }).to_string()).unwrap();
    let held = fs::File::options().read(true).share_mode(1).open(&file);
    let error = error_of(apply_without(&trial, &[]).await);
    drop(held);
    assert!(error.message.ends_with("was changed."), "{error:?}");
    let files = fs::read_dir(folder(&trial, PackKind::Resource));
    assert_eq!(files.map_or(0, Iterator::count), 0);
}

/// What waits for the end of the game counts as done.
#[tokio::test]
async fn a_preset_is_saved_with_the_packs_as_they_will_be() {
    let trial = trial(&[], &[FANCY, PLAIN, OLD, SUN, MIST]);
    preset(&trial, &[], &[FANCY, PLAIN, OLD, MIST, SUN]);
    apply_without(&trial, &[IRIS]).await;
    let game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    let change = async |kind, file, change| {
        let done = trial.core.change_pack("modded", kind, file, change).await;
        done.unwrap();
    };
    change(PackKind::Resource, "fancy.zip", ModChange::TurnOff).await;
    change(PackKind::Resource, "old.zip", ModChange::Remove).await;
    change(PackKind::Shader, "sun.zip", ModChange::TurnOn).await;
    let saved = trial
        .core
        .save_as_preset("modded", "First", PresetOf::ModsAndPacks)
        .await;
    saved.unwrap();
    assert_eq!(entries(&trial, "first"), ["plain", "sun", "mist"]);

    // The one that is turned on last wins.
    change(PackKind::Resource, "fancy.zip", ModChange::TurnOn).await;
    let saved = trial
        .core
        .save_as_preset("modded", "Second", PresetOf::ModsAndPacks)
        .await;
    saved.unwrap();
    assert_eq!(entries(&trial, "second"), ["fancy", "plain", "sun", "mist"]);
    drop(game);
}

/// The settings of the game can come from somebody else, and name a file on another computer. Whoever looks for it says
/// hello to that computer.
#[test]
fn a_pack_that_is_not_in_the_folder_is_not_looked_for() {
    let trial = trial(&[], &[FANCY, SUN]);
    let outside = trial.root.path().join("outside.zip");
    fs::write(&outside, content(FANCY)).unwrap();
    let outside = outside.to_str().unwrap().replace('\\', "/");
    put(&trial, "Fancy.zip", FANCY);
    put(&trial, "Sun.zip", SUN);
    let later = |kind| on_later(trial.root.path(), "modded", kind).unwrap();

    let files = ["Fancy.zip", &outside, "//127.0.0.1/none/a.zip", "../a.zip"];
    let files = files.map(|file| format!("\"file/{file}\""));
    listed(&trial, &files.join(","));
    assert_eq!(later(PackKind::Resource), ["Fancy.zip"]);

    let config = root_of(&trial).join(".minecraft/config");
    fs::create_dir_all(&config).unwrap();
    for (name, expected) in [("Sun.zip", vec!["Sun.zip"]), (&outside, vec![])] {
        let said = format!("enableShaders=true\nshaderPack={name}\n");
        fs::write(config.join("iris.properties"), said).unwrap();
        assert_eq!(later(PackKind::Shader), expected, "{name}");
    }
}

#[tokio::test]
async fn a_pack_that_the_preset_has_already_stays_as_it_is() {
    let trial = trial(&[], &[FANCY, PLAIN]);
    let entry =
        |project: &str| json!({ "source": "modrinth", "project": project, "kind": "resourcepack" });
    let mut plain = entry("plain");
    plain["optional"] = json!(true);
    plain["version"] = json!("plain1");
    let all = json!({ "schema": 1, "name": "Mine", "loader": "fabric", "entries": [entry("fancy"), plain] });
    let folder = trial.root.path().join("presets");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("mine.json"), all.to_string()).unwrap();
    let before = trial.core.presets().unwrap().all.remove(0).entries;
    let added = trial
        .core
        .add_to_preset("mine", "plain", Kind::ResourcePack);
    added.await.unwrap();
    let after = trial.core.presets().unwrap().all.remove(0).entries;
    assert_eq!(after, before);
}

#[tokio::test]
async fn a_preset_with_mods_alone_does_not_wait_for_the_packs() {
    let own: Mod = ("one", "first", json!([]));
    let trial = trial(&[own], &[]);
    preset(&trial, &["one"], &[]);
    let packer = trial.core.applier().unwrap().packers[0].clone();
    // It has the turn of the packs until it is cancelled.
    let work = move |step: Step| {
        let packer = packer.clone();
        async move {
            let _turn = packer.turn(&step).await?;
            step.stop().cancelled().await;
            Ok(say("cancelled"))
        }
    };
    let busy = trial
        .core
        .tasks()
        .start(say("packs.waiting"), work)
        .unwrap();
    while trial
        .core
        .tasks()
        .list()
        .iter()
        .any(|task| task.id == busy && *task.stage != *say("packs.looking"))
    {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    apply(&trial).await;
    assert_eq!(trial.names(), ["one.jar"]);
    trial.core.tasks().cancel(busy);
}
