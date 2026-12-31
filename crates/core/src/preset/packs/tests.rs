use std::fs;

use mc_launcher_test_server::{Answer, Server};
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::Sha512;

use super::*;
use crate::content::add::tests::{
    Mod, Trial, build, error_of, hash, is_vanilla, loader_of, root_of, says, sodium,
};
use crate::content::iris::PROJECT as IRIS;
use crate::content::iris::tests::iris;
use crate::content::lock::Reason;
use crate::content::packs::tests::{a_pack, a_shader_pack};
use crate::content::{Kind, Stage};
use crate::preset::PresetChange;
use crate::preset::apply::{ForShaders, PackResult, PresetPlanSeen};
use crate::preset::matrix::Cell;
use crate::task::{Task, TaskState};

/// A pack that the stand-in for Modrinth has: its project, its kind, and the version of the game that its build is for.
type Pack = (&'static str, PackKind, &'static str);

const FANCY: Pack = ("fancy", PackKind::Resource, "26.4.1");
const PLAIN: Pack = ("plain", PackKind::Resource, "26.4.1");
const OLD: Pack = ("old", PackKind::Resource, "1.20.1");
const SUN: Pack = ("sun", PackKind::Shader, "26.4.1");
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
fn trial(mods: &[Mod], packs: &[Pack]) -> Trial {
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
fn preset(trial: &Trial, mods: &[&str], packs: &[Pack]) {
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

async fn plan(trial: &Trial) -> PresetPlanSeen {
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

async fn apply(trial: &Trial) -> Task {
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
    assert_eq!(&*task.stage, "Mine is applied.");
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
        .map(|one| (one.kind, one.known.join(" "), one.local.len()))
        .collect();
    let expected = [
        (PackKind::Resource, "OLD FANCY".to_owned(), 0),
        // The one in use stands first.
        (PackKind::Shader, "MIST SUN".to_owned(), 0),
    ];
    assert_eq!(told, expected);

    let save = |name: &'static str, with| trial.core.save_as_preset("modded", name, with);
    save("Without", false).await.unwrap();
    save("With", true).await.unwrap();
    assert_eq!(entries(&trial, "without"), ["one"]);
    assert_eq!(
        entries(&trial, "with"),
        ["one", "old", "fancy", "mist", "sun"]
    );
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
