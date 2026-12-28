//! The folder that the loader of an instance reads its mods from.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::error::{Error, ErrorCode, Result};
use crate::net::sha512_of;
use crate::store::patiently;
use crate::text::{fill, say};

/// What the name of a mod ends in, and what is behind that when the mod is turned off.
const ENDING: &str = ".jar";
const OFF: &str = ".disabled";

/// A mod in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModFile {
    pub path: PathBuf,
    pub is_on: bool,
    /// In small letters.
    pub sha512: String,
}

/// Reads every mod of a folder, and says which could not be read. Without the folder there are none. It
/// blocks.
pub(crate) fn mods_in(folder: &Path) -> (Vec<ModFile>, Vec<PathBuf>) {
    let (mut mods, mut unread) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let is_on = name.ends_with(ENDING);
        let is_mod = is_on
            || name
                .strip_suffix(OFF)
                .is_some_and(|on| on.ends_with(ENDING));
        if !is_mod || !path.is_file() {
            continue;
        }
        match sha512_of(&path) {
            Ok(sha512) => mods.push(ModFile {
                path,
                is_on,
                sha512,
            }),
            Err(_) => unread.push(path),
        }
    }
    (mods, unread)
}

/// Moves files that wait in `aside` into the folder and turns others on, in this order. A file of the player
/// is never replaced. When one step fails, those before it are taken back. It blocks.
pub(crate) fn put(aside: &Path, new: &[String], turn_on: &[PathBuf], folder: &Path) -> Result<()> {
    let on = turn_on.iter().map(|file| (file.clone(), turned_on(file)));
    let new = new.iter().map(|name| (aside.join(name), folder.join(name)));
    let moves: Vec<(PathBuf, PathBuf)> = on.chain(new).collect();
    if let Some((_, taken)) = moves.iter().find(|(_, to)| is_there(to)) {
        return Err(is_taken(taken));
    }
    fs::create_dir_all(folder).map_err(|error| not_put(folder, &error))?;
    for (done, (from, to)) in moves.iter().enumerate() {
        // Somebody may have put one there just now.
        let moved = match is_there(to) {
            true => Err(io::Error::from(ErrorKind::AlreadyExists)),
            false => patiently(|| fs::rename(from, to)),
        };
        if let Err(error) = moved {
            for (from, to) in moves[..done].iter().rev() {
                let _ = patiently(|| fs::rename(to, from));
            }
            return Err(not_put(to, &error));
        }
    }
    Ok(())
}

/// The name that a mod has once it is turned on.
fn turned_on(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let on = name.len().saturating_sub(OFF.len());
    file.with_file_name(name.get(..on).unwrap_or(&name))
}

fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_taken(path: &Path) -> Error {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let message = fill("mods.file-taken", &[("file", &name)]);
    Error::new(ErrorCode::Storage, message, path.display().to_string())
}

fn not_put(path: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", path.display());
    Error::new(ErrorCode::Storage, say("mods.not-put"), detail)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn folder(files: &[&str]) -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in files {
            fs::write(folder.path().join(name), name).unwrap();
        }
        folder
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap().flatten();
        let mut names: Vec<String> = entries
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn every_mod_is_read_whether_it_is_on_or_off() {
        let mods = folder(&["a.jar", "B.JAR", "c.jar.disabled", "d.zip", "e.disabled"]);
        fs::create_dir(mods.path().join("f.jar")).unwrap();

        let (mut found, unread) = mods_in(mods.path());

        found.sort_by_key(|one| one.path.to_string_lossy().to_lowercase());
        let seen: Vec<_> = found
            .iter()
            .map(|one| (one.path.file_name().unwrap().to_str().unwrap(), one.is_on))
            .collect();
        let expected = [("a.jar", true), ("B.JAR", true), ("c.jar.disabled", false)];
        assert_eq!(seen, expected);
        assert!(unread.is_empty());
        // `printf a.jar | sha512sum`
        assert!(found[0].sha512.starts_with(A_JAR), "{}", found[0].sha512);
        assert_eq!(mods_in(&mods.path().join("none")), (vec![], vec![]));
    }

    #[test]
    fn new_mods_move_in_and_others_are_turned_on() {
        let root = folder(&[]);
        let mods = root.path().join("mods");
        fs::create_dir(&mods).unwrap();
        fs::write(mods.join("lib.JAR.Disabled"), "lib").unwrap();
        let aside = folder(&["new.jar", "other.jar"]);

        let new = ["new.jar".to_owned()];
        put(aside.path(), &new, &[mods.join("lib.JAR.Disabled")], &mods).unwrap();

        assert_eq!(names(&mods), ["lib.JAR", "new.jar"]);
        assert_eq!(names(aside.path()), ["other.jar"]);
        // The first mod of an instance makes the folder.
        let first = root.path().join("game/mods");
        put(aside.path(), &["other.jar".to_owned()], &[], &first).unwrap();
        assert_eq!(names(&first), ["other.jar"]);
    }

    #[test]
    fn a_file_of_the_player_is_not_replaced_and_nothing_else_happens_then() {
        let mods = folder(&["mine.jar", "lib.jar.disabled"]);
        let aside = folder(&["new.jar"]);
        fs::write(aside.path().join("mine.jar"), "another one").unwrap();

        let new = ["new.jar".to_owned(), "mine.jar".to_owned()];
        let off = [mods.path().join("lib.jar.disabled")];
        let error = put(aside.path(), &new, &off, mods.path()).unwrap_err();

        assert_eq!(
            error.message,
            fill("mods.file-taken", &[("file", "mine.jar")])
        );
        assert_eq!(names(mods.path()), ["lib.jar.disabled", "mine.jar"]);
        assert_eq!(fs::read(mods.path().join("mine.jar")).unwrap(), b"mine.jar");
    }

    #[test]
    fn a_step_that_fails_takes_the_others_back() {
        let mods = folder(&["lib.jar.disabled"]);
        let aside = folder(&["new.jar"]);

        let new = ["new.jar".to_owned(), "not-there.jar".to_owned()];
        let off = [mods.path().join("lib.jar.disabled")];
        let error = put(aside.path(), &new, &off, mods.path()).unwrap_err();

        assert_eq!(error.message, say("mods.not-put"));
        assert_eq!(names(mods.path()), ["lib.jar.disabled"]);
        assert_eq!(names(aside.path()), ["new.jar"]);
    }

    const A_JAR: &str = "67de2ae6fd0ed4cce555da6d518ccca9";
}
