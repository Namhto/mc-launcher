use std::slice;

use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::Sha512;

use super::*;
use crate::busy::{Begun, InstanceWork};
use crate::content::Kind;
use crate::content::add::tests::{Trial, error_of, hash, root_of, says};
use crate::content::change::ModChange;
use crate::content::packs::InstancePack;
use crate::content::packs::tests::{a_pack, a_shader_pack};
use crate::task::{Task, TaskState};

/// A build of a pack that the stand-in for Modrinth has.
#[derive(Clone)]
struct Pack {
    project: &'static str,
    /// The number of the build, which is its day as well.
    number: u32,
    file: String,
    content: Vec<u8>,
    game: &'static str,
}

fn pack(project: &'static str, number: u32) -> Pack {
    Pack {
        project,
        number,
        file: format!("{project}-{number}.zip"),
        content: a_pack(&format!("{project} {number}"), 88),
        game: "26.4.1",
    }
}

fn file_of(trial: &Trial, file: &str, content: &[u8]) -> Value {
    let path = format!("/{}", hash::<Sha1>(file));
    trial
        .server
        .serve(&path, [Answer::status(200).body(content.to_vec())]);
    let hashes = json!({ "sha1": hash::<Sha1>(content), "sha512": hash::<Sha512>(content) });
    json!({ "url": trial.server.url(&path), "filename": file, "size": content.len(), "hashes": hashes })
}

fn build(trial: &Trial, pack: &Pack) -> Value {
    let Pack {
        project, number, ..
    } = pack;
    json!({ "id": format!("{project}{number}"), "project_id": project, "version_number": format!("v{number}"),
        "version_type": "release", "date_published": format!("2026-12-{number:02}T00:00:00Z"),
        "game_versions": [pack.game], "files": [file_of(trial, &pack.file, &pack.content)] })
}

fn about(project: &str) -> Value {
    json!({ "id": project, "slug": project, "title": format!("{}\u{200b}", project.to_uppercase()),
        "description": "", "downloads": 1, "game_versions": [], "updated": "2026-12-01T00:00:00Z" })
}

/// Modrinth has these packs, all builds of a project one after another.
fn trial(packs: &[Pack]) -> Trial {
    let trial = Trial::new(&[], &[]);
    let projects: BTreeSet<&str> = packs.iter().map(|pack| pack.project).collect();
    for project in &projects {
        let of_it = packs.iter().filter(|pack| pack.project == *project);
        let builds: Vec<Value> = of_it.map(|pack| build(&trial, pack)).collect();
        let path = format!("/v2/project/{project}");
        says(&trial.server, &path, about(project));
        says(&trial.server, &format!("{path}/version"), json!(builds));
    }
    let all: Vec<Value> = projects.iter().map(|project| about(project)).collect();
    says(&trial.server, "/v2/projects", json!(all));
    knows(&trial, packs);
    has_newer(&trial, &[]);
    trial
}

/// From now on Modrinth knows the files of these.
fn knows(trial: &Trial, packs: &[Pack]) {
    let known = packs.iter();
    let known = known.map(|pack| (hash::<Sha512>(&pack.content), build(trial, pack)));
    let known = Value::Object(known.collect());
    says(&trial.server, "/v2/version_files", known);
}

/// From now on the second one of each is the newest build for the first.
fn has_newer(trial: &Trial, pairs: &[(&Pack, &Pack)]) {
    let newest = pairs.iter();
    let newest = newest.map(|(now, next)| (hash::<Sha512>(&now.content), build(trial, next)));
    let newest = Value::Object(newest.collect());
    says(&trial.server, "/v2/version_files/update", newest);
}

fn folder(trial: &Trial) -> PathBuf {
    root_of(trial).join(".minecraft/resourcepacks")
}

fn put(trial: &Trial, name: &str, content: &[u8]) {
    fs::create_dir_all(folder(trial)).unwrap();
    fs::write(folder(trial).join(name), content).unwrap();
}

