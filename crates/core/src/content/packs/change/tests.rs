use std::fs;

use serde_json::{Value, json};

use super::*;
use crate::busy::Begun;
use crate::content::add::tests::{Trial, root_of};
use crate::content::packs::InstancePack;
use crate::content::packs::made_for::PackAge;
use crate::content::packs::tests::{a_pack, a_shader_pack, zip};
use crate::instance::InstanceCopy;

/// An instance with these packs in its folder, none of which is on.
fn with(names: &[&str]) -> Trial {
    let trial = Trial::new(&[], &[]);
    for name in names {
        put(&trial, name);
    }
    trial
}

fn put(trial: &Trial, name: &str) {
    let folder = root_of(trial).join(".minecraft/resourcepacks");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(name), a_pack(name, 88)).unwrap();
}

async fn seen(trial: &Trial) -> Vec<InstancePack> {
    trial
        .core
        .instance_packs("modded", PackKind::Resource)
        .await
        .unwrap()
}

/// Gives the instance this version of the game.
fn plays(trial: &Trial, game: &str) {
    let file = root_of(trial).join("instance.json");
    let mut about: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    about["game"]["version"] = game.into();
    fs::write(file, about.to_string()).unwrap();
}

/// The names of all packs as the player sees them, with a sign before each that is on.
async fn list(trial: &Trial) -> String {
    let packs = seen(trial).await.into_iter();
    let names = packs.map(|pack| match pack.is_on {
        true => format!("+{}", pack.name),
        false => pack.name,
    });
    names.collect::<Vec<_>>().join(" ")
}

async fn change(trial: &Trial, name: &str, change: ModChange) -> Result<()> {
    trial
        .core
        .change_pack("modded", PackKind::Resource, name, change)
        .await
}

async fn turned_on(trial: &Trial, names: &[&str]) {
    for name in names {
        change(trial, name, ModChange::TurnOn).await.unwrap();
    }
}

async fn waiting(trial: &Trial) -> Vec<(String, ModChange)> {
    let packs = seen(trial).await.into_iter();
    packs
        .filter_map(|pack| Some((pack.name, pack.waiting?)))
        .collect()
}

