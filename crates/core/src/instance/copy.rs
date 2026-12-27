//! A copy of an instance, to try something on. It is made aside and becomes an instance by a rename, when
//! all of it is there, so half a copy is never on the screen.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use serde::Deserialize;
use specta::Type;
use tokio_util::sync::CancellationToken;

use super::{FILE, FOLDER, GAME, Kept, WORLDS, checked, folder_of, gone, ids};
use crate::error::{Error, ErrorCode, Result};
use crate::install::NATIVES;
use crate::launch::{JAVA_CRASH, RAW_JAVA_CRASH, RUNNING};
use crate::store::{self, patiently};
use crate::text::{Text, say};

/// Where copies are made, inside the data folder.
const ASIDE: &str = "cache/copies";

/// The backups of the worlds, inside the folder of an instance.
const BACKUPS: &str = "backups";

/// What the player chose for a copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
pub struct InstanceCopy {
    pub name: String,
    /// Whether the worlds and their backups come along.
    pub worlds: bool,
}

/// Something to copy, with its place below the folder of the instance.
struct Part {
    path: PathBuf,
    /// The bytes of a file. A folder has none.
    file: Option<u64>,
}

/// What is in an instance.
#[derive(Default)]
struct Parts {
    /// A folder comes before what is in it.
    all: Vec<Part>,
    /// How many links lead somewhere else. A copy with the same links would share what is behind them with
    /// its original, and what one instance does there would happen to the other.
    links: usize,
}

/// The folder of a copy that is being made. What is still there at the end is only a part of one, and goes.
struct Aside(PathBuf);

impl Drop for Aside {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = patiently(|| fs::remove_dir_all(&self.0));
        }
    }
}

/// The IDs of the instances that are being copied now. None of them is deleted meanwhile.
#[derive(Clone, Default)]
pub(crate) struct Copying(Arc<Mutex<Vec<String>>>);

/// Says until it is dropped that an instance is being copied.
pub(crate) struct Held {
    copying: Copying,
    id: String,
}

impl Copying {
    pub fn hold(&self, id: &str) -> Held {
        self.ids().push(id.to_owned());
        Held {
            copying: self.clone(),
            id: id.to_owned(),
        }
    }

    pub fn has(&self, id: &str) -> bool {
        self.ids().iter().any(|held| held == id)
    }

    fn ids(&self) -> MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut ids = self.copying.ids();
        // The same instance can be copied twice at a time.
        if let Some(at) = ids.iter().position(|id| *id == self.id) {
            ids.swap_remove(at);
        }
    }
}

/// Copies an instance under a new name and says how that went. `percent` hears how far it is. It blocks.
pub(crate) fn duplicate(
    root: &Path,
    id: &str,
    wanted: &InstanceCopy,
    percent: impl Fn(u8),
    stop: &CancellationToken,
) -> Result<Text> {
    let name = checked(&wanted.name)?;
    let from = folder_of(root, id)?;
    let kept: Kept = store::read(&from.join(FILE))?.ok_or_else(|| gone(id))?;
    // The next launch makes them, and they belong to the game that runs now or to the one that crashed.
    let mut left_out = vec![
        NATIVES.into(),
        RUNNING.into(),
        RAW_JAVA_CRASH.into(),
        JAVA_CRASH.into(),
    ];
    if !wanted.worlds {
        left_out.extend([Path::new(GAME).join(WORLDS), BACKUPS.into()]);
    }
    let mut parts = Parts::default();
    look(&from, Path::new(""), &left_out, &mut parts)?;

    let aside = root.join(ASIDE);
    let copy = Aside(aside.join(format!("{:016x}", fastrand::u64(..))));
    fs::create_dir_all(&copy.0).map_err(|error| not_copied(&aside, &error))?;
    let total: u64 = parts.all.iter().filter_map(|part| part.file).sum();
    let mut done = 0;
    for Part { path, file } in &parts.all {
        if stop.is_cancelled() {
            return Err(Error::cancelled());
        }
        let (source, target) = (from.join(path), copy.0.join(path));
        let made = match file {
            None => fs::create_dir(&target),
            Some(_) => patiently(|| fs::copy(&source, &target)).map(|_| ()),
        };
        made.map_err(|error| not_copied(&source, &error))?;
        done += file.unwrap_or(0);
        // The rest is for the end, which can take a moment.
        percent((done * 99).checked_div(total).unwrap_or(99) as u8);
    }
    fs::create_dir_all(copy.0.join(GAME)).map_err(|error| not_copied(&copy.0, &error))?;
    let kept = Kept {
        name,
        last_played: None,
        ..kept
    };
    store::write(&copy.0.join(FILE), &kept)?;
    settle(&copy.0, &root.join(FOLDER), &kept.name)?;
    Ok(match parts.links {
        0 => say("duplicate.done"),
        _ => say("duplicate.without-links"),
    })
}