fn names(trial: &Trial) -> Vec<String> {
    let entries = fs::read_dir(folder(trial)).into_iter().flatten().flatten();
    let names = entries.map(|entry| entry.file_name().into_string().unwrap());
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

fn is_nothing_aside(trial: &Trial) -> bool {
    let aside = fs::read_dir(trial.root.path().join(PACKS));
    aside.map_or(true, |mut left| left.next().is_none())
}

/// The entries of the lockfile, each with its project, its file and the number of its build.
fn locked(trial: &Trial) -> Vec<(String, String, String)> {
    let lock = Lock::read(&root_of(trial)).unwrap();
    let packs = lock.packs(PackKind::Resource);
    packs
        .map(|one| {
            (
                one.project.clone(),
                one.file.clone(),
                one.version_name.clone(),
            )
        })
        .collect()
}

async fn end(trial: &Trial, begun: Result<Begun>) -> Task {
    trial.end_of(begun.unwrap().task().unwrap()).await
}

async fn add(trial: &Trial, project: &str) -> Task {
    end(
        trial,
        trial
            .core
            .install_pack("modded", PackKind::Resource, project)
            .await,
    )
    .await
}

async fn update(trial: &Trial, project: Option<&str>) -> Task {
    end(
        trial,
        trial
            .core
            .update_packs("modded", PackKind::Resource, project),
    )
    .await
}

async fn packs(trial: &Trial) -> Vec<InstancePack> {
    trial
        .core
        .instance_packs("modded", PackKind::Resource)
        .await
        .unwrap()
}

async fn updates(trial: &Trial) -> PackUpdates {
    trial
        .core
        .pack_updates("modded", PackKind::Resource, true)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_pack_comes_into_the_instance_and_joins_the_lockfile() {
    let old = Pack {
        game: "26.3",
        ..pack("stones", 9)
    };
    let trial = trial(&[old, pack("stones", 7), pack("stones", 5)]);
    put(&trial, "mine.zip", &a_pack("Mine", 1));

    let task = add(&trial, "stones").await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: adding STONES");
    assert_eq!(&*task.stage, "Added: STONES");
    let of = task.instance.unwrap();
    assert_eq!(of.work, InstanceWork::Packs);
    assert_eq!(of.project.as_deref(), Some("stones"));
    assert_eq!(names(&trial), ["mine.zip", "stones-7.zip"]);
    assert!(is_nothing_aside(&trial));
    let file = "resourcepacks/stones-7.zip".to_owned();
    assert_eq!(locked(&trial), [("stones".into(), file, "v7".into())]);
    // The list has the name of the project, and what the file says. The new one is on, and wins.
    let mut packs = packs(&trial).await;
    assert_eq!((packs[0].is_on, packs[1].is_on), (true, false));
    packs.reverse();
    assert_eq!((packs[0].name.as_str(), &packs[0].project), ("mine", &None));
    assert_eq!(packs[1].name, "STONES");
    assert_eq!(packs[1].project.as_deref(), Some("stones"));
    assert_eq!(packs[1].description, "stones 7");
    assert_eq!(
        (packs[1].version.as_str(), packs[1].stage),
        ("v7", Some(Stage::Release))
    );
    assert_eq!(packs[1].shown_file, "stones-7.zip");
    let there = trial
        .core
        .packs_there("modded", PackKind::Resource)
        .await
        .unwrap();
    assert_eq!(there, ["stones"]);

    // It does not come twice.
    assert_eq!(
        &*add(&trial, "stones").await.stage,
        "It is in this instance already"
    );
    assert_eq!(names(&trial).len(), 2);
}

#[tokio::test]
async fn a_pack_without_a_build_for_the_version_comes_all_the_same() {
    let old = Pack {
        game: "1.20.4",
        ..pack("stones", 2)
    };
    let trial = trial(&[old]);

    assert_eq!(add(&trial, "stones").await.state, TaskState::Finished);

    assert_eq!(names(&trial), ["stones-2.zip"]);
}

#[tokio::test]
async fn a_pack_that_is_gone_or_that_the_game_cannot_read_is_not_added() {
    let jar = Pack {
        file: "stones.jar".into(),
        ..pack("stones", 2)
    };
    let trial = trial(&[jar]);

    let error = trial
        .core
        .install_pack("modded", PackKind::Resource, "gone")
        .await
        .unwrap_err();
    assert_eq!(error.message, say("packs.gone"));
    let error = error_of(add(&trial, "stones").await);
    assert!(
        error.message.starts_with(&*say("packs.no-build")),
        "{error}"
    );
    assert!(
        error.message.ends_with(&*say("mods.nothing-added")),
        "{error}"
    );
    assert!(names(&trial).is_empty() && locked(&trial).is_empty());
}

#[tokio::test]
async fn no_file_of_the_player_is_replaced_by_a_new_pack() {
    let stones = pack("stones", 7);
    let trial = trial(std::slice::from_ref(&stones));
    put(&trial, "stones-7.zip", b"my own");

    add(&trial, "stones").await;

    assert_eq!(names(&trial), ["stones-7 (1).zip", "stones-7.zip"]);
    assert_eq!(
        fs::read(folder(&trial).join("stones-7.zip")).unwrap(),
        b"my own"
    );
    assert_eq!(locked(&trial)[0].1, "resourcepacks/stones-7 (1).zip");
}

#[tokio::test]
async fn a_lockfile_that_cannot_be_written_takes_the_new_pack_back() {
    let trial = trial(&[pack("stones", 7)]);
    // One of a later launcher, which nobody touches.
    let lock = root_of(&trial).join("content.lock.json");
    fs::write(&lock, r#"{ "schema": 99, "content": [] }"#).unwrap();

    // It cannot even be read, so nothing begins.
    let error = error_of(add(&trial, "stones").await);
    assert!(
        error.message.ends_with(&*say("mods.nothing-added")),
        "{error}"
    );
    assert!(names(&trial).is_empty());

    fs::remove_file(&lock).unwrap();
    // Nobody can write a file where a folder is.
    fs::create_dir_all(root_of(&trial).join("content.lock.json.tmp/full")).unwrap();
    let error = error_of(add(&trial, "stones").await);
    assert_eq!(error.code, ErrorCode::Storage);
    assert!(names(&trial).is_empty() && is_nothing_aside(&trial));
}

#[tokio::test]
async fn a_newer_build_takes_the_place_of_the_pack_and_the_game_knows_its_name() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let (other, other_next) = (pack("trees", 1), pack("trees", 2));
    let trial = trial(&[now.clone(), other.clone()]);
    add(&trial, "stones").await;
    add(&trial, "trees").await;
    has_newer(&trial, &[(&now, &next), (&other, &other_next)]);
    let options = root_of(&trial).join(".minecraft/options.txt");
    fs::write(
        &options,
        "resourcePacks:[\"vanilla\",\"file/stones-7.zip\"]\nfov:1\n",
    )
    .unwrap();

    let found = updates(&trial).await;
    assert_eq!(found.newer, ["stones", "trees"]);
    assert_eq!(found.known, ["stones-7.zip", "trees-1.zip"]);
    assert!(found.unknown.is_empty() && !found.joined);
    let task = update(&trial, Some("stones")).await;

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(&*task.title, "Modded: updating resource packs");
    assert_eq!(&*task.stage, "Updated: STONES");
    assert_eq!(task.instance.unwrap().work, InstanceWork::UpdatePacks);
    assert_eq!(names(&trial), ["stones-9.zip", "trees-1.zip"]);
    assert_eq!(
        fs::read(folder(&trial).join("stones-9.zip")).unwrap(),
        next.content
    );
    assert_eq!(locked(&trial)[0].1, "resourcepacks/stones-9.zip");
    let expected = "resourcePacks:[\"vanilla\",\"stones-9.zip\",\"file/stones-9.zip\"]\nfov:1\n\
        incompatibleResourcePacks:[\"stones-9.zip\"]\n";
    assert_eq!(fs::read_to_string(&options).unwrap(), expected);
    assert!(is_nothing_aside(&trial));

    knows(&trial, &[next, other]);
    assert_eq!(&*update(&trial, None).await.stage, "Updated: TREES");
    assert_eq!(names(&trial), ["stones-9.zip", "trees-2.zip"]);
    knows(&trial, &[]);
    trial
        .core
        .pack_updates("modded", PackKind::Resource, true)
        .await
        .unwrap();
    let nothing = update(&trial, None).await;
    assert_eq!(&*nothing.stage, "Every resource pack is up to date");
}

#[tokio::test]
async fn what_waits_is_done_before_an_update() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let trial = trial(std::slice::from_ref(&now));
    add(&trial, "stones").await;
    has_newer(&trial, &[(&now, &next)]);
    let game = trial.core.busy.begin("modded", InstanceWork::Game).ok();
    let off = crate::content::change::ModChange::TurnOff;
    trial
        .core
        .change_pack("modded", PackKind::Resource, "stones-7.zip", off)
        .await
        .unwrap();
    // Nobody has seen to it at the end of the game.
    drop(game);

    update(&trial, None).await;

    assert_eq!(names(&trial), ["stones-9.zip"]);
    assert!(!packs(&trial).await[0].is_on);
}

#[tokio::test]
async fn a_removed_pack_leaves_the_lockfile_and_the_others_stay() {
    let trial = trial(&[pack("stones", 7), pack("trees", 1)]);
    add(&trial, "stones").await;
    add(&trial, "trees").await;
    let remove = crate::content::change::ModChange::Remove;
    trial
        .core
        .change_pack("modded", PackKind::Resource, "stones-7.zip", remove)
        .await
        .unwrap();
    let left = locked(&trial);
    assert_eq!(
        (left.len(), left[0].1.as_str()),
        (1, "resourcepacks/trees-1.zip")
    );
}

#[tokio::test]
async fn whoever_has_to_turn_a_pack_on_again_reads_so() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let trial = trial(std::slice::from_ref(&now));
    add(&trial, "stones").await;
    has_newer(&trial, &[(&now, &next)]);
    // Nobody can read a folder as a file.
    fs::remove_file(root_of(&trial).join(".minecraft/options.txt")).unwrap();
    fs::create_dir_all(root_of(&trial).join(".minecraft/options.txt")).unwrap();

    let task = update(&trial, None).await;

    assert_eq!(task.state, TaskState::Finished);
    assert!(
        task.stage
            .starts_with("Updated: STONES. The list of the game")
    );
    assert_eq!(names(&trial), ["stones-9.zip"]);
}

