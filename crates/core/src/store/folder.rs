//! The data folder and its lock.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use super::json::replace;
use crate::error::{Error, ErrorCode, Result};

/// The folders that exist from the first run on. The files beside them, and what is inside, come
/// with whatever writes them. The whole layout is in docs/knowledge/data-model.md.
const LAYOUT: [&str; 9] = [
    "shared/versions",
    "shared/libraries",
    "shared/assets/indexes",
    "shared/assets/objects",
    "shared/java",
    "cache",
    crate::log::FOLDER,
    "presets",
    "instances",
];

/// Locked for as long as a launcher uses the folder. The system lets go of the lock when the
/// process ends, however it ends, so it never has to be cleaned up.
const LOCK: &str = "launcher.lock";

/// The process that holds the lock. It has a file of its own, because on Windows nobody else can
/// read a locked file.
const HOLDER: &str = "launcher.pid";

/// The data folder, open for this process alone.
#[derive(Debug)]
pub struct DataFolder {
    root: PathBuf,
    _lock: File,
}

impl DataFolder {
    /// Takes the folder for this process and creates what is missing in it. Fails with
    /// `AlreadyRunning` when another launcher uses it.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "MC Launcher needs the full path of its data folder.",
                format!("{} is not absolute", root.display()),
            ));
        }
        fs::create_dir_all(&root).map_err(|error| unusable(&root, &root, error))?;

        let path = root.join(LOCK);
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| unusable(&root, &path, error))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(Error::new(
                    ErrorCode::AlreadyRunning,
                    "MC Launcher is already running.",
                    format!("{} is locked", path.display()),
                ));
            }
            Err(TryLockError::Error(error)) => return Err(unusable(&root, &path, error)),
        }
        let holder = root.join(HOLDER);
        replace(&holder, std::process::id().to_string().as_bytes())
            .map_err(|error| unusable(&root, &holder, error))?;

        for folder in LAYOUT {
            let path = root.join(folder);
            fs::create_dir_all(&path).map_err(|error| unusable(&root, &path, error))?;
        }
        Ok(Self { root, _lock: lock })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The process that uses the folder, as far as it has said so. Until a launcher that has just
    /// taken the folder writes its number, this is the one before it, or `None` in a new folder. The
    /// system may have given that number to another program, so check whose it is.
    pub fn holder(root: &Path) -> Option<u32> {
        fs::read_to_string(root.join(HOLDER)).ok()?.parse().ok()
    }
}

/// The one message that names a path, by decision of the user: the folder is hidden, and nobody can
/// check a folder without knowing where it is.
fn unusable(root: &Path, path: &Path, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::Storage,
        format!(
            "MC Launcher cannot use its data folder. Check that the disk is not full and that you \
             may write to this folder:\n\n{}",
            root.display()
        ),
        format!("{}: {reason}", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_run_creates_the_layout() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("new/data é");

        let folder = DataFolder::open(&root).unwrap();

        assert_eq!(folder.root(), root);
        // Written out, so that a folder missing from `LAYOUT` is noticed.
        for path in [
            "shared/versions",
            "shared/libraries",
            "shared/assets/indexes",
            "shared/assets/objects",
            "shared/java",
            "cache",
            "logs",
            "presets",
            "instances",
        ] {
            assert!(root.join(path).is_dir(), "{path}");
        }
    }

    #[test]
    fn a_later_run_keeps_what_is_there() {
        let temp = tempfile::tempdir().unwrap();
        drop(DataFolder::open(temp.path()).unwrap());
        let world = temp.path().join("instances/one.txt");
        fs::write(&world, "mine").unwrap();
        fs::remove_dir_all(temp.path().join("shared")).unwrap();

        let _folder = DataFolder::open(temp.path()).unwrap();

        assert_eq!(fs::read_to_string(world).unwrap(), "mine");
        assert!(temp.path().join("shared/assets/objects").is_dir());
    }

    #[test]
    fn only_one_at_a_time_has_the_folder_and_the_others_learn_who() {
        let temp = tempfile::tempdir().unwrap();
        let first = DataFolder::open(temp.path()).unwrap();

        let error = DataFolder::open(temp.path()).unwrap_err();

        assert_eq!(error.code, ErrorCode::AlreadyRunning);
        assert_eq!(DataFolder::holder(temp.path()), Some(std::process::id()));

        drop(first);
        assert!(DataFolder::open(temp.path()).is_ok());
    }

    #[test]
    fn nobody_holds_a_folder_that_is_new() {
        let temp = tempfile::tempdir().unwrap();

        assert_eq!(DataFolder::holder(temp.path()), None);
    }

    #[test]
    fn a_path_that_cannot_be_a_folder_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        fs::write(&file, "").unwrap();

        let error = DataFolder::open(&file).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
    }

    #[test]
    fn a_relative_path_is_refused_and_nothing_is_created() {
        let error = DataFolder::open("relative/folder").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(!Path::new("relative").exists());
    }

    #[test]
    fn a_process_number_that_cannot_be_written_is_a_problem_of_the_folder() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join(HOLDER).join("inside")).unwrap();

        let error = DataFolder::open(temp.path()).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert!(error.message.contains("data folder"), "{}", error.message);
        assert!(
            error.message.ends_with(temp.path().to_str().unwrap()),
            "{}",
            error.message
        );
    }
}