/// Finds what is in a folder of an instance, and in the folders below it. `below` is its place in `from`.
fn look(from: &Path, below: &Path, left_out: &[PathBuf], parts: &mut Parts) -> Result<()> {
    let folder = from.join(below);
    let unreadable = |error| not_copied(&folder, &error);
    for entry in fs::read_dir(&folder).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let path = below.join(entry.file_name());
        // The copy gets a file of its own.
        if is_same(&path, Path::new(FILE)) || left_out.iter().any(|out| is_same(&path, out)) {
            continue;
        }
        // It speaks of the entry itself, so a link is a link here, and a junction of Windows is one too.
        let about = entry.metadata().map_err(unreadable)?;
        if about.is_symlink() {
            parts.links += 1;
            continue;
        }
        let file = about.is_file().then_some(about.len());
        parts.all.push(Part {
            path: path.clone(),
            file,
        });
        if about.is_dir() {
            look(from, &path, left_out, parts)?;
        }
    }
    Ok(())
}

/// Whether two paths lead to the same place. To Windows, "Saves" and "saves" are one folder.
fn is_same(one: &Path, other: &Path) -> bool {
    one == other || cfg!(windows) && one.as_os_str().eq_ignore_ascii_case(other)
}

/// Gives a copy its place among the instances, below the first ID of its name that is free.
fn settle(copy: &Path, folder: &Path, name: &str) -> Result<()> {
    let is_taken = |path: &Path| fs::symlink_metadata(path).is_ok();
    for id in ids(name) {
        let path = folder.join(&id);
        if is_taken(&path) {
            continue;
        }
        match patiently(|| fs::rename(copy, &path)) {
            Ok(()) => return Ok(()),
            // Something took the name just now.
            Err(_) if is_taken(&path) => {}
            Err(error) => return Err(not_copied(&path, &error)),
        }
    }
    let error = io::Error::from(io::ErrorKind::AlreadyExists);
    Err(not_copied(folder, &error))
}

/// Removes what a launcher that was ended in the middle of a copy left behind. That can be thousands of
/// files, so nobody waits for it. A copy that begins meanwhile is not among what is removed.
pub(crate) fn tidy_up(root: &Path) -> Option<JoinHandle<()>> {
    let aside = root.join(ASIDE);
    // Behind a link is the folder of somebody else.
    if fs::symlink_metadata(&aside).ok()?.is_symlink() {
        return None;
    }
    let left = fs::read_dir(aside).ok()?;
    let left: Vec<PathBuf> = left.flatten().map(|entry| entry.path()).collect();
    (!left.is_empty()).then(|| {
        thread::spawn(move || {
            for half in left {
                let _ = fs::remove_dir_all(half);
            }
        })
    })
}

