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
    process: u32,
    /// In seconds since 1970, as the system says it.
    started: u64,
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

    /// Writes it down for the instance in this folder.
    #[allow(dead_code, reason = "story E6-3 uses it")]
    pub fn keep(&self, folder: &Path) -> Result<()> {
        store::write(&folder.join(FILE), self)
    }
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
    fn a_process_that_has_ended_is_none() {
        // No process of Windows has an odd number, and none of the others so large a one.
        assert_eq!(Running::look(0x7fff_fffd), None);
    }
}
