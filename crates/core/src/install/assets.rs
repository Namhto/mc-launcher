//! The assets of a version: its sounds, its languages and the textures that are not in the game itself.
//! The index of the version names each of them, and each is kept once under its hash, whichever versions
//! use it. The oldest versions look for them under their names, so for these they are laid out again.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;

use super::{Files, damaged, expected, fits};
use crate::error::{Error, ErrorCode, Result};
use crate::meta::description::{cut, is_path_with_spaces, sha1};
use crate::meta::{Remote, Resolved, unreadable};
use crate::net::Download;
use crate::store::patiently;
use crate::text::say;

const ASSETS: &str = "shared/assets";

/// The largest index that is read. Mojang's have less than 1 MB.
const LARGEST_INDEX: u64 = 16 * 1024 * 1024;

/// The list of the assets of a version. What it has beside the parts named here is left aside.
#[derive(Deserialize)]
struct Index {
    objects: BTreeMap<String, Object>,
    /// The game looks for them in one folder that all instances use.
    #[serde(default, rename = "virtual")]
    in_one_folder: bool,
    /// The game looks for them in its own folder.
    #[serde(default)]
    map_to_resources: bool,
}

#[derive(Deserialize)]
struct Object {
    hash: String,
    size: u64,
}

/// The index as a file to fetch.
pub fn index_of(resolved: &Resolved, root: &Path) -> Result<Download> {
    let index = &resolved.asset_index;
    let expected = expected(&resolved.id, &index.file)?;
    if expected.size() > LARGEST_INDEX {
        let fault = format!("the index of its assets has {} bytes", expected.size());
        return Err(unreadable(&resolved.id, fault));
    }
    Ok(Download {
        url: index.file.url.clone(),
        target: place_of_the_index(resolved, root),
        expected,
    })
}

/// Adds every asset to the files of the install, and how the game writes its log. The index has to be
/// in the store.
pub fn add(files: &mut Files, resolved: &Resolved, root: &Path, server: &str) -> Result<()> {
    if let Some(logging) = &resolved.logging {
        let place = root.join(ASSETS).join("log_configs").join(&logging.id);
        files.add(place, &logging.file)?;
    }
    let server = server.trim_end_matches('/');
    for object in read(resolved, root)?.objects.into_values() {
        let below = below_the_objects(&object.hash);
        let place = root.join(ASSETS).join(&below);
        let file = Remote {
            url: format!("{server}/{}", below.trim_start_matches("objects/")),
            sha1: Some(object.hash),
            size: Some(object.size),
        };
        files.add(place, &file)?;
    }
    Ok(())
}

/// Puts the assets where this version looks for them, and says which folder that is: what stands for
/// `${game_assets}` in its options. `game_folder` is the one the game runs in. It blocks.
pub fn lay_out(resolved: &Resolved, root: &Path, game_folder: &Path) -> Result<PathBuf> {
    // Two launches at the same time would write the same files.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    let index = read(resolved, root)?;
    let (folder, is_the_players) = if index.map_to_resources {
        (game_folder.join("resources"), true)
    } else if index.in_one_folder {
        let ours = root.join(ASSETS).join("virtual");
        (ours.join(&resolved.asset_index.id), false)
    } else {
        return Ok(root.join(ASSETS));
    };
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    for (name, object) in &index.objects {
        let place = folder.join(name);
        let remote = Remote {
            url: String::new(),
            sha1: Some(object.hash.clone()),
            size: Some(object.size),
        };
        let expected = expected(&resolved.id, &remote)?;
        // In the folder of an instance a file that the player has changed is theirs.
        let is_there = if is_the_players {
            place.exists()
        } else {
            fits(&expected, &place)?
        };
        if is_there {
            continue;
        }
        let kept = root.join(ASSETS).join(below_the_objects(&object.hash));
        if !fits(&expected, &kept)? {
            return Err(damaged(&kept, "it is not the asset of the index"));
        }
        copy(&kept, &place).map_err(|error| {
            Error::new(
                ErrorCode::Storage,
                say("install.not-unpacked"),
                format!("{}: {error}", place.display()),
            )
        })?;
    }
    Ok(folder)
}

