//! Turns the resource packs of an instance on and off, puts them in their order, and removes them. The game keeps
//! which are on in its own file, and writes that when it ends. So what the player changes while it runs waits in the
//! lockfile, as with mods. A shader pack is only removed here, and Iris can have it open for as long as the game runs.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::options::{move_pack, packs_on, turn_off, turn_on};
use super::{PackKind, in_folder, is_pack, not_read, stamp_of};
use crate::busy::{Held, InstanceWork};
use crate::content::change::{Changer, ModChange};
use crate::content::lock::{Entry, Lock, WaitingPack};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::text::{Text, fill, say};

impl Changer {
    /// Turns a pack on or off or removes it, by the name of its file, or writes that down while the game runs. One that
    /// is turned on wins over the others, as in the game. It blocks.
    pub fn change_pack(
        &self,
        id: &str,
        kind: PackKind,
        file: &str,
        change: ModChange,
    ) -> Result<()> {
        let is_resource = kind.is_resource();
        // Iris knows which one it uses, and nothing here tells it yet.
        if !is_resource && matches!(change, ModChange::TurnOn | ModChange::TurnOff) {
            return Ok(());
        }
        let _turn = self.turn_after_the_look();
        let _held = self.hold_packs(id, kind)?;
        let instance = instance::folder_of(&self.root, id)?;
        let path = self.pack_of(id, kind, file)?;
        let line = format!(
            "{change:?} for the {} pack {file:?} of {id:?}",
            kind.pick("resource", "shader")
        );
        self.out.log(LogLevel::Info, line);
        let waits = self.busy.goes_on(id, InstanceWork::Game);
        let is_on = match waits && is_resource {
            true => packs_on(&instance::game_of(&self.root, id)?)?.contains(&file.to_owned()),
            false => false,
        };
        let one = match waits && is_another(change, is_on) {
            true => Some(waiting(&path, kind, file, change)?),
            false => None,
        };
        Lock::change_packs(&instance, |lock| {
            lock.waiting_packs.retain(|one| !one.is(kind, file));
            lock.waiting_packs.extend(one);
        })?;
        match waits {
            true => Ok(()),
            false => self.make_pack(id, kind, &path, file, change),
        }
    }

    /// Lets a pack that is on change places with the one above it or below it. It blocks.
    pub fn move_pack(&self, id: &str, file: &str, is_up: bool) -> Result<()> {
        let _turn = self.turn_after_the_look();
        let _held = self.hold_packs(id, PackKind::Resource)?;
        if self.busy.goes_on(id, InstanceWork::Game) {
            return Err(InstanceWork::Game.is_in_the_way(id));
        }
        let kind = PackKind::Resource;
        let folder = instance::packs_of(&self.root, id, kind)?;
        let game = instance::game_of(&self.root, id)?;
        // A name in the file of the game can be anything, also the address of another computer. So nobody looks for it.
        let packs = in_folder(&folder, kind).map_err(|error| not_read(&folder, kind, &error))?;
        let packs: HashSet<String> = packs.into_iter().map(|(name, _)| name).collect();
        move_pack(&game, file, is_up, |name| packs.contains(name))
    }

    /// Turns on resource packs that have just come, and gives back what the player reads about them. While the game starts or
    /// runs they wait for its end. It blocks.
    pub fn turn_on_new(&self, id: &str, files: &[String], said: Text) -> Text {
        // Where the player chooses the pack in the game, there is no list to put them in.
        let one = instance::one(&self.root, id);
        let is_in_game = one.is_ok_and(|instance| instance.pack_in_game);
        if files.is_empty() || is_in_game {
            return said;
        }
        let _turn = self.turn_after_the_look();
        let works = [InstanceWork::Launch, InstanceWork::Game];
        let waits = works.iter().any(|work| self.busy.goes_on(id, *work));
        let turned = if waits {
            self.let_wait(id, files)
        } else {
            instance::game_of(&self.root, id).and_then(|game| turn_on(&game, files))
        };
        // They are there all the same.
        turned.map_or_else(
            |error| {
                let line = format!("the new resource packs of {id:?} stay off: {error}");
                self.out.log(LogLevel::Warning, line);
                fill("packs.added-but-off", &[("said", &said)])
            },
            |()| said.clone(),
        )
    }

    fn let_wait(&self, id: &str, files: &[String]) -> Result<()> {
        let kind = PackKind::Resource;
        let folder = instance::packs_of(&self.root, id, kind)?;
        // The one that is done last wins.
        let new = files.iter().rev();
        let new = new.map(|file| waiting(&folder.join(file), kind, file, ModChange::TurnOn));
        let new = new.collect::<Result<Vec<WaitingPack>>>()?;
        Lock::change_packs(&instance::folder_of(&self.root, id)?, |lock| {
            let is_new = |one: &WaitingPack| files.iter().any(|file| one.is(kind, file));
            lock.waiting_packs.retain(|one| !is_new(one));
            lock.waiting_packs.extend(new);
        })
    }

