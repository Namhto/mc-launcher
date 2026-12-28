//! Turns the mods of an instance off and on, and removes them. A game that runs has its mods open, so what the
//! player changes meanwhile waits in the lockfile until the game has ended.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use specta::Type;

use super::add::Adder;
use super::folder::{self, Change, ModFile};
use super::lock::{Lock, Reason, Waiting};
use super::plan::projects_needed;
use super::{Build, Kind};
use crate::Outlet;
use crate::busy::{Busy, InstanceWork};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance::{self, Recycler};
use crate::text::{fill, say};

/// What the player does with a mod that is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ModChange {
    /// Its file gets the name back that the loader looks for.
    TurnOn,
    /// Its file gets a name that the loader passes over.
    TurnOff,
    /// Its file goes into the recycle bin.
    Remove,
    /// What waits for the end of the game is not done.
    Keep,
}

/// What the player decides about when they remove a mod.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModRemoval {
    /// The mods that came along with others, and that nothing needs without this one.
    pub libraries: Vec<Library>,
    /// The names of the mods that the source does not know. Nobody knows whether they need one of these.
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Library {
    /// The name of its file.
    pub file: String,
    pub name: String,
}

/// Whoever changes the files of mods that are there.
pub(crate) struct Changer {
    /// The data folder.
    pub root: PathBuf,
    pub out: Arc<Outlet>,
    pub busy: Busy,
    pub recycle: Arc<Recycler>,
    /// Whoever has it changes them. What waits is done at the end of a game, and nothing may begin to wait
    /// between the two.
    pub turn: Mutex<()>,
}

impl Changer {
    /// Makes a change to these files of an instance, or writes it down while its game runs. It blocks.
    pub fn change(&self, id: &str, files: &[String], change: ModChange) -> Result<()> {
        let _turn = self.turn();
        let held = self.busy.begin(id, InstanceWork::Change);
        let _held = held.map_err(|in_the_way| in_the_way.is_in_the_way(id))?;
        let instance = instance::folder_of(&self.root, id)?;
        let mods = instance::mods_of(&self.root, id)?;
        let mut lock = self.lock_of(&instance)?;
        let before = lock.clone();
        let found: Result<Vec<ModFile>> = files.iter().map(|name| there(&mods, name)).collect();
        let found = found?;
        lock.waiting.retain(|one| !files.contains(&one.file));
        let is_new = |lock: &Lock| *lock != before;
        let line = format!("{change:?} for {files:?} in the mods of {id:?}");
        self.out.log(LogLevel::Info, line);
        if self.busy.goes_on(id, InstanceWork::Game) {
            for file in found.iter().filter(|file| changes(file, change)) {
                let one = Waiting::of(file, change);
                lock.waiting.push(one.ok_or_else(|| cannot_wait(file))?);
            }
        } else if change == ModChange::Remove {
            for (done, file) in found.iter().enumerate() {
                if let Err(error) = self.remove(&mods, &mut lock, file) {
                    if done > 0 {
                        lock.write(&instance)?;
                    }
                    return Err(error);
                }
            }
        } else {
            let moves = turned(&mods, &mut lock, &found, change)?;
            return folder::put(&moves, &mods, || match is_new(&lock) {
                true => lock.write(&instance),
                false => Ok(()),
            });
        }
        match is_new(&lock) {
            true => lock.write(&instance),
            false => Ok(()),
        }
    }

    /// Does what has waited, unless the game runs or a task works with the mods, which does it itself. It
    /// blocks.
    pub fn settle(&self, id: &str) {
        self.settle_unless(id, &[InstanceWork::Game, InstanceWork::Mods]);
    }

    /// The same for a task that works with the mods, before it looks at them or after its work. It blocks.
    pub fn settle_for_a_task(&self, id: &str) {
        self.settle_unless(id, &[InstanceWork::Game]);
    }

