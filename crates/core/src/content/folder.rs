//! The folder that the loader of an instance reads its mods from.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::{Error, ErrorCode, Result};
use crate::net::sha512_of;
use crate::store::patiently;
use crate::text::{fill, say};

/// What the name of a mod ends in, and what is behind that when the mod is turned off.
pub(super) const ENDING: &str = ".jar";
const OFF: &str = ".disabled";

/// A mod in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModFile {
    pub path: PathBuf,
    /// The name of the file while it is on.
    pub name: String,
    pub is_on: bool,
    /// In small letters.
    pub sha512: String,
}

impl ModFile {
    /// The name of its file as it is now.
    pub fn name_now(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

/// Where the mod with this file name is, which comes from outside, its name while it is on, and whether it is.
/// Nothing when there is none. It blocks.
pub(crate) fn path_of(folder: &Path, file: &str) -> Option<(PathBuf, String, bool)> {
    let path = folder.join(file);
    let is_name = Path::new(file).file_name().is_some_and(|name| name == file);
    let (name, is_on) = mod_name(&path).filter(|_| is_name && path.is_file())?;
    Some((path, name, is_on))
}

/// The mod with this file name. It reads all of it.
pub(crate) fn one(folder: &Path, file: &str) -> io::Result<Option<ModFile>> {
    let Some((path, name, is_on)) = path_of(folder, file) else {
        return Ok(None);
    };
    let sha512 = sha512_of(&path)?;
    Ok(Some(ModFile {
        path,
        name,
        is_on,
        sha512,
    }))
}

/// Reads every mod of a folder, and says which could not be read. Without the folder there are none. It
/// blocks.
pub(crate) fn mods_in(folder: &Path) -> (Vec<ModFile>, Vec<PathBuf>) {
    let (mut mods, mut unread) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some((name, is_on)) = mod_name(&path) else {
            continue;
        };
        if !path.is_file() {
            continue;
        }
        match sha512_of(&path) {
            Ok(sha512) => mods.push(ModFile {
                path,
                name,
                is_on,
                sha512,
            }),
            Err(_) => unread.push(path),
        }
    }
    (mods, unread)
}

/// The name of a mod while it is on, and whether it is. Nothing for any other file.
pub(crate) fn mod_name(file: &Path) -> Option<(String, bool)> {
    let name = file.file_name()?.to_string_lossy();
    let is_on = name.to_lowercase().ends_with(ENDING);
    let on = if is_on {
        file.to_owned()
    } else {
        turned_on(file)
    };
    let on = on.file_name()?.to_string_lossy().into_owned();
    let is_mod = is_on || name.to_lowercase() == format!("{on}{OFF}").to_lowercase();
    (is_mod && on.to_lowercase().ends_with(ENDING)).then_some((on, is_on))
}

/// Whether the loader reads a mod.
pub(crate) fn is_on(file: &Path) -> bool {
    mod_name(file).is_some_and(|(_, is_on)| is_on)
}

/// The name of the file of a mod that is on or off.
pub(crate) fn file_name(on: &str, is_on: bool) -> String {
    format!("{on}{}", if is_on { "" } else { OFF })
}

/// What happens to a file in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// One with this name comes in.
    New(String),
    /// This one is turned on.
    On(PathBuf),
    /// This one goes from here to there, out of the folder or into it.
    Move(PathBuf, PathBuf),
}

/// From where to where a file goes.
pub(crate) type Move = (PathBuf, PathBuf);

/// The moves that make these changes, with the new files in `aside`. It is refused when one of them would
/// need the name of a file that is there, or of another one. A name is free once the file that had it has gone
/// before. It blocks.
pub(crate) fn moves(changes: &[Change], aside: &Path, folder: &Path) -> Result<Vec<Move>> {
    let small = |path: &Path| path.to_string_lossy().to_lowercase();
    // Windows does not tell large and small letters apart.
    let (mut names, mut left) = (HashSet::new(), HashSet::new());
    let mut moves = Vec::new();
    for change in changes {
        let (from, to) = match change {
            Change::New(name) => (aside.join(name), folder.join(name)),
            Change::On(file) => (file.clone(), turned_on(file)),
            Change::Move(from, to) => (from.clone(), to.clone()),
        };
        if is_there(&to) && !left.contains(&small(&to)) {
            return Err(is_taken(&to));
        }
        if !names.insert(small(&to)) {
            return Err(is_twice(&to));
        }
        left.insert(small(&from));
        moves.push((from, to));
    }
    Ok(moves)
}