    /// Does what has waited for the end of the game, before somebody changes the packs of an instance. It blocks.
    pub fn settle_packs(&self, id: &str) {
        let _turn = self.turn_after_the_look();
        if !self.busy.goes_on(id, InstanceWork::Game) {
            self.make_what_waits_for_packs(id);
        }
    }

    /// The same for whoever has the turn. What cannot be done goes on waiting, and stops nobody.
    pub(in crate::content) fn make_what_waits_for_packs(&self, id: &str) {
        // A copy reads the folder, and does this at its end.
        if self.busy.goes_on(id, InstanceWork::Copy) {
            return;
        }
        if let Err(error) = self.try_what_waits_for_packs(id) {
            let line = format!("what waits for the packs of {id:?} cannot be done: {error}");
            self.out.log(LogLevel::Warning, line);
        }
    }

    fn try_what_waits_for_packs(&self, id: &str) -> Result<()> {
        let instance = instance::folder_of(&self.root, id)?;
        let waiting = self.lock_of(&instance)?.waiting_packs;
        if waiting.is_empty() {
            return Ok(());
        }
        let mut left = Vec::new();
        for one in waiting {
            let path = instance::packs_of(&self.root, id, one.kind)?.join(&one.file);
            // The player has seen to it meanwhile. Another file with this name is not the one that they meant.
            if !is_pack(&path, &one.file, one.kind) || stamp_of(&path) != one.stamp {
                continue;
            }
            if let Err(error) = self.make_pack(id, one.kind, &path, &one.file, one.change) {
                let line = format!("{:?} of {id:?} goes on waiting: {error}", one.file);
                self.out.log(LogLevel::Warning, line);
                left.push(one);
            }
        }
        Lock::change_packs(&instance, |lock| lock.waiting_packs = left)
    }

    fn make_pack(
        &self,
        id: &str,
        kind: PackKind,
        path: &Path,
        file: &str,
        change: ModChange,
    ) -> Result<()> {
        let files = [file.to_owned()];
        match (change, kind) {
            (ModChange::Remove, _) => self.remove_pack(id, kind, path, file),
            (ModChange::Keep, _) | (_, PackKind::Shader) => Ok(()),
            (ModChange::TurnOn, _) => turn_on(&instance::game_of(&self.root, id)?, &files),
            (ModChange::TurnOff, _) => turn_off(&instance::game_of(&self.root, id)?, &files),
        }
    }

    fn remove_pack(&self, id: &str, kind: PackKind, path: &Path, file: &str) -> Result<()> {
        let game = instance::game_of(&self.root, id)?;
        (self.recycle)(path).map_err(|error| {
            let message = fill("packs.not-removed", &[("file", file)]);
            let detail = format!("{}: {error}", path.display());
            Error::new(ErrorCode::Storage, message, detail)
        })?;
        let line = format!("{} is in the recycle bin", path.display());
        self.out.log(LogLevel::Info, line);
        // The pack is gone, and the game itself forgets one that it does not find, as Iris does.
        if kind.is_resource()
            && let Err(error) = turn_off(&game, &[file.to_owned()])
        {
            let line = format!("the game of {id:?} still has {file:?} in its list: {error}");
            self.out.log(LogLevel::Warning, line);
        }
        Lock::change_packs(&instance::folder_of(&self.root, id)?, |lock| {
            let is_it = |one: &Entry| one.kind == kind.content() && one.file_name() == file;
            lock.content.retain(|one| !is_it(one));
        })
    }

    /// Where a pack of an instance is.
    fn pack_of(&self, id: &str, kind: PackKind, file: &str) -> Result<PathBuf> {
        let folder = instance::packs_of(&self.root, id, kind)?;
        // The name comes from outside, so it is one of those that are there.
        let packs = in_folder(&folder, kind).map_err(|error| not_read(&folder, kind, &error))?;
        let mut packs = packs.into_iter();
        let one = packs.find(|(name, _)| name == file);
        one.map(|(_, path)| path).ok_or_else(|| {
            let message = kind.pick(
                fill("packs.file-gone", &[("file", file)]),
                fill("shaders.file-gone", &[("file", file)]),
            );
            Error::new(ErrorCode::InvalidInput, message, file)
        })
    }

    fn hold_packs(&self, id: &str, kind: PackKind) -> Result<Held> {
        let held = self.busy.begin(id, kind.changing());
        held.map_err(|in_the_way| in_the_way.is_in_the_way(id))
    }
}

/// What stands in the lockfile until the game has ended.
fn waiting(path: &Path, kind: PackKind, file: &str, change: ModChange) -> Result<WaitingPack> {
    WaitingPack::of(kind, file, stamp_of(path), change).ok_or_else(|| {
        let detail = path.display().to_string();
        Error::new(ErrorCode::GameRunning, say("mods.cannot-wait"), detail)
    })
}

/// Whether a change makes a pack another one than it is.
fn is_another(change: ModChange, is_on: bool) -> bool {
    match change {
        ModChange::TurnOn => !is_on,
        ModChange::TurnOff => is_on,
        ModChange::Remove => true,
        ModChange::Keep => false,
    }
}

#[cfg(test)]
mod tests;
