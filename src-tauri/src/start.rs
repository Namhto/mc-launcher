//! What happens before the window opens: finding the data folder, and making way for a launcher that
//! is already running.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use mc_launcher_core::error::{Error, ErrorCode, Result};
use mc_launcher_core::store::DataFolder;

/// Names another data folder. The end-to-end tests use it to stay away from the player's own.
pub const DATA_FOLDER_VARIABLE: &str = "MC_LAUNCHER_DATA";

/// How long a launcher that runs already gets to open its window, or to end.
pub const PATIENCE: Duration = Duration::from_secs(10);

pub enum Start {
    /// This is the only launcher.
    First(DataFolder),
    /// Another one runs, and its window is in front now.
    Second,
}

/// The data folder of this user. It is on this computer only, not in a part of the profile that
/// Windows or a cloud service copies to other computers.
pub fn data_folder(given: Option<OsString>, identifier: &str) -> Result<PathBuf> {
    if let Some(given) = given.filter(|given| !given.is_empty()) {
        return Ok(given.into());
    }
    let local = dirs::data_local_dir().ok_or_else(|| {
        Error::new(
            ErrorCode::Storage,
            "MC Launcher cannot find the folder for its data. Restart the computer, then try again.",
            "the system names no local data folder for this user",
        )
    })?;
    // Not inside the folder with the bare identifier: the web view keeps its files there, and the
    // uninstaller removes all of it when the player ticks "Delete the application data".
    Ok(local.join(format!("{identifier}-data")))
}

/// Opens the data folder. When another launcher has it, asks `bring_to_front` to show the window of
/// that process, again and again until it says it did, because the other one may just be starting.
/// It may also just be ending, and then this one takes over.
pub fn start(
    root: &Path,
    patience: Duration,
    bring_to_front: impl Fn(u32) -> bool,
) -> Result<Start> {
    let began = Instant::now();
    loop {
        match DataFolder::open(root) {
            Ok(folder) => return Ok(Start::First(folder)),
            Err(error) if error.code == ErrorCode::AlreadyRunning => {
                if DataFolder::holder(root).is_some_and(&bring_to_front) {
                    return Ok(Start::Second);
                }
                if began.elapsed() >= patience {
                    return Err(Error::new(
                        error.code,
                        "MC Launcher is already running, but its window does not open. End it in \
                         the Task Manager or restart the computer, then try again.",
                        error.detail,
                    ));
                }
                sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const SHORT: Duration = Duration::from_millis(150);

    #[test]
    fn the_data_folder_is_the_given_one_or_that_of_the_user() {
        let usual = data_folder(None, "some.app").unwrap();

        assert!(usual.is_absolute());
        assert!(usual.ends_with("some.app-data"));
        assert_eq!(data_folder(Some("".into()), "some.app").unwrap(), usual);
        assert_eq!(
            data_folder(Some("D:/games".into()), "some.app").unwrap(),
            Path::new("D:/games")
        );
    }

    #[test]
    fn the_first_launcher_gets_the_folder() {
        let temp = tempfile::tempdir().unwrap();

        let started = start(temp.path(), SHORT, |_| panic!("there is no other")).unwrap();

        assert!(matches!(started, Start::First(folder) if folder.root() == temp.path()));
    }

    #[test]
    fn the_second_one_shows_the_window_of_the_first_as_soon_as_there_is_one() {
        let temp = tempfile::tempdir().unwrap();
        let _first = DataFolder::open(temp.path()).unwrap();
        let tries = Cell::new(0);

        let started = start(temp.path(), Duration::from_secs(5), |process| {
            assert_eq!(process, std::process::id());
            tries.set(tries.get() + 1);
            tries.get() == 3
        });

        assert!(matches!(started, Ok(Start::Second)));
        assert_eq!(tries.get(), 3);
    }

    #[test]
    fn the_second_one_takes_over_when_the_first_ends_meanwhile() {
        let temp = tempfile::tempdir().unwrap();
        let first = Cell::new(Some(DataFolder::open(temp.path()).unwrap()));

        let started = start(temp.path(), Duration::from_secs(5), |_| {
            drop(first.take());
            false
        });

        assert!(matches!(started, Ok(Start::First(_))));
    }

    #[test]
    fn a_launcher_that_never_shows_a_window_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let _first = DataFolder::open(temp.path()).unwrap();

        let error = start(temp.path(), SHORT, |_| false).err().unwrap();

        assert_eq!(error.code, ErrorCode::AlreadyRunning);
        assert!(error.message.contains("Task Manager"), "{}", error.message);
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_reported_at_once() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        std::fs::write(&file, "").unwrap();

        let error = start(&file, PATIENCE, |_| panic!("there is no other"))
            .err()
            .unwrap();

        assert_eq!(error.code, ErrorCode::Storage);
    }
}