/// Moves files into the folder, in this order, and then does `last`, which writes down what is there. A file of
/// the player is never replaced. When one step fails, those before it are taken back. It blocks.
pub(crate) fn put(moves: &[Move], folder: &Path, last: impl FnOnce() -> Result<()>) -> Result<()> {
    let take_back = |done: usize| {
        for (from, to) in moves[..done].iter().rev() {
            let _ = patiently(|| fs::rename(to, from));
        }
    };
    let places = moves.iter().filter_map(|(_, to)| to.parent());
    let places: HashSet<&Path> = places.chain([folder]).collect();
    for place in places {
        fs::create_dir_all(place).map_err(|error| not_put(place, &error))?;
    }
    for (done, (from, to)) in moves.iter().enumerate() {
        // Somebody may have put one there just now.
        let moved = match is_there(to) {
            true => Err(is_taken(to)),
            false => patiently(|| fs::rename(from, to)).map_err(|error| not_put(to, &error)),
        };
        if let Err(error) = moved {
            take_back(done);
            return Err(error);
        }
    }
    last().inspect_err(|_| take_back(moves.len()))
}

/// The name that a mod has once it is turned on.
fn turned_on(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if name.to_lowercase().ends_with(ENDING) {
        return file.to_owned();
    }
    let on = name.len().saturating_sub(OFF.len());
    file.with_file_name(name.get(..on).unwrap_or(&name))
}

/// The same for the player and for a file that is written.
pub(crate) fn name_when_on(file: &Path) -> String {
    let on = turned_on(file);
    on.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_taken(path: &Path) -> Error {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let message = fill("mods.file-taken", &[("file", &name)]);
    Error::new(ErrorCode::Storage, message, path.display().to_string())
}

fn is_twice(path: &Path) -> Error {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let message = fill("mods.file-twice", &[("file", &name)]);
    Error::new(ErrorCode::Storage, message, path.display().to_string())
}

pub(crate) fn not_put(path: &Path, error: &io::Error) -> Error {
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

    fn new(name: &str) -> Change {
        Change::New(name.to_owned())
    }

    fn change(changes: &[Change], aside: &Path, folder: &Path) -> Result<()> {
        put(&moves(changes, aside, folder)?, folder, || Ok(()))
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

        let on = Change::On(mods.join("lib.JAR.Disabled"));
        change(&[on, new("new.jar")], aside.path(), &mods).unwrap();

        assert_eq!(names(&mods), ["lib.JAR", "new.jar"]);
        assert_eq!(names(aside.path()), ["other.jar"]);
        // The first mod of an instance makes the folder.
        let first = root.path().join("game/mods");
        change(&[new("other.jar")], aside.path(), &first).unwrap();
        assert_eq!(names(&first), ["other.jar"]);
    }

    #[test]
    fn a_file_of_the_player_is_not_replaced_and_nothing_else_happens_then() {
        let mods = folder(&["mine.jar", "lib.jar.disabled"]);
        let aside = folder(&["new.jar"]);
        fs::write(aside.path().join("mine.jar"), "another one").unwrap();

        let on = Change::On(mods.path().join("lib.jar.disabled"));
        let all = [on, new("new.jar"), new("mine.jar")];
        let error = change(&all, aside.path(), mods.path()).unwrap_err();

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

        let on = Change::On(mods.path().join("lib.jar.disabled"));
        let all = [on, new("new.jar"), new("not-there.jar")];
        let error = change(&all, aside.path(), mods.path()).unwrap_err();

        assert_eq!(error.message, say("mods.not-put"));
        assert_eq!(names(mods.path()), ["lib.jar.disabled"]);
        assert_eq!(names(aside.path()), ["new.jar"]);
    }

    #[test]
    fn two_mods_with_one_file_name_are_refused_before_anything_moves() {
        let mods = folder(&["iris.jar.disabled"]);
        let on = Change::On(mods.path().join("iris.jar.disabled"));

        for twice in [[on, new("Iris.jar")], [new("a.jar"), new("A.jar")]] {
            let error = moves(&twice, Path::new("aside"), mods.path()).unwrap_err();
            let Change::New(name) = &twice[1] else {
                unreachable!()
            };
            assert_eq!(error.message, fill("mods.file-twice", &[("file", name)]));
        }
    }

    #[test]
    fn a_file_that_came_meanwhile_is_not_replaced_either() {
        let mods = folder(&["lib.jar.disabled"]);
        let aside = folder(&["iris.jar"]);
        let changes = [
            Change::On(mods.path().join("lib.jar.disabled")),
            new("iris.jar"),
        ];
        let moves = moves(&changes, aside.path(), mods.path()).unwrap();
        fs::write(mods.path().join("iris.jar"), "mine").unwrap();

        let error = put(&moves, mods.path(), || Ok(())).unwrap_err();

        let taken = fill("mods.file-taken", &[("file", "iris.jar")]);
        assert_eq!(error.message, taken);
        assert_eq!(names(mods.path()), ["iris.jar", "lib.jar.disabled"]);
        assert_eq!(fs::read(mods.path().join("iris.jar")).unwrap(), b"mine");
        assert_eq!(names(aside.path()), ["iris.jar"]);
    }

    const A_JAR: &str = "67de2ae6fd0ed4cce555da6d518ccca9";
}