fn not_copied(path: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", path.display());
    Error::new(ErrorCode::Storage, say("instance.not-copied"), detail)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use tempfile::TempDir;

    use super::super::{Game, InstanceChange, NewInstance, change, create, find};
    use super::*;
    use crate::meta::Kind;

    /// A data folder with the instance `survival`, which has a world, a mod and a setting.
    fn with_survival() -> TempDir {
        let root = tempfile::tempdir().unwrap();
        let survival = NewInstance {
            name: "Survival".to_owned(),
            game: Game {
                version: "26.4.1".to_owned(),
                kind: Kind::Release,
            },
            folder: None,
        };
        create(root.path(), survival).unwrap();
        for (path, content) in [
            (".minecraft/saves/Oakridge/level.dat", "a world"),
            (".minecraft/mods/sodium.jar", "a mod"),
            ("backups/Oakridge.zip", "a backup"),
            ("natives/lwjgl.dll", "native code of the last launch"),
            (RUNNING, "{}"),
            (RAW_JAVA_CRASH, "with a token"),
            (JAVA_CRASH, "of the other game"),
        ] {
            let path = root.path().join("instances/survival").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let file = root.path().join("instances/survival/instance.json");
        let content = fs::read_to_string(&file).unwrap();
        let more = r#"{ "lastPlayed": 1798200000, "presets": ["mine"],"#;
        fs::write(&file, content.replacen('{', more, 1)).unwrap();
        root
    }

    fn copy(root: &TempDir, name: &str, worlds: bool) -> Result<Text> {
        let wanted = InstanceCopy {
            name: name.to_owned(),
            worlds,
        };
        let stop = CancellationToken::new();
        duplicate(root.path(), "survival", &wanted, |_| {}, &stop)
    }

    fn ids_in(root: &TempDir) -> Vec<String> {
        let found = find(root.path()).unwrap().all;
        found.into_iter().map(|one| one.id).collect()
    }

    /// Nothing is left where copies are made.
    fn nothing_aside(root: &TempDir) -> bool {
        fs::read_dir(root.path().join(ASIDE)).map_or(true, |mut left| left.next().is_none())
    }

    #[test]
    fn a_copy_has_everything_and_is_an_instance_of_its_own() {
        let root = with_survival();

        assert_eq!(copy(&root, " Survival ", true).unwrap(), "Copied");

        // The one that was played comes first.
        let found = find(root.path()).unwrap().all;
        assert_eq!(ids_in(&root), ["survival", "survival-2"]);
        let new = &found[1];
        assert_eq!(
            (new.name.as_str(), new.worlds, new.mods),
            ("Survival", 1, 1)
        );
        assert_eq!(new.last_played, None);
        let folder = root.path().join("instances/survival-2");
        let read = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
        assert_eq!(read(".minecraft/mods/sodium.jar"), "a mod");
        assert_eq!(read("backups/Oakridge.zip"), "a backup");
        assert!(read("instance.json").contains("mine"));
        for own in ["natives", RUNNING, RAW_JAVA_CRASH, JAVA_CRASH] {
            assert!(!folder.join(own).exists(), "{own}");
        }
        assert!(nothing_aside(&root));

        // What happens to one does not happen to the other.
        fs::write(folder.join(".minecraft/mods/sodium.jar"), "another").unwrap();
        change(
            root.path(),
            "survival-2",
            InstanceChange::Name("Copy".into()),
        )
        .unwrap();
        let old = root.path().join("instances/survival");
        assert_eq!(
            fs::read_to_string(old.join(".minecraft/mods/sodium.jar")).unwrap(),
            "a mod"
        );
        assert_eq!(find(root.path()).unwrap().all[0].name, "Survival");
    }

    #[test]
    fn the_worlds_and_their_backups_can_stay_out() {
        let root = with_survival();

        copy(&root, "Test", false).unwrap();

        let folder = root.path().join("instances/test");
        assert!(!folder.join(".minecraft/saves").exists());
        assert!(!folder.join("backups").exists());
        assert!(folder.join(".minecraft/mods/sodium.jar").is_file());
        assert_eq!(find(root.path()).unwrap().all[0].worlds, 1);
    }

    /// The game does not mind how the folder is written on Windows, and neither does the count of the worlds.
    #[cfg(windows)]
    #[test]
    fn worlds_in_a_folder_written_in_another_way_stay_out_too() {
        let root = with_survival();
        let game = root.path().join("instances/survival/.minecraft");
        fs::rename(game.join("saves"), game.join("Saves")).unwrap();

        copy(&root, "Test", false).unwrap();

        assert!(!root.path().join("instances/test/.minecraft/saves").exists());
    }

    #[test]
    fn a_copy_that_is_stopped_or_fails_leaves_nothing() {
        let root = with_survival();
        let wanted = |name: &str| InstanceCopy {
            name: name.to_owned(),
            worlds: true,
        };
        let stop = CancellationToken::new();
        let said = RefCell::new(Vec::new());
        // It is stopped after the first part.
        let percent = |percent| {
            said.borrow_mut().push(percent);
            stop.cancel();
        };

        let error = duplicate(root.path(), "survival", &wanted("B"), percent, &stop).unwrap_err();

        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(said.borrow().len(), 1);
        for (id, name, message) in [
            ("survival", " ", "Give the instance a name."),
            ("pvp", "B", "This instance is not there any more."),
            ("..", "B", "This instance is not there any more."),
        ] {
            let stop = CancellationToken::new();
            let error = duplicate(root.path(), id, &wanted(name), |_| {}, &stop).unwrap_err();
            assert_eq!(error.message, message);
        }
        assert_eq!(ids_in(&root), ["survival"]);
        assert!(nothing_aside(&root));
    }

    /// The game keeps some files to itself while it runs.
    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_keeps_ends_the_copy() {
        use std::os::windows::fs::OpenOptionsExt;

        let root = with_survival();
        let world = root.path().join("instances/survival/.minecraft/saves");
        let open = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(world.join("Oakridge/level.dat"));

        let error = copy(&root, "B", true).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert!(
            error.message.contains("such as the game"),
            "{}",
            error.message
        );
        assert_eq!(ids_in(&root), ["survival"]);
        assert!(nothing_aside(&root));
        drop(open);
        assert!(copy(&root, "B", true).is_ok());
    }

    #[test]
    fn a_copy_shares_nothing_through_a_link() {
        let root = with_survival();
        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("level.dat"), "shared").unwrap();
        let link = root
            .path()
            .join("instances/survival/.minecraft/saves/Linked");
        link_to(elsewhere.path(), &link);

        let said = copy(&root, "B", true).unwrap();

        assert_eq!(said, "Copied without the links to other folders");
        let worlds = root.path().join("instances/b/.minecraft/saves");
        assert!(worlds.join("Oakridge").is_dir());
        assert!(fs::symlink_metadata(worlds.join("Linked")).is_err());
        assert!(elsewhere.path().join("level.dat").is_file());
    }

    #[cfg(unix)]
    fn link_to(folder: &Path, link: &Path) {
        std::os::unix::fs::symlink(folder, link).unwrap();
    }

    /// A junction, which everybody may make. A symbolic link needs a right that few users have.
    #[cfg(windows)]
    fn link_to(folder: &Path, link: &Path) {
        // With the separator of Windows alone: what follows another one is an option to it.
        let link: PathBuf = link.components().collect();
        let mut mklink = std::process::Command::new("cmd");
        mklink.args(["/c", "mklink", "/J"]).arg(&link).arg(folder);
        assert!(mklink.output().unwrap().status.success());
        assert!(link.join("level.dat").is_file());
    }

    #[test]
    fn what_an_ended_launcher_left_is_removed() {
        let root = tempfile::tempdir().unwrap();
        let left = root.path().join(ASIDE).join("half/.minecraft");
        fs::create_dir_all(left).unwrap();

        tidy_up(root.path()).unwrap().join().unwrap();

        assert!(nothing_aside(&root));
        assert!(tidy_up(root.path()).is_none());

        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("level.dat"), "a world").unwrap();
        fs::remove_dir(root.path().join(ASIDE)).unwrap();
        link_to(elsewhere.path(), &root.path().join(ASIDE));
        assert!(tidy_up(root.path()).is_none());
    }
}