#[tokio::test]
async fn a_newer_build_with_the_same_file_name_takes_its_place() {
    let now = pack("stones", 7);
    let next = Pack {
        file: now.file.clone(),
        ..pack("stones", 9)
    };
    let trial = trial(std::slice::from_ref(&now));
    add(&trial, "stones").await;
    has_newer(&trial, &[(&now, &next)]);

    update(&trial, None).await;

    assert_eq!(names(&trial), ["stones-7.zip"]);
    assert_eq!(
        fs::read(folder(&trial).join("stones-7.zip")).unwrap(),
        next.content
    );
}

/// Nobody can write the lockfile any more: where the new one is put together is a folder.
fn block_the_lockfile(trial: &Trial) {
    fs::create_dir_all(root_of(trial).join("content.lock.json.tmp/full")).unwrap();
}

#[tokio::test]
async fn a_file_of_the_player_is_still_there_when_the_lockfile_cannot_be_written() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let trial = trial(std::slice::from_ref(&now));
    // The very file that would come.
    put(&trial, "stones-7.zip", &now.content);
    block_the_lockfile(&trial);
    error_of(add(&trial, "stones").await);
    assert_eq!(names(&trial), ["stones-7.zip"]);

    fs::remove_dir_all(root_of(&trial).join("content.lock.json.tmp")).unwrap();
    add(&trial, "stones").await;
    put(&trial, "stones-9.zip", &next.content);
    has_newer(&trial, &[(&now, &next)]);
    block_the_lockfile(&trial);
    error_of(update(&trial, None).await);
    assert_eq!(names(&trial), ["stones-7.zip", "stones-9.zip"]);
}