fn files(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn options(trial: &Trial) -> PathBuf {
    root_of(trial).join(".minecraft/options.txt")
}

fn game(trial: &Trial) -> Held {
    let held = trial.core.busy.begin("modded", InstanceWork::Game);
    held.ok().unwrap()
}

fn ends(trial: &Trial, game: Held) {
    let _turn = trial.core.changer.settle_after_the_game("modded");
    drop(game);
}

/// Files of the player come into the instance. The answer is what the player reads then.
async fn add(trial: &Trial, names: &[&str]) -> String {
    let own = tempfile::tempdir().unwrap();
    let files = names.iter().map(|name| {
        let path = own.path().join(name);
        fs::write(&path, a_pack(&format!("new {name}"), 88)).unwrap();
        path
    });
    let begun = trial
        .core
        .add_packs("modded", PackKind::Resource, files.collect())
        .await;
    let Some(Begun::Task(task)) = begun.unwrap().begun else {
        panic!("nothing began");
    };
    trial.end_of(task).await.stage.to_string()
}

#[tokio::test]
async fn packs_are_turned_on_ordered_and_turned_off() {
    let trial = with(&["a.zip", "b.zip", "c.zip"]);
    assert_eq!(list(&trial).await, "a b c");

    turned_on(&trial, &["a.zip", "c.zip"]).await;
    assert_eq!(list(&trial).await, "+c +a b");
    trial.core.move_pack("modded", "a.zip", true).await.unwrap();
    assert_eq!(list(&trial).await, "+a +c b");
    trial
        .core
        .move_pack("modded", "a.zip", false)
        .await
        .unwrap();
    assert_eq!(list(&trial).await, "+c +a b");
    change(&trial, "c.zip", ModChange::TurnOff).await.unwrap();
    assert_eq!(list(&trial).await, "+a b c");
    assert!(waiting(&trial).await.is_empty());
}

#[tokio::test]
async fn a_name_that_leads_out_of_the_folder_is_no_pack_in_the_order() {
    let trial = with(&["a.zip", "b.zip"]);
    let root = trial.root.path();
    fs::write(root.join("outside.zip"), "").unwrap();
    let outside = root.join("outside.zip").display().to_string();
    // The share of this computer would lead there as well. Nobody may ask for it.
    let share = format!(r"\\127.0.0.1\{}", outside.replace(':', "$"));
    for name in [&outside, &share, "../../../../outside.zip", "gone.zip"] {
        let line = serde_json::json!(["file/a.zip", format!("file/{name}"), "file/b.zip"]);
        fs::write(options(&trial), format!("resourcePacks:{line}\n")).unwrap();
        assert_eq!(list(&trial).await, "+b +a");
        trial.core.move_pack("modded", "a.zip", true).await.unwrap();
        assert_eq!(list(&trial).await, "+a +b", "{name}");
    }
}

#[tokio::test]
async fn what_the_game_has_changed_is_read_back() {
    let trial = with(&["a.zip", "b.zip"]);
    turned_on(&trial, &["a.zip"]).await;
    let line = "resourcePacks:[\"vanilla\",\"file/a.zip\",\"file/b.zip\"]\n";
    fs::write(options(&trial), line).unwrap();
    assert_eq!(list(&trial).await, "+b +a");
    // While it cannot be read, nobody says that all of them are off.
    fs::remove_file(options(&trial)).unwrap();
    fs::create_dir(options(&trial)).unwrap();
    trial
        .core
        .instance_packs("modded", PackKind::Resource)
        .await
        .unwrap_err();
}

#[tokio::test]
async fn new_packs_win_and_are_on() {
    let trial = with(&["mine.zip", "off.zip"]);
    turned_on(&trial, &["mine.zip"]).await;
    assert_eq!(add(&trial, &["x.zip", "y.zip"]).await, "Added: x, y");
    assert_eq!(list(&trial).await, "+x +y +mine off");
    // One that is there already stays as the player has it.
    change(&trial, "y.zip", ModChange::TurnOff).await.unwrap();
    assert_eq!(add(&trial, &["y.zip"]).await, "In this instance already: y");
    assert_eq!(list(&trial).await, "+x +mine off y");
}

#[tokio::test]
async fn new_packs_are_there_also_when_the_list_cannot_be_changed() {
    let trial = with(&[]);
    fs::create_dir_all(options(&trial)).unwrap();
    let said = add(&trial, &["x.zip"]).await;
    assert_eq!(said, &*fill("packs.added-but-off", &[("said", "Added: x")]));
    assert!(
        root_of(&trial)
            .join(".minecraft/resourcepacks/x.zip")
            .exists()
    );
}

#[tokio::test]
async fn what_is_done_while_the_game_runs_waits_for_its_end() {
    let trial = with(&["a.zip", "b.zip", "c.zip"]);
    turned_on(&trial, &["b.zip", "a.zip"]).await;
    let before = fs::read(options(&trial)).unwrap();
    let running = game(&trial);

    turned_on(&trial, &["c.zip"]).await;
    change(&trial, "a.zip", ModChange::Remove).await.unwrap();
    change(&trial, "b.zip", ModChange::TurnOff).await.unwrap();
    add(&trial, &["x.zip", "y.zip"]).await;
    let error = trial.core.move_pack("modded", "b.zip", true).await;
    assert_eq!(error.unwrap_err().code, ErrorCode::GameRunning);

    assert_eq!(fs::read(options(&trial)).unwrap(), before);
    assert_eq!(list(&trial).await, "+a +b c x y");
    use ModChange::*;
    let all = [
        ("a", Remove),
        ("b", TurnOff),
        ("c", TurnOn),
        ("x", TurnOn),
        ("y", TurnOn),
    ];
    let all = all.map(|(name, change)| (name.to_owned(), change));
    assert_eq!(waiting(&trial).await, all);
    // Mods that change meanwhile leave that alone.
    let lock = Lock::read(&root_of(&trial)).unwrap();
    Lock::default().write(&root_of(&trial)).unwrap();
    let after = Lock::read(&root_of(&trial)).unwrap();
    assert_eq!(after.waiting_packs, lock.waiting_packs);
    // What the player thinks better of does not wait, nor what would change nothing.
    change(&trial, "b.zip", TurnOn).await.unwrap();
    change(&trial, "a.zip", Keep).await.unwrap();
    assert_eq!(waiting(&trial).await, all[2..]);
    change(&trial, "a.zip", Remove).await.unwrap();

    // The game writes its list at its end, and the player has put another pack there.
    let line = "version:4600\nresourcePacks:[\"vanilla\",\"file/a.zip\",\"file/b.zip\"]\n";
    fs::write(options(&trial), line).unwrap();
    ends(&trial, running);

    assert_eq!(list(&trial).await, "+x +y +c +b");
    assert_eq!(trial.recycled(), ["a.zip"]);
    let file: Value =
        serde_json::from_slice(&fs::read(root_of(&trial).join("content.lock.json")).unwrap())
            .unwrap();
    assert_eq!(file.get("waitingPacks"), None);
}

#[tokio::test]
async fn a_name_from_a_strange_lockfile_leads_to_no_other_file() {
    let trial = with(&["a.zip"]);
    let outside = root_of(&trial).join("out.zip");
    fs::write(&outside, a_pack("out", 88)).unwrap();
    for name in ["../../out.zip", r"..\..\out.zip", "", ".."] {
        let one =
            serde_json::json!({ "file": name, "stamp": stamp_of(&outside), "change": "remove" });
        let lock = serde_json::json!({ "schema": 1, "content": [], "waitingPacks": [one] });
        fs::write(root_of(&trial).join("content.lock.json"), lock.to_string()).unwrap();
        assert!(Lock::read(&root_of(&trial)).is_err(), "{name:?}");
        trial.core.changer.settle_packs("modded");
        assert!(outside.exists() && trial.recycled().is_empty(), "{name:?}");
    }
}

#[tokio::test]
async fn whoever_changes_a_pack_that_cannot_wait_reads_so() {
    // The lockfile takes no name with a sign in it that nobody sees.
    let name = "a\u{200b}.zip";
    let trial = with(&[name]);
    let running = game(&trial);
    for one in [ModChange::TurnOn, ModChange::Remove] {
        let error = change(&trial, name, one).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::GameRunning);
    }
    let said = trial.core.changer.turn_on_new(
        "modded",
        PackKind::Resource,
        &files(&[name]),
        say("packs.up-to-date"),
    );
    let off = fill("packs.added-but-off", &[("said", &say("packs.up-to-date"))]);
    assert_eq!(said, off);
    ends(&trial, running);
    change(&trial, name, ModChange::TurnOn).await.unwrap();
    assert!(seen(&trial).await[0].is_on);
}

