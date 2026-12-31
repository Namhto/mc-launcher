use mc_launcher_test_server::Answer;
use serde_json::{Value, json};
use sha2::Sha512;

use super::*;
use crate::busy::InstanceWork;
use crate::content::add::tests::{Trial, hash, root_of, says};
use crate::content::change::ModChange;
use crate::content::packs::PackKind::{Resource, Shader};
use crate::content::packs::tests::{a_pack, a_shader_pack};
use crate::error::ErrorCode;

/// The instance "modded" plays 26.4.1. Another one, which plays this version, has these files.
fn other_has(kind: PackKind, game: &str, files: &[(&str, Vec<u8>)]) -> Trial {
    let trial = Trial::new(&[], &[]);
    let about =
        json!({ "schema": 1, "name": "Other", "game": { "version": game, "type": "release" } });
    let folder = packs_of(&trial, "other", kind);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        trial.root.path().join("instances/other/instance.json"),
        about.to_string(),
    )
    .unwrap();
    for (name, content) in files {
        fs::write(folder.join(name), content).unwrap();
    }
    trial
}

fn packs_of(trial: &Trial, id: &str, kind: PackKind) -> PathBuf {
    instance::packs_of(trial.root.path(), id, kind).unwrap()
}

/// What Modrinth has of these files: the project, the content and the versions of the game.
fn knows(trial: &Trial, packs: &[(&str, Vec<u8>, &[&str])]) {
    let builds = packs.iter().map(|(project, content, games)| {
        let sha512 = hash::<Sha512>(content);
        let file = json!({ "url": trial.server.url("/pack.zip"), "filename": format!("{project}-of-modrinth.zip"),
            "size": content.len(), "hashes": { "sha1": "0".repeat(40), "sha512": sha512 } });
        let build = json!({ "id": format!("{project}1"), "project_id": project, "version_number": "v1",
            "version_type": "release", "date_published": "2026-12-01T00:00:00Z",
            "game_versions": games, "files": [file] });
        (sha512, build)
    });
    says(
        &trial.server,
        "/v2/version_files",
        Value::Object(builds.collect()),
    );
    says(&trial.server, "/v2/version_files/update", json!({}));
    let about = packs.iter().map(|(project, ..)| {
        json!({ "id": project, "slug": project, "title": project.to_uppercase(), "description": "",
            "downloads": 1, "game_versions": [], "updated": "2026-12-01T00:00:00Z" })
    });
    says(&trial.server, "/v2/projects", about.collect());
}

/// The packs of the other instance with what the player hears about each.
async fn seen(trial: &Trial, kind: PackKind) -> Vec<String> {
    let packs = trial.core.packs_of_another("modded", kind, "other").await;
    let packs = packs.unwrap().into_iter().map(|pack| {
        let game =
            |other: OtherVersion| format!(" {:?} {}", other.age, other.game.unwrap_or_default());
        let fault = pack.fault.map(|fault| format!(" {fault:?}"));
        let hint = pack.other_version.map(game);
        format!(
            "{}{}{}",
            pack.file,
            fault.unwrap_or_default(),
            hint.unwrap_or_default()
        )
    });
    packs.collect()
}

/// Copies these files. The answer is what the player reads then, and what was refused.
async fn copy(trial: &Trial, kind: PackKind, files: &[&str]) -> (String, Vec<(String, PackFault)>) {
    let files = files.iter().map(|file| (*file).to_owned()).collect();
    let answer = trial
        .core
        .copy_packs_of("modded", kind, "other", files)
        .await
        .unwrap();
    let said = match answer.begun {
        Some(begun) => trial.end_of(begun.task().unwrap()).await.stage.to_string(),
        None => String::new(),
    };
    let refused = answer.refused.into_iter().map(|one| (one.name, one.why));
    (said, refused.collect())
}