#[tokio::test]
async fn a_failed_update_to_the_same_file_name_leaves_the_pack() {
    let now = pack("stones", 7);
    let next = Pack {
        file: now.file.clone(),
        ..pack("stones", 9)
    };
    let trial = trial(std::slice::from_ref(&now));
    add(&trial, "stones").await;
    has_newer(&trial, &[(&now, &next)]);
    block_the_lockfile(&trial);

    error_of(update(&trial, None).await);

    let file = folder(&trial).join("stones-7.zip");
    assert_eq!(fs::read(file).unwrap(), now.content);
}

#[cfg(windows)]
#[test]
fn a_pack_comes_back_while_another_program_reads_it() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = tempfile::tempdir().unwrap();
    let (now, before) = (folder.path().join("before-0"), folder.path().join("a.zip"));
    fs::write(&now, b"a pack").unwrap();
    // It lets others read the file, and not move it.
    let _open = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&now)
        .unwrap();

    take_back(&[(now, before.clone())]);

    assert_eq!(fs::read(before).unwrap(), b"a pack");
}

#[tokio::test]
async fn of_two_that_are_the_same_the_one_of_the_lockfile_is_updated() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let trial = trial(std::slice::from_ref(&now));
    add(&trial, "stones").await;
    // It comes first in the folder.
    put(&trial, "stones-7 (1).zip", &now.content);
    has_newer(&trial, &[(&now, &next)]);

    update(&trial, None).await;

    assert_eq!(names(&trial), ["stones-7 (1).zip", "stones-9.zip"]);
    assert_eq!(locked(&trial)[0].1, "resourcepacks/stones-9.zip");
}