#[tokio::test]
async fn what_waits_is_not_done_while_the_folder_is_copied() {
    let trial = with(&["a.zip"]);
    let running = game(&trial);
    turned_on(&trial, &["a.zip"]).await;
    let copy = trial.core.busy.begin("modded", InstanceWork::Copy);
    let copy = copy.ok().unwrap();
    ends(&trial, running);
    assert_eq!(list(&trial).await, "a");
    drop(copy);
    trial.core.changer.settle_packs("modded");
    assert_eq!(list(&trial).await, "+a");
}

#[tokio::test]
async fn another_file_with_the_name_of_one_that_waits_stays() {
    let trial = with(&["a.zip"]);
    let running = game(&trial);
    change(&trial, "a.zip", ModChange::Remove).await.unwrap();
    let path = root_of(&trial).join(".minecraft/resourcepacks/a.zip");
    fs::write(&path, a_pack("another one with more words", 88)).unwrap();
    assert!(waiting(&trial).await.is_empty());

    ends(&trial, running);

    assert!(path.exists() && trial.recycled().is_empty());
}

#[tokio::test]
async fn a_pack_that_comes_while_the_game_starts_is_on_after_it() {
    let trial = with(&["mine.zip"]);
    let launch = trial.core.busy.begin("modded", InstanceWork::Launch);
    add(&trial, &["x.zip"]).await;
    assert_eq!(list(&trial).await, "mine x");
    let error = change(&trial, "mine.zip", ModChange::TurnOn).await;
    assert_eq!(error.unwrap_err().code, ErrorCode::InstanceBusy);
    drop(launch);
    // The next launch begins like this.
    trial.core.changer.settle("modded");
    assert_eq!(list(&trial).await, "+x mine");
}

