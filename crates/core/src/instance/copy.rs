//! A copy of an instance, to try something on. It is made aside and becomes an instance by a rename, when
//! all of it is there, so half a copy is never on the screen.

use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;
use specta::Type;
use tokio_util::sync::CancellationToken;

use super::{
    BACKUPS, FILE, FOLDER, GAME, Kept, KeptColour, WORLDS, checked, folder_of, gone, ids,
    next_colour,
};
use crate::error::{Error, ErrorCode, Result};
use crate::install::NATIVES;
use crate::launch::{JAVA_CRASH, RAW_JAVA_CRASH, RUNNING};
use crate::store::aside::{Aside, COPIES};
use crate::store::tree::{Part, Parts};
use crate::store::{self, patiently};
use crate::text::{Text, say};

/// What the player chose for a copy.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
pub struct InstanceCopy {
    pub name: String,
    /// Whether the worlds and their backups come along.
    pub worlds: bool,
}

/// A copy that is an instance now.
#[derive(Debug)]
pub(crate) struct Copied {
    pub id: String,
    /// What there is to say about it.
    pub said: Text,
}

/// Copies an instance under a new name and says how that went. `percent` hears how far it is. It blocks.
pub(crate) fn duplicate(
    root: &Path,
    id: &str,
    wanted: &InstanceCopy,
    percent: impl Fn(u8),
    stop: &CancellationToken,
) -> Result<Copied> {
    let name = checked(&wanted.name)?;
    let from = folder_of(root, id)?;
    let kept: Kept = store::read(&from.join(FILE))?.ok_or_else(|| gone(id))?;
    // The next launch makes them, and they belong to the game that runs now or to the one that crashed.
    let mut left_out = vec![
        // The copy gets a file of its own.
        FILE.into(),
        NATIVES.into(),
        RUNNING.into(),
        RAW_JAVA_CRASH.into(),
        JAVA_CRASH.into(),
    ];
    if !wanted.worlds {
        left_out.extend([Path::new(GAME).join(WORLDS), BACKUPS.into()]);
    }
    let parts = Parts::of(&from, &left_out).map_err(|(path, error)| not_copied(&path, &error))?;

    let copy = Aside::new(root, COPIES);
    let copy = copy.path();
    fs::create_dir_all(copy).map_err(|error| not_copied(copy, &error))?;
    let total = parts.size();
    let mut done = 0;
    for Part { path, file } in &parts.all {
        if stop.is_cancelled() {
            return Err(Error::cancelled());
        }
        let (source, target) = (from.join(path), copy.join(path));
        let made = match file {
            None => fs::create_dir(&target),
            Some(_) => patiently(|| fs::copy(&source, &target)).map(|_| ()),
        };
        if let Err(error) = made {
            // A start of the game can have removed the oldest backup of a world meanwhile.
            let is_backup = path.starts_with(BACKUPS) && error.kind() == io::ErrorKind::NotFound;
            if !is_backup {
                return Err(not_copied(&source, &error));
            }
        }
        done += file.unwrap_or(0);
        // The rest is for the end, which can take a moment.
        percent((done * 99).checked_div(total).unwrap_or(99) as u8);
    }
    fs::create_dir_all(copy.join(GAME)).map_err(|error| not_copied(copy, &error))?;
    let kept = Kept {
        name,
        last_played: None,
        // Without the worlds it has nothing that a mod has added to.
        world_mods: match wanted.worlds {
            true => kept.world_mods.clone(),
            false => Vec::new(),
        },
        // So that nobody takes one for the other.
        colour: Some(KeptColour::Known(next_colour(root))),
        ..kept
    };
    store::write(&copy.join(FILE), &kept)?;
    let id = settle(copy, &root.join(FOLDER), &kept.name)?;
    let said = match parts.links {
        0 => say("duplicate.done"),
        _ => say("duplicate.without-links"),
    };
    Ok(Copied { id, said })
}

/// Gives a copy its place among the instances, below the first ID of its name that is free, which is the answer.
fn settle(copy: &Path, folder: &Path, name: &str) -> Result<String> {
    let is_taken = |path: &Path| fs::symlink_metadata(path).is_ok();
    for id in ids(name) {
        let path = folder.join(&id);
        if is_taken(&path) {
            continue;
        }
        match patiently(|| fs::rename(copy, &path)) {
            Ok(()) => return Ok(id),
            // Something took the name just now.
            Err(_) if is_taken(&path) => {}
            Err(error) => return Err(not_copied(&path, &error)),
        }
    }
    let error = io::Error::from(io::ErrorKind::AlreadyExists);
    Err(not_copied(folder, &error))
}

