//! Backups that nobody has to think of. A game changes some worlds for good when it opens them: those that another
//! version saved, and all of them when a mod is gone that has added something to them. So they get a backup just before the
//! game starts, whatever the player has changed and wherever. Which world they open then is for them to say, in the game.

use std::path::Path;

use super::backup::{BackupReason, Places, Progress};
use super::{LEVEL, LEVEL_BEFORE, Opener, folders, level, shown};
use crate::error::{Error, ErrorCode, Result};
use crate::net::sha512_of;
use crate::text::fill;

/// A world that the next start of the game can change for good, and that has no backup as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AtRisk {
    pub folder: String,
    pub reason: BackupReason,
}

impl Places {
    /// The worlds that need a backup before the game starts. It blocks.
    pub fn at_risk(&self, opener: &Opener, are_mods_gone: bool) -> Result<Vec<AtRisk>> {
        let reason_for = |path: &Path| {
            let (level, done) = level::read(&path.join(LEVEL));
            let is_of_another = done.is_ok() && opener.compare(&level).is_some();
            match is_of_another {
                true => Some(BackupReason::BeforeOtherVersion),
                false => are_mods_gone.then_some(BackupReason::BeforeModsGone),
            }
        };
        let found = folders(&self.saves);
        let mut found: Vec<_> = found
            .filter_map(|(path, folder)| Some((reason_for(&path)?, path, folder)))
            .collect();
        if found.is_empty() {
            return Ok(Vec::new());
        }
        found.sort_by(|(.., one), (.., other)| one.cmp(other));
        let states = self.states()?;
        let is_kept = |path: &Path, folder: &str| {
            let state = state_of(path);
            state.is_some() && states.iter().any(|(of, one)| of == folder && *one == state)
        };
        found.retain(|(_, path, folder)| !is_kept(path, folder));
        Ok(found
            .into_iter()
            .map(|(reason, _, folder)| AtRisk { folder, reason })
            .collect())
    }

    /// Gives each of these worlds its backup, and removes the oldest ones that are more than `most`. The answer is whether a
    /// link to another folder was left out of one. The backups that were made stay when a later one fails. It blocks.
    pub fn back_up_all(
        &self,
        worlds: &[AtRisk],
        most: Option<u8>,
        progress: &Progress,
    ) -> Result<bool> {
        let mut has_links = false;
        let share = |at: usize| (at * 99 / worlds.len().max(1)) as u8;
        for (at, AtRisk { folder, reason }) in worlds.iter().enumerate() {
            let part = (share(at), share(at + 1));
            let made = self.pack(folder, *reason, part, progress);
            let made = made.map_err(|error| match error.code {
                ErrorCode::Cancelled => error,
                // Nobody has named a world, so the player has to hear which one it is.
                _ => Error {
                    message: fill(
                        "launch.worlds.not-made",
                        &[("world", &shown(folder)), ("said", &error.message)],
                    ),
                    ..error
                },
            })?;
            has_links |= made.links > 0;
            self.keep(&made, most, None);
        }
        Ok(has_links)
    }
}

/// What tells the state of a world from every other one: the game writes this file anew whenever it saves the world.
pub(super) fn state_of(world: &Path) -> Option<String> {
    let files = [LEVEL, LEVEL_BEFORE].into_iter();
    let mut states = files.filter_map(|name| sha512_of(&world.join(name)).ok());
    states.next()
}

#[cfg(test)]
mod tests;