#[tokio::test]
async fn packs_of_another_instance_say_how_they_go_with_this_one() {
    let files = [
        ("Now.zip", a_pack("Now", 104)),
        ("Old.zip", a_pack("Old", 1)),
        ("Bad.zip", b"text".to_vec()),
    ];
    // There the old one is the one that fits.
    let trial = other_has(Resource, "1.8.9", &files);
    let folder = packs_of(&trial, "other", Resource);
    fs::create_dir_all(folder.join("Folder")).unwrap();
    fs::write(folder.join("Folder/pack.mcmeta"), "{}").unwrap();
    fs::write(
        folder.join("../options.txt"),
        "resourcePacks:[\"file/Old.zip\"]\n",
    )
    .unwrap();

    let expected = [
        "Old.zip Older 1.8.9",
        "Bad.zip Damaged",
        "Folder NoZip",
        "Now.zip",
    ];
    assert_eq!(seen(&trial, Resource).await, expected);

    let gone = trial
        .core
        .packs_of_another("modded", Resource, "nobody")
        .await;
    assert!(gone.is_err());
}

#[tokio::test]
async fn a_copy_belongs_to_this_instance_alone() {
    let trial = other_has(
        Resource,
        "26.4.1",
        &[
            ("Fancy.zip", a_pack("Fancy", 104)),
            ("Plain.zip", a_pack("Plain", 104)),
        ],
    );
    let (said, refused) = copy(&trial, Resource, &["Plain.zip", "Fancy.zip"]).await;
    assert_eq!((said.as_str(), refused.len()), ("Added: Plain, Fancy", 0));

    let (theirs, ours) = (
        packs_of(&trial, "other", Resource),
        packs_of(&trial, "modded", Resource),
    );
    fs::write(theirs.join("Fancy.zip"), "something else").unwrap();
    fs::remove_file(ours.join("Plain.zip")).unwrap();
    assert_eq!(
        fs::read(ours.join("Fancy.zip")).unwrap(),
        a_pack("Fancy", 104)
    );
    assert_eq!(
        fs::read(theirs.join("Plain.zip")).unwrap(),
        a_pack("Plain", 104)
    );
    // They are on, as every pack that is new, and nothing has changed there.
    let packs = trial.core.instance_packs("modded", Resource).await.unwrap();
    assert!(packs.iter().all(|pack| pack.is_on));
    assert!(!theirs.join("../options.txt").exists());

    let (said, _) = copy(&trial, Resource, &["Plain.zip"]).await;
    assert_eq!(said, "Added: Plain");
    let (said, _) = copy(&trial, Resource, &["Plain.zip"]).await;
    assert_eq!(said, "In this instance already: Plain");
}

#[tokio::test]
async fn only_a_file_of_the_other_instance_that_is_a_pack_is_copied() {
    let trial = other_has(
        Resource,
        "26.4.1",
        &[
            ("Bad.zip", b"text".to_vec()),
            ("Good.zip", a_pack("Good", 104)),
        ],
    );
    let own = trial.root.path().join("instances/other/secret.zip");
    fs::write(&own, a_pack("Secret", 104)).unwrap();
    for wrong in ["../../secret.zip", "Gone.zip", own.to_str().unwrap()] {
        let files = vec!["Good.zip".to_owned(), wrong.to_owned()];
        let answer = trial
            .core
            .copy_packs_of("modded", Resource, "other", files)
            .await;
        assert_eq!(answer.unwrap_err().code, ErrorCode::InvalidInput, "{wrong}");
    }
    let (said, refused) = copy(&trial, Resource, &["Bad.zip"]).await;
    assert_eq!(
        (said.as_str(), refused),
        ("", vec![("Bad.zip".into(), PackFault::Damaged)])
    );
    assert!(!packs_of(&trial, "modded", Resource).exists());
}