#[tokio::test]
async fn what_waits_for_a_pack_says_nothing_about_a_shader_pack_with_its_name() {
    let trial = with(&["a.zip"]);
    let shaders = root_of(&trial).join(".minecraft/shaderpacks");
    fs::create_dir_all(&shaders).unwrap();
    fs::copy(
        root_of(&trial).join(".minecraft/resourcepacks/a.zip"),
        shaders.join("a.zip"),
    )
    .unwrap();
    let running = game(&trial);
    let of_kind = async |kind, change| {
        let changed = trial.core.change_pack("modded", kind, "a.zip", change);
        changed.await.unwrap();
        let mut packs = trial.core.instance_packs("modded", kind).await.unwrap();
        packs.remove(0).waiting
    };

    turned_on(&trial, &["a.zip"]).await;
    let remove = Some(ModChange::Remove);
    assert_eq!(of_kind(PackKind::Shader, ModChange::Remove).await, remove);
    assert_eq!(waiting(&trial).await, [("a".into(), ModChange::TurnOn)]);
    assert_eq!(of_kind(PackKind::Shader, ModChange::Keep).await, None);
    assert_eq!(waiting(&trial).await, [("a".into(), ModChange::TurnOn)]);
    assert_eq!(of_kind(PackKind::Shader, ModChange::Remove).await, remove);
    ends(&trial, running);
    assert_eq!(list(&trial).await, "+a");
    assert!(!shaders.join("a.zip").exists());
}

#[tokio::test]
async fn a_copy_has_the_packs_as_they_were_and_what_waits() {
    let trial = with(&["a.zip"]);
    let running = game(&trial);
    turned_on(&trial, &["a.zip"]).await;
    let copy = InstanceCopy {
        name: "Copy".to_owned(),
        worlds: false,
    };
    let task = trial.core.duplicate_instance("modded", copy).unwrap();
    assert!(!trial.end_of(task).await.state.is_going());
    ends(&trial, running);
    assert_eq!(list(&trial).await, "+a");
    trial.core.changer.settle("copy");
    let packs = trial
        .core
        .instance_packs("copy", PackKind::Resource)
        .await
        .unwrap();
    assert!(packs[0].is_on);
}

#[tokio::test]
async fn a_removed_pack_is_in_the_recycle_bin_and_nothing_else_knows_it() {
    let trial = with(&["a.zip", "b.zip"]);
    fs::create_dir_all(root_of(&trial).join(".minecraft/resourcepacks/Folder")).unwrap();
    let about = root_of(&trial).join(".minecraft/resourcepacks/Folder/pack.mcmeta");
    fs::write(about, "{}").unwrap();
    turned_on(&trial, &["a.zip", "b.zip", "Folder"]).await;

    for name in ["a.zip", "Folder"] {
        change(&trial, name, ModChange::Remove).await.unwrap();
    }

    assert_eq!(list(&trial).await, "+b");
    assert_eq!(trial.recycled(), ["Folder", "a.zip"]);
    let options = fs::read_to_string(options(&trial)).unwrap();
    assert!(
        !options.contains("a.zip") && !options.contains("Folder"),
        "{options}"
    );
    // A name leads nowhere else.
    for name in ["a.zip", "..", "../mods", ""] {
        let error = change(&trial, name, ModChange::Remove).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{name:?}");
    }
}