#[tokio::test]
async fn an_update_comes_whole_or_not_at_all() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let (other, other_next) = (pack("trees", 1), pack("trees", 2));
    let trial = trial(&[now.clone(), other.clone()]);
    add(&trial, "stones").await;
    add(&trial, "trees").await;
    has_newer(&trial, &[(&now, &next), (&other, &other_next)]);
    let before = locked(&trial);
    // The file of one of them is not the right one.
    let wrong = format!("/{}", hash::<Sha1>(&other_next.file));
    let content = vec![b'x'; other_next.content.len()];
    trial
        .server
        .serve(&wrong, [Answer::status(200).body(content)]);

    let error = error_of(update(&trial, None).await);
    assert!(
        error.message.ends_with(&*say("mods.nothing-changed")),
        "{error}"
    );
    assert_eq!(names(&trial), ["stones-7.zip", "trees-1.zip"]);
    assert_eq!(locked(&trial), before);

    // Both have come, and the lockfile cannot be written.
    has_newer(&trial, &[(&now, &next), (&other, &other_next)]);
    fs::create_dir_all(root_of(&trial).join("content.lock.json.tmp/full")).unwrap();
    let error = error_of(update(&trial, None).await);
    assert!(
        error.message.ends_with(&*say("mods.nothing-changed")),
        "{error}"
    );
    assert_eq!(names(&trial), ["stones-7.zip", "trees-1.zip"]);
    assert_eq!(
        fs::read(folder(&trial).join("trees-1.zip")).unwrap(),
        other.content
    );
    assert!(is_nothing_aside(&trial));
}

#[tokio::test]
async fn what_is_no_newer_pack_of_the_same_project_is_no_update() {
    let now = pack("stones", 7);
    let trial = trial(std::slice::from_ref(&now));
    add(&trial, "stones").await;
    let jar = Pack {
        file: "stones.jar".into(),
        ..pack("stones", 9)
    };
    for other in [pack("stones", 5), pack("trees", 9), jar, now.clone()] {
        has_newer(&trial, &[(&now, &other)]);
        assert!(updates(&trial).await.newer.is_empty(), "{}", other.file);
    }
}