    /// Does what has waited, for a game that has ended and still counts as running. Nothing can begin to wait
    /// as long as the caller keeps the answer. It blocks.
    pub fn settle_after_the_game(&self, id: &str) -> MutexGuard<'_, ()> {
        let turn = self.turn();
        if !self.busy.goes_on(id, InstanceWork::Mods) {
            self.make_what_waits(id);
        }
        turn
    }

    fn settle_unless(&self, id: &str, works: &[InstanceWork]) {
        let _turn = self.turn();
        if !works.iter().any(|work| self.busy.goes_on(id, *work)) {
            self.make_what_waits(id);
        }
    }

    /// What cannot be done goes on waiting, and stops nobody.
    fn make_what_waits(&self, id: &str) {
        if let Err(error) = self.try_what_waits(id) {
            let line = format!("what waits for the mods of {id:?} cannot be done: {error}");
            self.out.log(LogLevel::Warning, line);
        }
    }

    fn try_what_waits(&self, id: &str) -> Result<()> {
        let instance = instance::folder_of(&self.root, id)?;
        let mut lock = self.lock_of(&instance)?;
        if lock.waiting.is_empty() {
            return Ok(());
        }
        let mods = instance::mods_of(&self.root, id)?;
        for one in std::mem::take(&mut lock.waiting) {
            let done = match folder::one(&mods, &one.file) {
                Ok(Some(file)) if file.sha512 == one.sha512 => {
                    self.make(&mods, &mut lock, &file, one.change)
                }
                // The player has seen to it meanwhile.
                Ok(_) => Ok(()),
                Err(error) => Err(folder::not_put(&mods.join(&one.file), &error)),
            };
            if let Err(error) = done {
                let line = format!("{:?} of {id:?} goes on waiting: {error}", one.file);
                self.out.log(LogLevel::Warning, line);
                lock.waiting.push(one);
            }
        }
        lock.write(&instance)
    }

    fn make(&self, mods: &Path, lock: &mut Lock, file: &ModFile, change: ModChange) -> Result<()> {
        if change == ModChange::Remove {
            return self.remove(mods, lock, file);
        }
        let mut changed = lock.clone();
        let moves = turned(mods, &mut changed, std::slice::from_ref(file), change)?;
        folder::put(&moves, mods, || Ok(()))?;
        *lock = changed;
        Ok(())
    }

    fn remove(&self, mods: &Path, lock: &mut Lock, file: &ModFile) -> Result<()> {
        (self.recycle)(&file.path).map_err(|error| {
            let message = fill("mods.not-removed", &[("file", &file.name_now())]);
            let detail = format!("{}: {error}", file.path.display());
            Error::new(ErrorCode::Storage, message, detail)
        })?;
        let line = format!("{} is in the recycle bin", file.path.display());
        self.out.log(LogLevel::Info, line);
        let (left, _) = folder::mods_in(mods);
        // Else the mod would come back with the others that are missing.
        lock.content.retain(|one| {
            let is_it = one.sha512 == file.sha512
                || one.file_name().to_lowercase() == file.name.to_lowercase();
            let is_there = || left.iter().any(|other| other.sha512 == one.sha512);
            one.kind != Kind::Mod || !is_it || is_there()
        });
        Ok(())
    }

    /// The lockfile. A damaged one is put aside when it is written.
    fn lock_of(&self, instance: &Path) -> Result<Lock> {
        match Lock::read(instance) {
            Err(error) if error.code == ErrorCode::DamagedFile => {
                self.out.log(LogLevel::Warning, error.to_string());
                Ok(Lock::default())
            }
            read => read,
        }
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Adder {
    /// What goes with a mod, for the player to decide. Without an answer from the source nothing does.
    pub async fn removal(&self, id: &str, file: &str) -> Result<ModRemoval> {
        let (lock, _, files) = self.see(id).await?;
        let stays = |one: &&ModFile| {
            let is_leaving = lock.waits_for(one) == Some(ModChange::Remove);
            one.name_now() != file && !is_leaving
        };
        let others: Vec<&ModFile> = files.iter().filter(stays).collect();
        let Some(this) = files.iter().find(|one| one.name_now() == file) else {
            return Ok(ModRemoval::default());
        };
        let hashes: Vec<String> = files.iter().map(|one| one.sha512.clone()).collect();
        let known = match self.source.builds_of(&hashes).await {
            Ok(known) => known,
            Err(error) => {
                let line = format!("nobody says what the mods of {id:?} need: {error}");
                self.out.log(LogLevel::Warning, line);
                return Ok(ModRemoval::default());
            }
        };
        let came_along = |one: &ModFile| {
            let entry = lock.mod_of(one);
            entry.is_some_and(|entry| matches!(entry.reason, Reason::Dependency { .. }))
        };
        let below = needed_by(&[this], &others, &known);
        let is_below = |one: &ModFile| {
            came_along(one) && project_of(one, &known).is_some_and(|id| below.contains(id))
        };
        let (libraries, roots): (Vec<&ModFile>, Vec<&ModFile>) =
            others.iter().partition(|one| is_below(one));
        let needed = needed_by(&roots, &others, &known);
        let is_free =
            |one: &&&ModFile| project_of(one, &known).is_some_and(|id| !needed.contains(id));
        let mut libraries: Vec<Library> = libraries
            .iter()
            .filter(is_free)
            .map(|one| Library {
                file: one.name_now(),
                name: lock
                    .mod_of(one)
                    .map_or_else(|| one.name.clone(), |entry| entry.name.clone()),
            })
            .collect();
        libraries.sort_by_cached_key(|one| one.name.to_lowercase());
        let is_unknown = |one: &&&ModFile| !known.contains_key(&one.sha512);
        let mut unknown: Vec<String> = others
            .iter()
            .filter(is_unknown)
            .map(|one| one.name.clone())
            .collect();
        unknown.sort_by_cached_key(|name| name.to_lowercase());
        Ok(ModRemoval { libraries, unknown })
    }
}

fn project_of<'a>(file: &ModFile, known: &'a HashMap<String, Build>) -> Option<&'a String> {
    known.get(&file.sha512).map(|build| &build.project)
}

