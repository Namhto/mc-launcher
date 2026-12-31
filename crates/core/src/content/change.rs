//! Turns the mods of an instance off and on, and removes them. A game that runs has its mods open, so what the
//! player changes meanwhile waits in the lockfile until the game has ended. The same with resource packs is in
//! `packs/change.rs`.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use specta::Type;

use super::about::About;
use super::add::{Adder, keeps_what_came, name_of, what_they_say};
use super::faults::{is_there, lacking_without};
use super::folder::{self, Change, ModFile};
use super::lock::{Entry, Lock, Reason, Waiting};
use super::resolve::projects_needed;
use super::{Build, Kind};
use crate::Outlet;
use crate::busy::{Busy, InstanceWork};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance::{self, Recycler};
use crate::signs::on_one_line;
use crate::store::on_the_disk;
use crate::text::{fill, say};

/// What the player does with a mod or a resource pack that is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ModChange {
    /// The file of a mod gets the name back that the loader looks for.
    TurnOn,
    /// The file of a mod gets a name that the loader passes over.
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
    /// The names of the other mods of which nobody can say all that they need.
    pub unknown: Vec<String>,
    /// The names of the other mods that need it at the next start. It is empty when another file of it stays.
    pub needed_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Library {
    /// The name of its file.
    pub file: String,
    pub name: String,
}