/// A copy that is whole or not there, whatever ends the launcher meanwhile.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut unfinished = to.as_os_str().to_owned();
    unfinished.push(".tmp");
    let unfinished = PathBuf::from(unfinished);
    fs::create_dir_all(to.parent().expect("an asset is below a folder"))?;
    let copied = patiently(|| fs::copy(from, &unfinished))
        // Without this, a power cut could leave a file of the right size with nothing in it.
        .and_then(|_| File::options().write(true).open(&unfinished)?.sync_all())
        .and_then(|()| patiently(|| fs::rename(&unfinished, to)));
    if copied.is_err() {
        let _ = fs::remove_file(&unfinished);
    }
    copied
}

fn place_of_the_index(resolved: &Resolved, root: &Path) -> PathBuf {
    let name = format!("{}.json", resolved.asset_index.id);
    root.join(ASSETS).join("indexes").join(name)
}

/// Where an asset is, below the folder of the assets and with `/` between the folders. The hash is one
/// that was looked at.
fn below_the_objects(hash: &str) -> String {
    format!("objects/{}/{hash}", &hash[..2])
}

/// The index from the store, when it is still the one that the description names. Each name in it is a
/// safe path below a folder, and each hash is one.
fn read(resolved: &Resolved, root: &Path) -> Result<Index> {
    let file = index_of(resolved, root)?;
    if !fits(&file.expected, &file.target)? {
        return Err(damaged(
            &file.target,
            "it is not the index of the description",
        ));
    }
    let bytes = patiently(|| fs::read(&file.target))
        .map_err(|error| damaged(&file.target, &error.to_string()))?;
    let faulty = |fault: String| {
        let id = &resolved.asset_index.id;
        unreadable(
            &resolved.id,
            format!("the index {id} of its assets: {fault}"),
        )
    };
    let mut index: Index =
        serde_json::from_slice(&bytes).map_err(|error| faulty(error.to_string()))?;
    for (name, object) in &mut index.objects {
        if !is_path_with_spaces(name) {
            return Err(faulty(format!("{:?} is no path below a folder", cut(name))));
        }
        let hash = sha1(&object.hash);
        object.hash = hash.ok_or_else(|| faulty(format!("{:?} has no SHA-1", cut(name))))?;
    }
    Ok(index)
}

#[cfg(test)]
mod tests {
    use mc_launcher_test_server::Answer;
    use serde_json::{Value, json};

    use super::super::tests::{Bench, LANGUAGE, SOUND, failure, index, object, sha1_of};
    use super::*;
    use crate::meta::{Computer, description};
    use crate::task::TaskState;

    const INDEX: &str = "assets/indexes/5.json";

    /// A version whose index is this one.
    fn with_the_index(bench: &Bench, index: &str) -> Value {
        let mut game = bench.game("1.7.2");
        let mut file = bench.file("/index.json", index.as_bytes());
        file["id"] = json!("5");
        game["assetIndex"] = file;
        bench.mojang_describes(std::slice::from_ref(&game));
        bench.mojang_has_the_files();
        bench.server.serve("/index.json", [Answer::file(index)]);
        game
    }

    fn resolved(game: &Value) -> Resolved {
        let hosts = ["127.0.0.1".to_owned()];
        let (description, _) = description::read(game.to_string().as_bytes(), &hosts).unwrap();
        description.resolve(&Computer::this(), &[]).unwrap()
    }

    /// The small version with its assets in the store, whose index also says this.
    fn installed(says: &str) -> (Bench, Resolved, PathBuf) {
        let bench = Bench::new();
        let mut index = index();
        if !says.is_empty() {
            index[says] = json!(true);
        }
        let game = with_the_index(&bench, &index.to_string());
        assert_eq!(bench.install("1.7.2").state, TaskState::Finished);
        let root = bench.folder.path().join("data");
        (bench, resolved(&game), root)
    }