fn not_copied(path: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", path.display());
    Error::new(ErrorCode::Storage, say("instance.not-copied"), detail)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use tempfile::TempDir;

    use super::super::{Colour, Game, InstanceChange, NewInstance, change, create, find};
    use super::*;
    use crate::meta::Kind;
    use crate::store::aside;
    use crate::store::aside::{MODS, PACKS, tidy_up};
    use crate::store::link_to;

    /// A data folder with the instance `survival`, which has a world, a mod and a setting.
    fn with_survival() -> TempDir {
        let root = tempfile::tempdir().unwrap();
        let survival = NewInstance {
            name: "Survival".to_owned(),
            game: Game {
                version: "26.4.1".to_owned(),
                kind: Kind::Release,
            },
            loader: None,
            folder: None,
            memory_mb: None,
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
        let more = r#"{ "lastPlayed": 1798200000, "presets": ["mine"], "worldMods": ["create"],"#;
        fs::write(&file, content.replacen('{', more, 1)).unwrap();
        root
    }

    fn copy(root: &TempDir, name: &str, worlds: bool) -> Result<Text> {
        let wanted = InstanceCopy {
            name: name.to_owned(),
            worlds,
        };
        let stop = CancellationToken::new();
        let copied = duplicate(root.path(), "survival", &wanted, |_| {}, &stop)?;
        assert!(
            root.path()
                .join(FOLDER)
                .join(copied.id)
                .join(FILE)
                .is_file()
        );
        Ok(copied.said)
    }

    fn ids_in(root: &TempDir) -> Vec<String> {
        let found = find(root.path()).unwrap().all;
        found.into_iter().map(|one| one.id).collect()
    }

    /// Nothing is left where copies are made.
    fn nothing_aside(root: &TempDir) -> bool {
        fs::read_dir(root.path().join(COPIES)).map_or(true, |mut left| left.next().is_none())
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
        assert_eq!(
            (found[0].colour, new.colour),
            (Colour::Violet, Colour::Green)
        );
        let folder = root.path().join("instances/survival-2");
        let read = |path: &str| fs::read_to_string(folder.join(path)).unwrap();
        assert_eq!(read(".minecraft/mods/sodium.jar"), "a mod");
        assert_eq!(read("backups/Oakridge.zip"), "a backup");
        assert!(read("instance.json").contains("mine"));
        let mods = crate::instance::world_mods(root.path(), "survival-2");
        assert_eq!(mods.unwrap(), ["create"]);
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
        let mods = crate::instance::world_mods(root.path(), "test").unwrap();
        assert!(mods.is_empty());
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

    /// A start of the game removes the oldest backup of a world. Nothing else may be missing in a copy.
    #[test]
    fn only_a_backup_can_go_while_the_copy_is_made() {
        for (gone, is_copied) in [("backups", true), (".minecraft/saves/Oakridge", false)] {
            let root = with_survival();
            let gone = root.path().join("instances/survival").join(gone);
            // Whichever comes first, one of them is still ahead.
            let (first, last) = (gone.join("0.zip"), gone.join("z.zip"));
            fs::write(&first, "a backup").unwrap();
            fs::write(&last, "a backup").unwrap();
            let remove = |_| {
                let _ = fs::remove_file(&first);
                let _ = fs::remove_file(&last);
            };
            let wanted = InstanceCopy {
                name: "B".to_owned(),
                worlds: true,
            };

            let stop = CancellationToken::new();
            let copied = duplicate(root.path(), "survival", &wanted, remove, &stop);

            assert_eq!(copied.is_ok(), is_copied, "{}", gone.display());
            assert!(nothing_aside(&root));
            if is_copied {
                let backups = root.path().join("instances/b/backups");
                assert!(backups.join("Oakridge.zip").is_file());
                assert!(!backups.join("z.zip").exists());
            }
        }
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

    #[test]
    fn what_an_ended_launcher_left_is_removed() {
        let root = tempfile::tempdir().unwrap();
        for place in [COPIES, MODS, PACKS, aside::WORLDS] {
            fs::create_dir_all(root.path().join(place).join("half/.minecraft")).unwrap();
        }

        tidy_up(root.path()).unwrap().join().unwrap();

        assert!(nothing_aside(&root));
        for place in [MODS, PACKS, aside::WORLDS] {
            let mut left = fs::read_dir(root.path().join(place)).unwrap();
            assert!(left.next().is_none(), "{place}");
        }
        assert!(tidy_up(root.path()).is_none());

        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("level.dat"), "a world").unwrap();
        fs::remove_dir(root.path().join(COPIES)).unwrap();
        link_to(elsewhere.path(), &root.path().join(COPIES));
        assert!(tidy_up(root.path()).is_none());
    }
}