/// The projects that these mods need, and what those need in turn, as far as they are among `all`. One that is
/// off counts as well, because the player can turn it on again.
fn needed_by(
    these: &[&ModFile],
    all: &[&ModFile],
    known: &HashMap<String, Build>,
) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut next: VecDeque<&ModFile> = these.iter().copied().collect();
    while let Some(file) = next.pop_front() {
        let Some(build) = known.get(&file.sha512) else {
            continue;
        };
        for project in projects_needed(build) {
            let is_it = |one: &&&ModFile| project_of(one, known) == Some(&project);
            next.extend(
                all.iter()
                    .filter(is_it)
                    .filter(|_| !found.contains(&project)),
            );
            found.insert(project);
        }
    }
    found
}

/// Whether a change does anything to a file as it is.
fn changes(file: &ModFile, change: ModChange) -> bool {
    match change {
        ModChange::TurnOn => !file.is_on,
        ModChange::TurnOff => file.is_on,
        ModChange::Remove => true,
        ModChange::Keep => false,
    }
}

/// The moves that turn these mods on or off. The lockfile says so already.
fn turned(
    mods: &Path,
    lock: &mut Lock,
    files: &[ModFile],
    change: ModChange,
) -> Result<Vec<folder::Move>> {
    let is_on = change == ModChange::TurnOn;
    let mut moves = Vec::new();
    for file in files.iter().filter(|file| changes(file, change)) {
        let to = mods.join(folder::file_name(&file.name, is_on));
        moves.push(Change::Move(file.path.clone(), to.clone()));
        lock.is_as(&ModFile {
            path: to,
            is_on,
            ..file.clone()
        });
    }
    folder::moves(&moves, mods, mods)
}

/// The mod that the player means.
fn there(mods: &Path, name: &str) -> Result<ModFile> {
    match folder::one(mods, name) {
        Ok(Some(file)) => Ok(file),
        Ok(None) => {
            let message = fill("mods.file-gone", &[("file", name)]);
            Err(Error::new(ErrorCode::InvalidInput, message, name))
        }
        Err(error) => Err(folder::not_put(&mods.join(name), &error)),
    }
}

fn cannot_wait(file: &ModFile) -> Error {
    let detail = file.path.display().to_string();
    Error::new(ErrorCode::GameRunning, say("mods.cannot-wait"), detail)
}

#[cfg(test)]
mod tests;
