//! Which game runs. The launcher can be closed while a game goes on, so the process is written down beside
//! the instance, and whoever starts the launcher again finds the game there.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::error::Result;
use crate::store::{self, Document};

/// In the folder of the instance.
pub(crate) const FILE: &str = "running.json";

/// The process of a game. Windows gives the number of a process that has ended to another one, so the time
/// of its start belongs to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Running {
    pub process: u32,
    /// In seconds since 1970, as the system says it.
    pub started: u64,
}

impl Document for Running {
    const SCHEMA: u32 = 1;
}

impl Running {
    /// The process with this number as it is now. There is none when it has ended.
    pub fn look(process: u32) -> Option<Self> {
        on(process, |found| Self {
            process,
            started: found.start_time(),
        })
    }

    /// The game of the instance in this folder, when it runs. A record that cannot be read says nothing.
    pub fn of(folder: &Path) -> Option<Self> {
        let kept: Self = store::read(&folder.join(FILE)).ok().flatten()?;
        (Self::look(kept.process) == Some(kept)).then_some(kept)
    }

    /// The number of the process that was written down last in this folder, whether it runs or not.
    pub fn last(folder: &Path) -> Option<u32> {
        let kept: Self = store::read(&folder.join(FILE)).ok().flatten()?;
        Some(kept.process)
    }

    /// Writes it down for the instance in this folder.
    pub fn keep(&self, folder: &Path) -> Result<()> {
        store::write(&folder.join(FILE), self)
    }

    /// Ends the process and every one that came from it, and says whether that worked. One whose own parent
    /// has ended already is not known to have come from it, and goes on. It blocks.
    pub fn end(&self) -> bool {
        let Ok(mut system) = System::new() else {
            return false;
        };
        let nothing_more = ProcessRefreshKind::nothing();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, nothing_more);
        let first = system.process(Pid::from_u32(self.process));
        let Some(first) = first.filter(|process| process.start_time() == self.started) else {
            // It has ended by itself.
            return true;
        };
        let known = |process: &Process| Known {
            number: process.pid(),
            parent: process.parent(),
            started: process.start_time(),
        };
        let all: Vec<_> = system.processes().values().map(known).collect();
        let came_from_it = tree(known(first), &all);
        // The first one goes first, so that it starts nothing more.
        let is_ended = first.kill();
        for one in came_from_it {
            if let Some(process) = system.process(one.number) {
                process.kill();
            }
        }
        is_ended
    }
}

/// What the system says of a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Known {
    number: Pid,
    parent: Option<Pid>,
    started: u64,
}

/// Every process that came from the first one, without it.
fn tree(first: Known, all: &[Known]) -> Vec<Known> {
    let mut tree = vec![first];
    let mut at = 0;
    while let Some(parent) = tree.get(at).copied() {
        // The number of a parent that has ended can belong to another process, which is younger.
        let came_from_it = |one: &&Known| {
            one.parent == Some(parent.number)
                && one.started >= parent.started
                && !tree.iter().any(|known| known.number == one.number)
        };
        let found: Vec<_> = all.iter().filter(came_from_it).copied().collect();
        tree.extend(found);
        at += 1;
    }
    tree.split_off(1)
}

fn on<T>(process: u32, look: impl FnOnce(&Process) -> T) -> Option<T> {
    let process = Pid::from_u32(process);
    let mut system = System::new().ok()?;
    let nothing_more = ProcessRefreshKind::nothing();
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[process]), true, nothing_more);
    system.process(process).map(look)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::id;

    use super::*;

    #[test]
    fn a_game_runs_while_its_process_is_the_one_that_was_written_down() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        assert_eq!(Running::of(folder), None);

        let this = Running::look(id()).unwrap();
        this.keep(folder).unwrap();
        assert_eq!(Running::of(folder), Some(this));

        // Another process has the number now.
        let before = Running {
            started: this.started - 1,
            ..this
        };
        before.keep(folder).unwrap();
        assert_eq!(Running::of(folder), None);

        fs::write(folder.join(FILE), "{").unwrap();
        assert_eq!(Running::of(folder), None);
    }

    #[test]
    fn a_process_that_is_older_than_its_parent_did_not_come_from_it() {
        let one = |number: u32, parent: u32, started| Known {
            number: Pid::from_u32(number),
            parent: Some(Pid::from_u32(parent)),
            started,
        };
        let game = one(8, 4, 100);
        let child = one(12, 8, 100);
        let of_the_child = one(16, 12, 130);
        // Its parent has ended, and the game got the number.
        let older = one(20, 8, 99);
        let of_the_older = one(24, 20, 140);
        let another = one(28, 4, 120);
        let all = [another, of_the_older, of_the_child, older, child, game];

        assert_eq!(tree(game, &all), [child, of_the_child]);
    }

    /// The number belongs to another process by now.
    #[test]
    fn a_game_that_has_ended_ends_nobody_else() {
        let temp = tempfile::tempdir().unwrap();
        let program = temp.path().join("stand-in-java.exe");
        fs::write(&program, mc_launcher_test_server::STAND_IN_JAVA).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut another = std::process::Command::new(&program)
            .arg("wait")
            .current_dir(temp.path())
            .spawn()
            .unwrap();
        let now = Running::look(another.id()).unwrap();
        let before = Running {
            started: now.started - 1,
            ..now
        };

        assert!(before.end());

        assert_eq!(another.try_wait().unwrap(), None);
        assert!(now.end());
        another.wait().unwrap();
    }

    #[test]
    fn a_process_that_has_ended_is_none() {
        // No process of Windows has an odd number, and none of the others so large a one.
        assert_eq!(Running::look(0x7fff_fffd), None);
    }
}