    fn read_all(folder: &Path) -> Vec<(&'static str, Vec<u8>)> {
        let names = [
            "lang/de_DE.lang",
            "sounds/step/wood.ogg",
            "sounds/wood click.ogg",
        ];
        let read = |name| (name, fs::read(folder.join(name)).unwrap_or_default());
        names.map(read).to_vec()
    }

    fn whole() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("lang/de_DE.lang", LANGUAGE.to_vec()),
            ("sounds/step/wood.ogg", SOUND.to_vec()),
            ("sounds/wood click.ogg", SOUND.to_vec()),
        ]
    }

    #[test]
    fn the_index_and_each_asset_are_in_the_store_by_their_hash() {
        let (bench, _, _) = installed("");

        let kept = fs::read_to_string(bench.in_the_store(INDEX)).unwrap();
        assert_eq!(kept, index().to_string());
        for content in [SOUND, LANGUAGE] {
            let place = format!("assets/objects/{}", object(content));
            assert_eq!(fs::read(bench.in_the_store(&place)).unwrap(), content);
        }
        // The sound has two names and is fetched once.
        let sound = format!("/assets/{}", object(SOUND));
        assert_eq!(bench.server.requests_for(&sound).len(), 1);
    }

    #[test]
    fn how_the_game_writes_its_log_is_fetched_too() {
        let bench = Bench::new();
        let mut game = bench.game("1.18.2");
        let mut file = bench.file("/log.xml", b"<xml/>");
        file["id"] = json!("client-1.12.xml");
        let argument = "-Dlog4j.configurationFile=${path}";
        game["logging"] = json!({ "client": { "argument": argument, "file": file } });
        bench.mojang_describes(&[game]);
        bench.mojang_has_the_files();
        bench.server.serve("/log.xml", [Answer::file(b"<xml/>")]);

        assert_eq!(bench.install("1.18.2").state, TaskState::Finished);

        let place = bench.in_the_store("assets/log_configs/client-1.12.xml");
        assert_eq!(fs::read(place).unwrap(), b"<xml/>");
    }

    #[test]
    fn an_index_that_makes_no_sense_ends_the_install_before_a_download() {
        let sha1 = sha1_of(SOUND);
        let names = |name: &str, hash: &str| {
            json!({ "objects": { name: { "hash": hash, "size": 7 } } }).to_string()
        };
        for (index, fault) in [
            ("no index".to_owned(), "expected ident"),
            ("{}".to_owned(), "missing field `objects`"),
            (names("a.ogg", "../../evil"), "\"a.ogg\" has no SHA-1"),
            (names("a.ogg", &sha1[1..]), "\"a.ogg\" has no SHA-1"),
            (names("../evil", &sha1), "\"../evil\" is no path"),
            (names("a/C:/evil", &sha1), "\"a/C:/evil\" is no path"),
        ] {
            let bench = Bench::new();
            let game = with_the_index(&bench, &index);

            let failed = bench.install("1.7.2");

            let error = failure(&failed);
            assert_eq!(error.code, ErrorCode::WrongContent, "{index}");
            assert_eq!(bench.files_asked_for(), ["/index.json"], "{index}");
            let root = bench.folder.path().join("data");
            let detail = lay_out(&resolved(&game), &root, &root).unwrap_err().detail;
            let start = "the description of 1.7.2: the index 5 of its assets: ";
            assert!(detail.starts_with(start), "{detail}");
            assert!(detail.contains(fault), "{detail}");
        }
    }

    #[test]
    fn an_index_that_is_too_large_is_not_fetched() {
        let bench = Bench::new();
        let mut game = bench.game("1.18.2");
        game["assetIndex"]["size"] = json!(LARGEST_INDEX);
        assert!(index_of(&resolved(&game), Path::new("data")).is_ok());

        game["assetIndex"]["size"] = json!(LARGEST_INDEX + 1);
        let refused = index_of(&resolved(&game), Path::new("data")).unwrap_err();

        assert_eq!(refused.code, ErrorCode::WrongContent);
    }

    #[test]
    fn a_later_version_finds_its_assets_by_their_hash() {
        let (_bench, resolved, root) = installed("");

        let folder = lay_out(&resolved, &root, &root.join("game")).unwrap();

        assert_eq!(folder, root.join("shared/assets"));
        assert!(!folder.join("virtual").exists());
        assert!(!root.join("game").exists());
    }

    #[test]
    fn an_old_version_finds_its_assets_by_name_in_one_folder() {
        let (_bench, resolved, root) = installed("virtual");

        let folder = lay_out(&resolved, &root, &root.join("game")).unwrap();

        assert_eq!(folder, root.join("shared/assets/virtual/5"));
        assert_eq!(read_all(&folder), whole());
        assert!(!root.join("game").exists());

        // What is wrong there is put right by the next launch.
        fs::write(folder.join("lang/de_DE.lang"), b"A language").unwrap();
        fs::remove_file(folder.join("sounds/step/wood.ogg")).unwrap();
        lay_out(&resolved, &root, &root.join("game")).unwrap();
        assert_eq!(read_all(&folder), whole());
    }

    #[test]
    fn the_oldest_versions_find_their_assets_in_the_folder_of_the_game() {
        let (_bench, resolved, root) = installed("map_to_resources");
        let game = root.join("instances/old/.minecraft");

        let folder = lay_out(&resolved, &root, &game).unwrap();

        assert_eq!(folder, game.join("resources"));
        assert_eq!(read_all(&folder), whole());
        assert!(!root.join("shared/assets/virtual").exists());

        // A sound that the player has changed stays, and one that is gone comes back.
        fs::write(folder.join("sounds/wood click.ogg"), b"mine").unwrap();
        fs::remove_file(folder.join("lang/de_DE.lang")).unwrap();
        lay_out(&resolved, &root, &game).unwrap();
        let mut expected = whole();
        expected[2].1 = b"mine".to_vec();
        assert_eq!(read_all(&folder), expected);
    }

    #[test]
    fn launches_at_the_same_time_share_the_folder_of_an_old_version() {
        let (_bench, resolved, root) = installed("virtual");
        for _ in 0..20 {
            let folder = root.join("shared/assets/virtual/5");
            let _ = fs::remove_dir_all(&folder);

            std::thread::scope(|scope| {
                let lay_out = || lay_out(&resolved, &root, &root);
                let launches: Vec<_> = (0..8).map(|_| scope.spawn(lay_out)).collect();
                for launch in launches {
                    assert_eq!(launch.join().unwrap().unwrap(), folder);
                }
            });

            assert_eq!(read_all(&folder), whole());
        }
    }

    #[test]
    fn a_damaged_asset_or_index_is_not_laid_out() {
        for damaged in [
            INDEX.to_owned(),
            format!("assets/objects/{}", object(SOUND)),
        ] {
            let (bench, resolved, root) = installed("virtual");
            fs::write(bench.in_the_store(&damaged), b"A sound").unwrap();

            let error = lay_out(&resolved, &root, &root).unwrap_err();

            assert_eq!(error.code, ErrorCode::DamagedFile);
            let click = root.join("shared/assets/virtual/5/sounds/wood click.ogg");
            assert!(!click.exists());

            // Another install puts it right.
            assert_eq!(bench.install("1.7.2").state, TaskState::Finished);
            assert!(lay_out(&resolved, &root, &root).is_ok());
        }
    }

    #[test]
    fn a_place_that_cannot_be_written_is_a_problem_of_the_disk() {
        let (_bench, resolved, root) = installed("map_to_resources");
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        fs::write(game.join("resources"), "a file in the place of the folder").unwrap();

        let error = lay_out(&resolved, &root, &game).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
    }

    #[test]
    fn a_copy_that_does_not_come_about_leaves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("sound.ogg");
        fs::write(&from, SOUND).unwrap();
        // A folder with something in it cannot be replaced by a file.
        let to = folder.path().join("place");
        fs::create_dir_all(to.join("inside")).unwrap();

        assert!(copy(&from, &to).is_err());

        assert!(!folder.path().join("place.tmp").exists());
        assert!(to.join("inside").is_dir());
    }
}
