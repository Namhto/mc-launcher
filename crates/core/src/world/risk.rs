//! Backups that nobody has to think of. A game changes some worlds for good when it opens them: those that another
//! version saved, and all of them when a mod is gone that has added something to them. So they get a backup just before the
//! game starts, whatever the player has changed and wherever. Which world they open then is for them to say, in the game.

use std::fs;
use std::path::Path;

use super::backup::{BackupReason, Places, Progress};
use super::{LEVEL, LEVEL_BEFORE, Opener, folders, level, name_of};
use crate::content::packs::add::some_of;
use crate::error::{Error, ErrorCode, Result};
use crate::net::sha512_of;
use crate::text::fill;

/// Of how many more worlds without a backup the log has the reason. An instance can have thousands of worlds.
const IN_THE_LOG: usize = 10;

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
            let levels = [LEVEL, LEVEL_BEFORE].into_iter();
            let mut levels = levels.map(|name| level::read(&path.join(name)));
            // The game offers the one before when the other is of no use.
            let level = levels.find_map(|(level, done)| done.ok().map(|()| level));
            match level.is_some_and(|level| opener.compare(&level).is_some()) {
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
    /// link to another folder was left out of one. One that gets none keeps no other from its own, because the player can want to
    /// play without it. It blocks.
    pub fn back_up_all(
        &self,
        worlds: &[AtRisk],
        most: Option<u8>,
        progress: &Progress,
    ) -> Result<bool> {
        let (mut has_links, mut failed) = (false, Vec::new());
        let share = |at: usize| (at * 99 / worlds.len().max(1)) as u8;
        for (at, AtRisk { folder, reason }) in worlds.iter().enumerate() {
            let part = (share(at), share(at + 1));
            match self.pack(folder, *reason, part, progress) {
                Ok(made) => {
                    has_links |= made.links > 0;
                    self.keep(&made, most, None);
                }
                Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
                Err(error) => failed.push((folder, error)),
            }
        }
        let name = |folder: &String| name_of(&self.saves.join(folder), folder);
        let mut failed = failed.into_iter();
        let Some((folder, error)) = failed.next() else {
            return Ok(has_links);
        };
        let others: Vec<_> = failed.collect();
        let mut detail = error.detail.clone();
        for (folder, error) in others.iter().take(IN_THE_LOG) {
            detail.push_str(&format!("; {folder:?}: {}", error.detail));
        }
        let others: Vec<String> = others.iter().map(|(folder, _)| name(folder)).collect();
        // Nobody has named a world, so the player has to hear which ones they are.
        let (world, said) = (name(folder), &error.message);
        let message = match &others[..] {
            [] => fill(
                "launch.worlds.not-made",
                &[("world", &world), ("said", said)],
            ),
            others => fill(
                "launch.worlds.several-not-made",
                &[
                    ("world", &world),
                    ("said", said),
                    ("names", &some_of(others)),
                ],
            ),
        };
        Err(Error {
            message,
            detail,
            ..error
        })
    }
}

/// What tells the state of a world from every other one: the game writes this file anew whenever it saves the world. One that
/// is larger than any game writes has none, because nobody waits for that.
pub(super) fn state_of(world: &Path) -> Option<String> {
    let files = [LEVEL, LEVEL_BEFORE].into_iter();
    let files = files.map(|name| world.join(name));
    let mut small =
        files.filter(|file| fs::metadata(file).is_ok_and(|it| it.len() <= level::LARGEST));
    small.find_map(|file| sha512_of(&file).ok())
}

#[cfg(test)]
mod tests;