#[tokio::test]
async fn a_file_put_there_by_hand_joins_the_lockfile() {
    let stones = pack("stones", 7);
    let trial = trial(std::slice::from_ref(&stones));
    put(&trial, "§6My Stones.zip", &stones.content);
    put(&trial, "mine.zip", &a_pack("Mine", 1));
    assert_eq!(packs(&trial).await[1].name, "My Stones");
    let there = trial
        .core
        .packs_there("modded", PackKind::Resource)
        .await
        .unwrap();
    assert_eq!(there, ["stones"]);

    let found = updates(&trial).await;

    assert!(found.joined);
    assert_eq!(found.known, ["§6My Stones.zip"]);
    let file = "resourcepacks/§6My Stones.zip".to_owned();
    assert_eq!(locked(&trial), [("stones".into(), file, "v7".into())]);
    let of_stones = &packs(&trial).await[1];
    assert_eq!(
        (of_stones.name.as_str(), of_stones.shown_file.as_str()),
        ("STONES", "My Stones.zip")
    );
    assert!(!updates(&trial).await.joined);

    // Under another name it is the same one, and a copy of it stays what it is.
    let path = folder(&trial);
    fs::rename(path.join("§6My Stones.zip"), path.join("Best.zip")).unwrap();
    assert_eq!(packs(&trial).await[0].name, "Best");
    assert!(updates(&trial).await.joined);
    assert_eq!(locked(&trial)[0].1, "resourcepacks/Best.zip");
    assert_eq!(packs(&trial).await[1].name, "STONES");
    fs::copy(path.join("Best.zip"), path.join("Copy.zip")).unwrap();
    assert!(!updates(&trial).await.joined);

    // Nobody knows it any more.
    knows(&trial, &[]);
    let found = updates(&trial).await;
    assert_eq!(found.unknown, ["Best.zip", "Copy.zip"]);
    assert!(found.known.is_empty());
}

#[tokio::test]
async fn a_file_beside_the_pack_does_not_stand_for_it() {
    let stones = pack("stones", 7);
    let trial = trial(&[]);
    let beside = a_pack("More stones", 88);
    put(&trial, "more.zip", &beside);
    let mut of_it = build(&trial, &stones);
    let more = file_of(&trial, "more.zip", &beside);
    of_it["files"].as_array_mut().unwrap().push(more);
    let known = json!({ hash::<Sha512>(&beside): of_it });
    says(&trial.server, "/v2/version_files", known);

    let found = updates(&trial).await;

    // The pack itself would take its place with the next update. It can still be installed.
    assert!(!found.joined && found.newer.is_empty());
    assert!(
        trial
            .core
            .packs_there("modded", PackKind::Resource)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(locked(&trial).is_empty());
}

#[tokio::test]
async fn a_second_build_put_there_by_hand_stays_what_it_is() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let trial = trial(&[now.clone(), next.clone()]);
    put(&trial, "stones-9.zip", &next.content);
    assert!(updates(&trial).await.joined);
    put(&trial, "stones-7.zip", &now.content);

    assert!(!updates(&trial).await.joined);

    assert_eq!(locked(&trial).len(), 1);
    assert_eq!(locked(&trial)[0].1, "resourcepacks/stones-9.zip");
}

#[tokio::test]
async fn a_file_that_was_replaced_since_is_not_taken_away() {
    let (now, next) = (pack("stones", 7), pack("stones", 9));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(&now.file);
    fs::write(&path, b"another one").unwrap();
    let aside = folder.path().join("aside");
    fs::create_dir(&aside).unwrap();
    let trial = trial(std::slice::from_ref(&next));
    let builds = crate::content::modrinth::recorded(vec![{
        let mut build = build(&trial, &next);
        build["files"][0]["url"] = json!("https://cdn.modrinth.com/a.zip");
        build
    }]);
    let coming = Coming {
        build: builds[0].clone(),
        name: "Stones".into(),
        before: PackFile {
            name: now.file.clone(),
            path: path.clone(),
            sha512: hash::<Sha512>(&now.content),
        },
        aside: aside.join("new"),
    };

    let all = [coming];
    let error = exchange(
        PackKind::Resource,
        folder.path(),
        folder.path(),
        &aside,
        &all,
        &Hashes::default(),
    );

    assert_eq!(error.unwrap_err().code, ErrorCode::Storage);
    assert_eq!(fs::read(&path).unwrap(), b"another one");
}