#[tokio::test]
async fn a_copy_keeps_the_name_and_the_project_that_the_other_instance_knows() {
    let (fancy, mine) = (a_pack("Fancy", 104), a_pack("Mine", 104));
    let trial = other_has(
        Resource,
        "26.4.1",
        &[("Fancy.zip", fancy.clone()), ("Mine.zip", mine)],
    );
    knows(&trial, &[("fancy", fancy, &["26.4.1"])]);
    // The look for updates knows the file by its hash and writes that down.
    trial
        .core
        .pack_updates("other", Resource, false)
        .await
        .unwrap();
    // This instance has another file with the same name.
    let ours = packs_of(&trial, "modded", Resource);
    fs::create_dir_all(&ours).unwrap();
    fs::write(ours.join("Fancy.zip"), a_pack("Another", 104)).unwrap();

    let (said, _) = copy(&trial, Resource, &["Fancy.zip", "Mine.zip"]).await;
    assert_eq!(said, "Added: Fancy (1), Mine");
    let known = || {
        let lock = Lock::read(&root_of(&trial)).unwrap();
        let packs = lock.packs(Resource);
        let packs = packs.map(|one| (one.name.clone(), one.file.clone()));
        packs.collect::<Vec<_>>()
    };
    let expected = [("FANCY".to_owned(), "resourcepacks/Fancy (1).zip".to_owned())];
    assert_eq!(known(), expected);

    // The project keeps the file that it has here.
    let newer = a_pack("Fancy, the second", 104);
    let theirs = packs_of(&trial, "other", Resource);
    fs::remove_file(theirs.join("Fancy.zip")).unwrap();
    fs::write(theirs.join("Newer.zip"), &newer).unwrap();
    knows(&trial, &[("fancy", newer, &["26.4.1"])]);
    trial
        .core
        .pack_updates("other", Resource, true)
        .await
        .unwrap();
    let (said, _) = copy(&trial, Resource, &["Newer.zip"]).await;
    assert_eq!(said, "Added: Newer");
    assert_eq!(known(), expected);
}

#[tokio::test]
async fn what_shader_packs_are_made_for_comes_from_modrinth() {
    let files = ["Both", "Mine", "New", "Old", "Used"]
        .map(|name| (format!("{name}.zip"), a_shader_pack(name)));
    let files: Vec<_> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.clone()))
        .collect();
    let trial = other_has(Shader, "1.21.1", &files);
    let config = packs_of(&trial, "other", Shader).join("../config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("iris.properties"), "shaderPack=Used.zip\n").unwrap();
    let content = |name: &str| a_shader_pack(name);
    knows(
        &trial,
        &[
            ("both", content("Both"), &["1.20.1", "26.4.1"]),
            ("new", content("New"), &["27.2", "27.1"]),
            ("old", content("Old"), &["1.20.1", "26.3", "26.2", "27.1"]),
        ],
    );
    let expected = [
        "Used.zip",
        "Both.zip",
        "Mine.zip",
        "New.zip Newer 27.1",
        "Old.zip Older 26.3",
    ];
    assert_eq!(seen(&trial, Shader).await, expected);

    let (said, _) = copy(&trial, Shader, &["Used.zip", "Both.zip"]).await;
    assert_eq!(said, "Added: Used, Both");
    let packs = trial.core.instance_packs("modded", Shader).await.unwrap();
    let on: Vec<_> = packs
        .iter()
        .filter(|pack| pack.is_on)
        .map(|pack| &pack.file)
        .collect();
    assert_eq!(on, ["Used.zip"]);
}

#[tokio::test]
async fn while_the_game_runs_a_copy_waits_to_be_turned_on() {
    let trial = other_has(Shader, "26.4.1", &[("Mist.zip", a_shader_pack("fog"))]);
    let _running = trial
        .core
        .busy
        .begin("modded", InstanceWork::Game)
        .ok()
        .unwrap();
    copy(&trial, Shader, &["Mist.zip"]).await;
    let packs = trial.core.instance_packs("modded", Shader).await.unwrap();
    assert_eq!(
        (packs[0].is_on, packs[0].waiting),
        (false, Some(ModChange::TurnOn))
    );
}

#[tokio::test]
async fn shader_packs_can_be_picked_when_nobody_says_what_they_are_made_for() {
    let trial = other_has(Shader, "1.21.1", &[("Mist.zip", a_shader_pack("fog"))]);
    trial
        .server
        .serve("/v2/version_files", [Answer::status(404)]);
    assert_eq!(seen(&trial, Shader).await, ["Mist.zip"]);
}