/// Whoever changes the mods and the resource packs that are there.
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
        let _turn = self.turn_after_the_look();
        let held = self.busy.begin(id, InstanceWork::Change);
        let _held = held.map_err(|in_the_way| in_the_way.is_in_the_way(id))?;
        let instance = instance::folder_of(&self.root, id)?;
        let mods = instance::mods_of(&self.root, id)?;
        let mut lock = self.lock_of(&instance)?;
        let before = lock.clone();
        let found = found(&mods, files, change)?;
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
            let (mut left, _) = folder::mods_in(&mods);
            for (done, file) in found.iter().enumerate() {
                if let Err(error) = self.remove(&mut left, &mut lock, file) {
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

    /// Writes files into the lockfile that the player has put into the mods, by their names as they are now, and gives
    /// what is in it then, also when another look has just done it. Nothing when it has none of them, as while
    /// somebody works with the mods. It blocks.
    pub fn join(
        &self,
        id: &str,
        new: &[(String, Build)],
        names: &HashMap<String, String>,
    ) -> Result<Option<Lock>> {
        let _turn = self.turn_after_the_look();
        let Ok(_held) = self.busy.begin(id, InstanceWork::Change) else {
            return Ok(None);
        };
        let instance = instance::folder_of(&self.root, id)?;
        let mods = instance::mods_of(&self.root, id)?;
        let mut lock = self.lock_of(&instance)?;
        let before = lock.clone();
        let (there, _) = folder::mods_in(&mods);
        let is_it = |file: &&ModFile, (name, build): &(String, Build)| {
            file.name_now() == *name && file.sha512 == build.file.sha512
        };
        let mut found: Vec<(&ModFile, &Build)> = new
            .iter()
            .filter_map(|one| Some((there.iter().find(|file| is_it(file, one))?, &one.1)))
            .collect();
        // Of two builds of the same mod, the game reads the one that is on.
        found.sort_by_key(|(file, _)| !file.is_on);
        for (file, build) in &found {
            let Some(name) = names.get(&build.project) else {
                continue;
            };
            let entry = lock.mods().find(|entry| entry.project == build.project);
            let is_there = |entry: &Entry| there.iter().any(|one| one.sha512 == entry.sha512);
            if lock.mod_of(file).is_some() || entry.is_some_and(is_there) {
                continue;
            }
            // It took the place of a build that is gone, which was there for the same reason.
            let reason = entry.map_or(Reason::User, |entry| entry.reason.clone());
            let mut entry = Entry::of_mod(build, &on_one_line(name), &file.name, reason);
            entry.enabled = file.is_on;
            lock.put(entry);
        }
        if lock == before {
            let is_in = found.iter().any(|(file, _)| lock.mod_of(file).is_some());
            return Ok(is_in.then_some(lock));
        }
        lock.are_as(&there);
        lock.write(&instance)?;
        let line = format!("the lockfile of {id:?} has files now that the player has put there");
        self.out.log(LogLevel::Info, line);
        Ok(Some(lock))
    }

    /// Lets a mod be updated again whose version the player had chosen. It blocks.
    pub fn let_update(&self, id: &str, project: &str) -> Result<()> {
        let _turn = self.turn_after_the_look();
        let held = self.busy.begin(id, InstanceWork::Change);
        let _held = held.map_err(|in_the_way| in_the_way.is_in_the_way(id))?;
        let instance = instance::folder_of(&self.root, id)?;
        let mut lock = self.lock_of(&instance)?;
        match lock.of_mut(Kind::Mod, project) {
            Some(entry) if entry.pinned => entry.pinned = false,
            _ => return Ok(()),
        }
        self.out.log(
            LogLevel::Info,
            format!("{project} in {id:?} can be updated again"),
        );
        lock.write(&instance)
    }

    /// Does what has waited, unless the game runs, or somebody works with the mods and does it then. It blocks.
    pub fn settle(&self, id: &str) {
        self.settle_unless(
            id,
            &[InstanceWork::Game, InstanceWork::Mods, InstanceWork::Copy],
        );
    }

    /// The same for a task that works with the mods, before it looks at them or after its work. It blocks.
    pub fn settle_for_a_task(&self, id: &str) {
        self.settle_unless(id, &[InstanceWork::Game]);
    }

    /// The same once an instance has been copied, unless something else goes on now that reads its mods. It
    /// blocks.
    pub fn settle_after_a_copy(&self, id: &str) {
        let _turn = self.turn_after_the_look();
        let Ok(_held) = self.busy.begin(id, InstanceWork::Change) else {
            return;
        };
        if !self.busy.goes_on(id, InstanceWork::Game) {
            self.make_what_waits(id);
            self.make_what_waits_for_packs(id);
        }
    }

    /// Waits for whoever changes mods now. A copy that has begun does that before it reads them. It blocks.
    pub fn let_finish(&self) {
        drop(self.turn());
    }

    /// Does what has waited, for a game that has ended and still counts as running. Nothing can begin to wait
    /// as long as the caller keeps the answer. It blocks.
    pub fn settle_after_the_game(&self, id: &str) -> MutexGuard<'_, ()> {
        let turn = self.turn();
        let is_read = [InstanceWork::Mods, InstanceWork::Copy];
        if !is_read.iter().any(|work| self.busy.goes_on(id, *work)) {
            self.make_what_waits(id);
        }
        self.make_what_waits_for_packs(id);
        turn
    }

    fn settle_unless(&self, id: &str, works: &[InstanceWork]) {
        let _turn = self.turn();
        if !works.iter().any(|work| self.busy.goes_on(id, *work)) {
            self.make_what_waits(id);
        }
        // Work with the mods leaves the packs alone.
        if !self.busy.goes_on(id, InstanceWork::Game) {
            self.make_what_waits_for_packs(id);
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
            return self.remove(&mut folder::mods_in(mods).0, lock, file);
        }
        let mut changed = lock.clone();
        let moves = turned(mods, &mut changed, std::slice::from_ref(file), change)?;
        folder::put(&moves, mods, || Ok(()))?;
        *lock = changed;
        Ok(())
    }

    /// `left` are the mods that are there.
    fn remove(&self, left: &mut Vec<ModFile>, lock: &mut Lock, file: &ModFile) -> Result<()> {
        (self.recycle)(&file.path).map_err(|error| {
            let message = fill("mods.not-removed", &[("file", &file.name_now())]);
            let detail = format!("{}: {error}", file.path.display());
            Error::new(ErrorCode::Storage, message, detail)
        })?;
        let line = format!("{} is in the recycle bin", file.path.display());
        self.out.log(LogLevel::Info, line);
        left.retain(|other| other.path != file.path);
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
    pub(super) fn lock_of(&self, instance: &Path) -> Result<Lock> {
        match Lock::read(instance) {
            Err(error) if error.code == ErrorCode::DamagedFile => {
                self.out.log(LogLevel::Warning, error.to_string());
                Ok(Lock::default())
            }
            read => read,
        }
    }

    /// For what a player begins. At the start of the launcher the look for games that still run takes turns as well, so
    /// it has to be done before: whoever had the turn and waited for the look would wait for ever.
    pub(super) fn turn_after_the_look(&self) -> MutexGuard<'_, ()> {
        self.busy.knows_the_games();
        self.turn()
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Adder {
    /// What goes with a mod, for the player to decide. Only the source knows.
    pub async fn removal(&self, id: &str, file: &str) -> Result<ModRemoval> {
        let (lock, places, files) = self.see(id).await?;
        let says = what_they_say(&places, &files).await?;
        let stays = |one: &&ModFile| {
            let is_leaving = lock.waits_for(one) == Some(ModChange::Remove);
            one.name_now() != file && !is_leaving
        };
        let others: Vec<&ModFile> = files.iter().filter(stays).collect();
        let Some(this) = files.iter().find(|one| one.name_now() == file) else {
            return Ok(ModRemoval::default());
        };
        let hashes: Vec<String> = files.iter().map(|one| one.sha512.clone()).collect();
        let known = self.source.builds_of(&hashes).await?;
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
                name: name_of(one, &lock, &says),
            })
            .collect();
        libraries.sort_by_cached_key(|one| one.name.to_lowercase());
        let is_unknown = |one: &&&ModFile| {
            let build = known.get(&one.sha512);
            build.is_none_or(|build| {
                projects_needed(build, known.values()).any(|project| project.is_none())
            })
        };
        let mut unknown: Vec<String> = others
            .iter()
            .filter(is_unknown)
            .map(|one| name_of(one, &lock, &says))
            .collect();
        unknown.sort_by_cached_key(|name| name.to_lowercase());
        // What the loader will miss, by the files themselves.
        let there: Vec<_> = files
            .iter()
            .map(|one| (one.path.clone(), lock.will_be_on(one)))
            .collect();
        let mut rest = there.clone();
        rest.retain(|(path, _)| *path != this.path);
        let (this_id, gone) = (id.to_owned(), this.path.clone());
        let lacking = on_the_disk(&self.root, move |root| {
            let instance = instance::one(root, &this_id)?;
            Ok(lacking_without(&gone, there, &instance))
        });
        let lacking = lacking.await?;
        // And what the source says of them. The loader does not load a mod for servers.
        let project = project_of(this, &known);
        let ids = says.get(&this.path).map(About::ids).unwrap_or_default();
        let is_the_same = |one: &ModFile| {
            let own = says.get(&one.path).map(About::ids).unwrap_or_default();
            let is_it = own.first().is_some_and(|id| ids.contains(id));
            is_it || project.is_some() && project_of(one, &known) == project
        };
        let asks_for_it = |one: &ModFile| {
            let projects = known.get(&one.sha512).into_iter();
            let mut projects = projects.flat_map(|build| projects_needed(build, known.values()));
            let is_loaded = !says.get(&one.path).is_some_and(About::is_for_a_server);
            is_loaded && projects.any(|needed| needed.is_some() && needed.as_ref() == project)
        };
        let on = || others.iter().filter(|one| lock.will_be_on(one));
        // Another file of the same mod does what this one did, and one that is off is missed already.
        let mut is_missed = lock.will_be_on(this) && !on().any(|one| is_the_same(one));
        let lacks = |one: &ModFile| lacking.contains(&one.name_now());
        // Nor is it missed when it is packed into one that stays, or when another stands for it.
        if is_missed
            && on().any(|one| !lacks(one) && asks_for_it(one))
            && let Some(own) = ids.first().cloned()
        {
            let this_id = id.to_owned();
            let is_there = on_the_disk(&self.root, move |root| {
                Ok(is_there(&own, rest, &instance::one(root, &this_id)?))
            });
            is_missed = !is_there.await?;
        }
        let needing = on().filter(|one| lacks(one) || is_missed && asks_for_it(one));
        let mut needed_by: Vec<String> = needing.map(|one| name_of(one, &lock, &says)).collect();
        needed_by.sort_by_cached_key(|name| name.to_lowercase());
        Ok(ModRemoval {
            libraries,
            unknown,
            needed_by,
        })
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
    let mut next = these.to_vec();
    while let Some(file) = next.pop() {
        let Some(build) = known.get(&file.sha512) else {
            continue;
        };
        for project in projects_needed(build, known.values()).flatten() {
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
    if is_on && !moves.is_empty() {
        keeps_what_came(lock);
    }
    folder::moves(&moves, mods, mods)
}

/// The mods that the player means. One that is gone needs no removal, so that what could not go with it can be
/// removed after it.
fn found(mods: &Path, files: &[String], change: ModChange) -> Result<Vec<ModFile>> {
    let mut found = Vec::new();
    let mut gone = Ok(());
    for name in files {
        match there(mods, name) {
            Ok(file) => found.push(file),
            Err(error) if change == ModChange::Remove && error.code == ErrorCode::InvalidInput => {
                gone = Err(error);
            }
            Err(error) => return Err(error),
        }
    }
    match found.is_empty() {
        true => gone.map(|()| found),
        false => Ok(found),
    }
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