#[tokio::test]
async fn an_update_waits_until_the_game_has_ended_and_a_new_pack_does_not() {
    let trial = trial(&[pack("stones", 7)]);
    let _game = trial.core.busy.begin("modded", InstanceWork::Game).ok();

    let begun = trial
        .core
        .update_packs("modded", PackKind::Resource, None)
        .unwrap();
    assert_eq!(begun, Begun::InTheWay(InstanceWork::Game));
    assert_eq!(add(&trial, "stones").await.state, TaskState::Finished);
}

#[test]
fn a_file_is_read_again_only_when_it_has_changed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.zip");
    fs::write(&path, b"one").unwrap();
    let hashes = Hashes::default();
    assert_eq!(hashes.of(&path).unwrap(), hash::<Sha512>("one"));
    let stamp = stamp_of(&path);
    hashes
        .0
        .lock()
        .unwrap()
        .insert(path.clone(), (stamp, "kept".into()));
    assert_eq!(hashes.of(&path).unwrap(), "kept");

    fs::write(&path, b"longer").unwrap();
    assert_eq!(hashes.of(&path).unwrap(), hash::<Sha512>("longer"));
}

#[tokio::test]
async fn a_shader_pack_is_installed_updated_and_removed_beside_a_resource_pack() {
    let shader = |number: u32| Pack {
        content: a_shader_pack(&format!("mist {number}")),
        ..pack("mist", number)
    };
    let (first, second) = (shader(1), shader(2));
    // A resource pack whose file is called like the shader pack is after its update.
    let stones = Pack {
        file: second.file.clone(),
        ..pack("stones", 7)
    };
    let trial = trial(&[first.clone(), stones.clone()]);
    add(&trial, "stones").await;
    let of_stones = (Kind::ResourcePack, "resourcepacks/mist-2.zip".to_owned());
    let game = root_of(&trial).join(".minecraft");
    let options = fs::read_to_string(game.join("options.txt")).unwrap();
    fs::create_dir_all(game.join("config")).unwrap();
    let iris = game.join("config/iris.properties");
    fs::write(&iris, "shaderPack=other.zip\n").unwrap();
    let core = &trial.core;
    let kind = PackKind::Shader;
    let shaders = || {
        let entries = fs::read_dir(game.join("shaderpacks")).unwrap().flatten();
        let names = entries.map(|entry| entry.file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    };
    let entries = || {
        let lock = Lock::read(&root_of(&trial)).unwrap();
        let packs = lock.content.into_iter();
        packs.map(|one| (one.kind, one.file)).collect::<Vec<_>>()
    };
    let locked = |file: &str| {
        let shader = (Kind::ShaderPack, format!("shaderpacks/{file}"));
        vec![of_stones.clone(), shader]
    };

    let task = end(&trial, core.install_pack("modded", kind, "mist").await).await;

    assert_eq!(&*task.stage, "Added: MIST");
    assert_eq!(task.instance.unwrap().work, InstanceWork::Shaders);
    assert_eq!(shaders(), ["mist-1.zip"]);
    assert_eq!(entries(), locked("mist-1.zip"));
    assert_eq!(core.packs_there("modded", kind).await.unwrap(), ["mist"]);
    let asked = trial.server.requests();
    let builds = asked.iter().find(|one| one.path.contains("mist/version?"));
    assert!(builds.unwrap().path.contains("iris"), "{asked:?}");
    let list = core.instance_packs("modded", kind).await.unwrap();
    assert_eq!(
        (list[0].name.as_str(), &*list[0].version, list[0].is_on),
        ("MIST", "v1", true)
    );
    let one = core.instance("modded").unwrap();
    assert_eq!((one.shader_packs, one.resource_packs), (1, 1));

    // Its settings go along with it, and Iris goes on with the new one.
    fs::write(game.join("shaderpacks/mist-1.zip.txt"), "FOG=1").unwrap();
    knows(&trial, &[first.clone(), second.clone(), stones]);
    has_newer(&trial, &[(&first, &second)]);
    let updates = core.pack_updates("modded", kind, true).await.unwrap();
    assert_eq!(updates.newer, ["mist"]);
    let task = end(&trial, core.update_packs("modded", kind, None)).await;
    assert_eq!(&*task.stage, "Updated: MIST");
    assert_eq!(shaders(), ["mist-2.zip", "mist-2.zip.txt"]);
    assert_eq!(entries(), locked("mist-2.zip"));
    assert_eq!(
        fs::read_to_string(&iris).unwrap(),
        "shaderPack=mist-2.zip\nenableShaders=true\n"
    );

    // While the game runs it is only written down.
    let running = core.busy.begin("modded", InstanceWork::Game).ok();
    let remove = async || {
        let file = "mist-2.zip";
        core.change_pack("modded", kind, file, ModChange::Remove)
            .await
    };
    remove().await.unwrap();
    let list = core.instance_packs("modded", kind).await.unwrap();
    assert_eq!(list[0].waiting, Some(ModChange::Remove));
    assert_eq!(shaders(), ["mist-2.zip", "mist-2.zip.txt"]);
    drop(running);
    core.changer.settle("modded");
    assert_eq!(shaders(), ["mist-2.zip.txt"]);
    assert_eq!(entries(), slice::from_ref(&of_stones));

    // One that the player puts there joins, and the resource pack and the settings of the game are as they were.
    fs::write(game.join("shaderpacks/by hand.zip"), &second.content).unwrap();
    let updates = core.pack_updates("modded", kind, true).await.unwrap();
    assert!(updates.joined);
    assert_eq!(entries(), locked("by hand.zip"));
    assert_eq!(names(&trial), ["mist-2.zip"]);
    let now = fs::read_to_string(game.join("options.txt"));
    assert_eq!(now.unwrap(), options);
}

#[tokio::test]
async fn an_update_says_when_iris_does_not_learn_the_new_name() {
    let shader = |number: u32| Pack {
        content: a_shader_pack(&format!("mist {number}")),
        ..pack("mist", number)
    };
    let (first, second) = (shader(1), shader(2));
    let trial = trial(slice::from_ref(&first));
    let (core, kind) = (&trial.core, PackKind::Shader);
    end(&trial, core.install_pack("modded", kind, "mist").await).await;
    let game = root_of(&trial).join(".minecraft");
    fs::write(game.join("shaderpacks/mist-1.zip.txt"), "FOG=1").unwrap();
    // Nobody can read this one.
    let iris = game.join("config/iris.properties");
    fs::remove_file(&iris).unwrap();
    fs::create_dir(&iris).unwrap();
    knows(&trial, &[first.clone(), second.clone()]);
    has_newer(&trial, &[(&first, &second)]);

    let task = end(&trial, core.update_packs("modded", kind, None)).await;

    assert_eq!(task.state, TaskState::Finished);
    let said = "Updated: MIST. The settings of Iris could not be changed";
    assert!(task.stage.starts_with(said), "{}", task.stage);
    // What the player has set for the pack goes along all the same.
    assert!(game.join("shaderpacks/mist-2.zip.txt").is_file());

    // One that comes new is there all the same as well.
    fs::remove_file(game.join("shaderpacks/mist-2.zip")).unwrap();
    let task = end(&trial, core.install_pack("modded", kind, "mist").await).await;
    assert_eq!(task.state, TaskState::Finished);
    assert!(task.stage.ends_with("is still off."), "{}", task.stage);
}