#[tokio::test]
async fn a_pack_that_the_recycle_bin_does_not_take_stays_as_it_is() {
    let trial = with(&["a.zip"]);
    turned_on(&trial, &["a.zip"]).await;
    // Its own recycle bin cannot take what has the name of a file that is there.
    let bin = trial.root.path().join("bin");
    fs::write(&bin, "no folder").unwrap();
    let error = change(&trial, "a.zip", ModChange::Remove)
        .await
        .unwrap_err();
    assert_eq!(
        error.message,
        fill("packs.not-removed", &[("file", "a.zip")])
    );
    assert_eq!(list(&trial).await, "+a");

    // What waits goes on waiting then, and is done by the next look.
    let running = game(&trial);
    change(&trial, "a.zip", ModChange::Remove).await.unwrap();
    ends(&trial, running);
    assert_eq!(waiting(&trial).await, [("a".to_owned(), ModChange::Remove)]);
    fs::remove_file(&bin).unwrap();
    trial.core.changer.settle_packs("modded");
    assert_eq!(list(&trial).await, "");
}

#[tokio::test]
async fn a_pack_that_is_much_too_old_is_turned_on_and_off_like_any_other() {
    let trial = with(&["old.zip"]);
    let folder = root_of(&trial).join(".minecraft/resourcepacks");
    fs::write(folder.join("old.zip"), a_pack("old", 1)).unwrap();
    let versions = [("1.8.9", 2015), ("26.4.1", 2026)].map(|(id, year)| {
        json!({ "id": id, "kind": "release", "released": year * 365 * 24 * 60 * 60_i64,
            "url": "", "sha1": "" })
    });
    let list = json!({ "schema": 1, "etag": null, "updated": 0, "latest": "26.4.1", "versions": versions });
    let cache = trial.root.path().join("cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("versions.json"), list.to_string()).unwrap();
    plays(&trial, "26.4.1");

    for (turn, is_on) in [(ModChange::TurnOn, true), (ModChange::TurnOff, false)] {
        change(&trial, "old.zip", turn).await.unwrap();
        let pack = seen(&trial).await.remove(0);
        assert_eq!(pack.is_on, is_on);
        let hint = pack.other_version.unwrap();
        assert_eq!(
            (hint.age, hint.game.as_deref()),
            (PackAge::TooOld, Some("1.8.9"))
        );
    }
}

#[tokio::test]
async fn in_1_6_the_player_chooses_the_pack_in_the_game() {
    let trial = with(&["a.zip"]);
    let is_in_game = || trial.core.instance("modded").unwrap().pack_in_game;
    assert!(!is_in_game());
    plays(&trial, "1.6.4");
    assert!(is_in_game());
    let hint = seen(&trial).await.remove(0).other_version.unwrap();
    assert_eq!(hint.age, PackAge::Newer);

    // A new one stays as it is, also while the game runs.
    add(&trial, &["b.zip"]).await;
    let running = game(&trial);
    add(&trial, &["c.zip"]).await;
    assert_eq!(list(&trial).await, "a b c");
    assert_eq!(waiting(&trial).await, []);
    ends(&trial, running);
    assert!(!root_of(&trial).join(".minecraft/options.txt").exists());
}

#[tokio::test]
async fn a_version_that_is_a_path_leads_to_no_file() {
    let trial = with(&["old.zip"]);
    let elsewhere = tempfile::tempdir().unwrap();
    let version = r#"{ "pack_version": { "resource": 900 } }"#;
    let client = zip(&[("version.json", version.as_bytes())]);
    fs::write(elsewhere.path().join("game.jar"), &client).unwrap();
    let store = trial.root.path().join("shared/versions/real");
    fs::create_dir_all(&store).unwrap();
    fs::write(store.join("real.jar"), client).unwrap();

    plays(&trial, "real");
    assert!(seen(&trial).await[0].other_version.is_some());
    let outside = elsewhere.path().join("game");
    for version in [outside.to_str().unwrap(), "real/../real"] {
        plays(&trial, version);
        assert_eq!(seen(&trial).await[0].other_version, None, "{version}");
    }
}

/// An instance with these shader packs in its folder. Iris uses none of them.
fn with_shaders(names: &[&str]) -> Trial {
    let trial = Trial::new(&[], &[]);
    let folder = root_of(&trial).join(".minecraft/shaderpacks");
    fs::create_dir_all(&folder).unwrap();
    for name in names {
        fs::write(folder.join(name), a_shader_pack(name)).unwrap();
    }
    trial
}

async fn shader(trial: &Trial, name: &str, change: ModChange) {
    let kind = PackKind::Shader;
    let changed = trial.core.change_pack("modded", kind, name, change);
    changed.await.unwrap();
}

/// The shader packs as the player sees them, with a sign before each that is on, and with what waits for each.
async fn shaders(trial: &Trial) -> String {
    let kind = PackKind::Shader;
    let packs = trial.core.instance_packs("modded", kind).await.unwrap();
    let names = packs.into_iter().map(|pack| {
        let sign = if pack.is_on { "+" } else { "" };
        let waits = pack.waiting.map(|change| format!(":{change:?}"));
        format!("{sign}{}{}", pack.name, waits.unwrap_or_default())
    });
    names.collect::<Vec<_>>().join(" ")
}

#[tokio::test]
async fn iris_uses_the_shader_pack_that_was_turned_on_last_or_none() {
    let trial = with_shaders(&["a.zip", "b.zip"]);
    shader(&trial, "b.zip", ModChange::TurnOn).await;
    // It stays in its place.
    assert_eq!(shaders(&trial).await, "a +b");
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    assert_eq!(shaders(&trial).await, "+a b");
    shader(&trial, "b.zip", ModChange::TurnOff).await;
    assert_eq!(shaders(&trial).await, "+a b");
    shader(&trial, "a.zip", ModChange::TurnOff).await;
    assert_eq!(shaders(&trial).await, "a b");
    // The game keeps its resource packs elsewhere.
    assert!(!options(&trial).exists());

    shader(&trial, "a.zip", ModChange::TurnOn).await;
    shader(&trial, "a.zip", ModChange::Remove).await;
    assert_eq!(shaders(&trial).await, "b");
    let iris = root_of(&trial).join(".minecraft/config/iris.properties");
    let iris = fs::read_to_string(iris).unwrap();
    assert_eq!(iris, "shaderPack=a.zip\nenableShaders=false\n");
}

#[tokio::test]
async fn a_shader_pack_chosen_while_the_game_runs_waits_for_its_end() {
    let trial = with_shaders(&["a.zip", "b.zip", "c.zip"]);
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    let running = game(&trial);
    shader(&trial, "b.zip", ModChange::TurnOn).await;
    assert_eq!(shaders(&trial).await, "+a:TurnOff b:TurnOn c");
    // Another one takes its place, and what goes away still does.
    shader(&trial, "b.zip", ModChange::Remove).await;
    shader(&trial, "c.zip", ModChange::TurnOn).await;
    assert_eq!(shaders(&trial).await, "+a:TurnOff b:Remove c:TurnOn");
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    assert_eq!(shaders(&trial).await, "+a b:Remove c");
    shader(&trial, "c.zip", ModChange::TurnOn).await;
    ends(&trial, running);
    assert_eq!(shaders(&trial).await, "a +c");

    // The one that is on goes off as well when it was to be removed first, or was chosen in the game since.
    let running = game(&trial);
    shader(&trial, "c.zip", ModChange::Remove).await;
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    assert_eq!(shaders(&trial).await, "a:TurnOn +c:Remove");
    shader(&trial, "c.zip", ModChange::Keep).await;
    assert_eq!(shaders(&trial).await, "a:TurnOn +c:TurnOff");
    fs::write(
        trial.mods().join("../shaderpacks/d.zip"),
        a_shader_pack("d.zip"),
    )
    .unwrap();
    let settings = trial.mods().join("../config/iris.properties");
    fs::write(&settings, "shaderPack=d.zip\n").unwrap();
    assert_eq!(shaders(&trial).await, "a:TurnOn c +d:TurnOff");
    ends(&trial, running);
    assert_eq!(shaders(&trial).await, "+a c d");
    fs::remove_file(trial.mods().join("../shaderpacks/d.zip")).unwrap();
    shader(&trial, "c.zip", ModChange::TurnOn).await;

    // Neither is on when the player turns off what was to come.
    let running = game(&trial);
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    shader(&trial, "a.zip", ModChange::TurnOff).await;
    ends(&trial, running);
    assert_eq!(shaders(&trial).await, "a c");
}

#[tokio::test]
async fn settings_that_are_elsewhere_are_told_before_the_game_has_ended() {
    let trial = with_shaders(&["a.zip"]);
    let elsewhere = tempfile::tempdir().unwrap();
    let config = root_of(&trial).join(".minecraft/config");
    crate::store::link_to(elsewhere.path(), &config);
    let running = game(&trial);
    let turned = trial
        .core
        .change_pack("modded", PackKind::Shader, "a.zip", ModChange::TurnOn);
    assert_eq!(turned.await.unwrap_err().code, ErrorCode::Storage);
    assert_eq!(shaders(&trial).await, "a");
    // Nor does a new one wait for nothing.
    let new = elsewhere.path().join("b.zip");
    fs::write(&new, a_shader_pack("b")).unwrap();
    let begun = trial
        .core
        .add_packs("modded", PackKind::Shader, vec![new])
        .await;
    let task = begun.unwrap().begun.unwrap().task().unwrap();
    let said = trial.end_of(task).await.stage;
    assert!(said.contains("is still off"), "{said}");
    assert_eq!(shaders(&trial).await, "a b");
    shader(&trial, "b.zip", ModChange::Remove).await;
    // It can be removed all the same.
    shader(&trial, "a.zip", ModChange::Remove).await;
    ends(&trial, running);
    assert_eq!(shaders(&trial).await, "");
}

#[tokio::test]
async fn a_choice_of_a_shader_pack_leaves_waiting_resource_packs_alone() {
    let trial = with_shaders(&["a.zip"]);
    put(&trial, "r.zip");
    let running = game(&trial);
    turned_on(&trial, &["r.zip"]).await;
    let waits = [("r".to_owned(), ModChange::TurnOn)];
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    assert_eq!(waiting(&trial).await, waits);
    // One that has just come takes the place of the others in another way.
    let own = tempfile::tempdir().unwrap();
    let new = own.path().join("b.zip");
    fs::write(&new, a_shader_pack("b.zip")).unwrap();
    let begun = trial
        .core
        .add_packs("modded", PackKind::Shader, vec![new])
        .await;
    let Some(Begun::Task(task)) = begun.unwrap().begun else {
        panic!("nothing began");
    };
    trial.end_of(task).await;
    assert_eq!(waiting(&trial).await, waits);
    ends(&trial, running);
    assert_eq!(
        (list(&trial).await, shaders(&trial).await),
        ("+r".into(), "a +b".into())
    );
}

#[tokio::test]
async fn the_first_of_several_new_shader_packs_is_the_one_in_use() {
    let trial = with_shaders(&["a.zip"]);
    shader(&trial, "a.zip", ModChange::TurnOn).await;
    let own = tempfile::tempdir().unwrap();
    let add = async |names: [&str; 2]| {
        let files = names.map(|name| {
            let path = own.path().join(name);
            fs::write(&path, a_shader_pack(name)).unwrap();
            path
        });
        let kind = PackKind::Shader;
        let begun = trial.core.add_packs("modded", kind, files.to_vec()).await;
        let Some(Begun::Task(task)) = begun.unwrap().begun else {
            panic!("nothing began");
        };
        trial.end_of(task).await
    };
    add(["c.zip", "b.zip"]).await;
    assert_eq!(shaders(&trial).await, "a b +c");
    let running = game(&trial);
    add(["e.zip", "d.zip"]).await;
    assert_eq!(shaders(&trial).await, "a b +c:TurnOff d e:TurnOn");
    ends(&trial, running);
    assert_eq!(shaders(&trial).await, "a b c d +e");
}
