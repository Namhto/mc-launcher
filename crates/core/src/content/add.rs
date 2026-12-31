//! Adds a mod to an instance, with all that it needs. The files wait aside until every one of them has come
//! and is the right one, so an instance never has a half of them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::{Mutex, MutexGuard};

use super::about::About;
use super::change::{Changer, ModChange};
use super::folder::{self, Change, ModFile};
use super::left::LeftOut;
use super::lock::{Entry, Lock, Reason};
use super::mods::fits_of;
use super::plan::{self, ModPlan, Plan, Present, What, plan};
use super::{BuildFile, Fits, Kind, Source};
use crate::Outlet;
use crate::busy::InstanceWork;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::loader::{Loader, Played};
use crate::net::{Download, Net};
use crate::signs::on_one_line;
use crate::store::aside::{Aside, MODS};
use crate::store::on_the_disk;
use crate::task::Step;
use crate::text::{Text, fill, say};

/// What adding mods works with. It is a copy of its own, because the work goes on in the background.
#[derive(Clone)]
pub(crate) struct Adder {
    pub source: Arc<dyn Source>,
    pub net: Net,
    /// The data folder.
    pub root: PathBuf,
    pub out: Arc<Outlet>,
    /// Whoever has it changes mods. Two at a time would both bring the library that both need.
    pub turn: Arc<Mutex<()>>,
    pub changer: Arc<Changer>,
    pub left: Arc<LeftOut>,
}

/// How a mod comes into an instance.
#[derive(Clone, Default)]
pub(crate) struct Terms {
    /// The loader that an instance without one gets along with the mod.
    pub gets: Option<Loader>,
    /// Whether a file of a mod counts only when Modrinth has it as a build for the version of the game. Without this a file
    /// for another version still counts when it is the mod itself, or when no build fits that could take its place.
    pub only_fitting: bool,
}

/// What was found out about an instance and a mod for it.
pub(super) struct Look {
    pub plan: Plan,
    /// What the launcher has put there, with every file on or off as it is now.
    lock: Lock,
    places: Places,
    /// The files that are on and are turned off, because a build that fits takes their place, with their projects.
    pub give_way: Vec<(String, ModFile)>,
    /// Why the projects are there whose files are replaced, also those that are off. What takes their place is there for
    /// the same reason.
    reasons: BTreeMap<String, Reason>,
}

#[derive(Clone)]
pub(crate) struct Places {
    /// The folder of the instance, which has the lockfile.
    pub instance: PathBuf,
    pub mods: PathBuf,
}

impl Look {
    /// What comes in the place of a file that is turned off.
    pub fn replaced(&self) -> impl Iterator<Item = &plan::Step> {
        let goes = |project: &str| self.give_way.iter().any(|(one, _)| one == project);
        self.plan.steps.iter().filter(move |one| goes(&one.project))
    }
}

impl Adder {
    /// The name of a mod, for the title of the task.
    pub async fn name_of(&self, project: &str) -> Result<String> {
        let details = self.source.project(project).await?;
        let details =
            details.ok_or_else(|| Error::new(ErrorCode::Unavailable, say("mods.gone"), project))?;
        Ok(on_one_line(&details.project.name))
    }

    /// What comes with a mod, for the player to see before it begins.
    pub async fn plan(&self, id: &str, project: &str) -> Result<ModPlan> {
        let look = self.look(id, project, &Terms::default()).await?;
        let replaces = look.replaced();
        let replaces = replaces.map(|one| one.name.clone()).collect();
        Ok(ModPlan {
            replaces,
            ..look.plan.for_the_player()
        })
    }

    /// Does what has waited for the end of the game, unless it still runs.
    pub(crate) async fn do_what_waits(&self, id: &str) {
        let (changer, id) = (Arc::clone(&self.changer), id.to_owned());
        let settle = move |_: &Path| {
            changer.settle_for_a_task(&id);
            Ok(())
        };
        // What went wrong is in the log.
        let _ = on_the_disk(&self.root, settle).await;
    }

    /// Waits until nobody else changes mods.
    pub(crate) async fn turn(&self, id: &str, step: &Step) -> Result<MutexGuard<'_, ()>> {
        step.stage(say("mods.waiting"));
        let turn = async { Ok(self.turn.lock().await) };
        let turn = step.unless_stopped(turn).await?;
        step.stage(say("mods.looking"));
        self.do_what_waits(id).await;
        Ok(turn)
    }

    /// Adds the mod, as the work of a task. What it needs is looked up once more, because the instance may
    /// have changed since the player saw the plan. `despite` says that they know what may not work.
    pub async fn add(
        &self,
        id: &str,
        project: &str,
        terms: Terms,
        despite: bool,
        step: &Step,
    ) -> Result<Text> {
        let _turn = self.turn(id, step).await?;
        let done = self.add_now(id, project, terms, despite, step).await;
        // The game may have ended meanwhile.
        self.do_what_waits(id).await;
        done
    }

    async fn add_now(
        &self,
        id: &str,
        project: &str,
        mut terms: Terms,
        despite: bool,
        step: &Step,
    ) -> Result<Text> {
        // The player can have added one since.
        if self.has_loader(id).await? {
            terms.gets = None;
        }
        let look = self.look(id, project, &terms);
        let mut look = step.unless_stopped(look).await?;
        let (root, this_id, gets) = (self.root.clone(), id.to_owned(), terms.gets);
        let plan = &look.plan;
        if plan.is_nothing() {
            let is_new = is_wanted(&plan.wanted, &mut look.lock);
            let is_changed = keeps_what_came(&mut look.lock) || is_new;
            let lock = look.lock;
            on_the_disk(&look.places.instance, move |instance| {
                instance::with_loader(&root, &this_id, gets, |_| match is_changed {
                    true => lock.write(instance),
                    false => Ok(()),
                })
            })
            .await?;
            return Ok(say("mods.there"));
        }
        if !plan.problems.is_empty() && !despite {
            let detail = format!("{:?}", plan.problems);
            return Err(Error::new(
                ErrorCode::InvalidInput,
                say("mods.changed"),
                detail,
            ));
        }
        // Without a loader the game has none of them open.
        let runs = self.changer.busy.goes_on(id, InstanceWork::Game);
        if runs && gets.is_none() && !look.give_way.is_empty() {
            let detail = format!("the game of {id:?} runs");
            return Err(Error::new(
                ErrorCode::GameRunning,
                say("mods.gives-way"),
                detail,
            ));
        }
        let (files, others) = (names_of(plan), plan.others(|_| true));
        let given_way = look.give_way.iter().map(|(_, file)| file.name.clone());
        let given_way: Vec<String> = given_way.collect();
        let last = move |lock: Lock, folder: &Path| {
            instance::with_loader(&root, &this_id, gets, |_| lock.write(folder))
        };
        let brought = self.bring(look, last, step).await;
        brought.map_err(nothing_added)?;
        for file in given_way {
            let line = format!("{file:?} of {id:?} was for another version and is off now");
            self.out.log(LogLevel::Info, line);
        }
        let line = format!("{id:?} has these mods now: {files}");
        self.out.log(LogLevel::Info, line);
        Ok(match others.is_empty() {
            true => say("mods.added"),
            false => fill("mods.added-with", &[("names", &others.join(", "))]),
        })
    }

    /// Brings the files, and then does `last` with the lockfile and the folder of the instance.
    async fn bring(
        &self,
        look: Look,
        last: impl FnOnce(Lock, &Path) -> Result<()> + Send + 'static,
        step: &Step,
    ) -> Result<()> {
        let Look {
            plan,
            mut lock,
            places,
            give_way,
            reasons,
        } = look;
        let aside = Aside::new(&self.root, MODS);
        let (new, files) = changes_of(&plan.steps, aside.path())?;
        // Their names are free then.
        let off = give_way.iter().map(|(_, file)| {
            let name = folder::file_name(&file.name, false);
            Change::Move(file.path.clone(), places.mods.join(name))
        });
        let changes = off.chain(new).collect();
        record(plan.steps, &mut lock, &Reason::User);
        for (project, reason) in reasons {
            if let Some(entry) = lock.of_mut(Kind::Mod, &project) {
                entry.reason = reason;
            }
        }
        is_wanted(&plan.wanted, &mut lock);
        keeps_what_came(&mut lock);
        self.fetch(aside, changes, files, places, step, move |instance| {
            last(lock, instance)
        })
        .await
    }

    /// Fetches the files and makes the changes, and then does `last` with the folder of the instance.
    pub(super) async fn fetch(
        &self,
        aside: Aside,
        changes: Vec<Change>,
        files: Vec<Download>,
        places: Places,
        step: &Step,
        last: impl FnOnce(&Path) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let place = aside.path().to_owned();
        let come = async {
            // Before the download, so that nobody waits for what cannot come in.
            let moves = on_the_disk(&places.mods, move |folder| {
                folder::moves(&changes, &place, folder)
            })
            .await?;
            step.stage(say("mods.downloading"));
            self.net
                .download_all(files, step.transfer(), step.stop())
                .await?;
            match step.stop().is_cancelled() {
                true => Err(Error::cancelled()),
                false => Ok(moves),
            }
        };
        let come = come.await;
        on_the_disk(&places.instance, move |instance| {
            // It is removed here, also when nothing came.
            let _aside = aside;
            folder::put(&come?, &places.mods, || last(instance))
        })
        .await
    }

    /// Works out what to do.
    pub(super) async fn look(&self, id: &str, project: &str, terms: &Terms) -> Result<Look> {
        let fits = self.fits(id, terms.gets.as_ref()).await?;
        let (lock, places, mods) = self.see(id).await?;
        let hashes: Vec<String> = mods.iter().map(|file| file.sha512.clone()).collect();
        let builds = self.source.builds_of(&hashes).await?;
        // One that the source does not know is a file of the player's own.
        let known = mods.into_iter().filter_map(|file| {
            let entry = lock.mod_of(&file);
            let build = builds.get(&file.sha512).cloned();
            // One that is gone from the source gives way only where nothing else counts.
            let is_fitting = build
                .as_ref()
                .map_or(!terms.only_fitting, |build| fits.has_game(build));
            // The lockfile alone is not enough to turn a file on: the instance can come from somebody else.
            let locked = entry.filter(|_| file.is_on).map(Entry::as_build);
            let present = Present {
                build: build.or(locked)?,
                name: entry.map(|entry| entry.name.clone()),
                is_on: lock.will_be_on(&file),
                file: file.path.clone(),
                is_new: false,
            };
            Some((file, present, is_fitting))
        });
        let (mut present, mut give_way) = (Vec::new(), Vec::new());
        for (file, one, is_fitting) in known {
            let is_wanted = !terms.only_fitting && one.build.project == project;
            match is_fitting || is_wanted {
                true => present.push(one),
                false => give_way.push((file, one)),
            }
        }
        let work = |present| plan(Arc::clone(&self.source), &fits, project, present);
        let mut plan = work(present.clone()).await?;
        loop {
            // Those that nothing comes for stay. They may not go with the mod, and can need other builds, so that the
            // next plan brings less.
            let goes = |project: &str| match terms.only_fitting {
                true => plan.is_about(project),
                false => plan.comes_with(project),
            };
            let (own, others): (Vec<_>, Vec<_>) = give_way
                .into_iter()
                .partition(|(_, one)| goes(&one.build.project));
            give_way = own;
            if others.is_empty() {
                break;
            }
            present.extend(others.into_iter().map(|(_, one)| one));
            plan = work(present.clone()).await?;
        }
        let reasons = give_way.iter().map(|(_, one)| {
            // The entry can be that of another file, when this one has given way before. Without one, whoever put it
            // there by hand wanted it.
            let mut entries = lock.mods();
            let entry = entries.find(|entry| entry.project == one.build.project);
            let reason = entry.map(|entry| entry.reason.clone());
            (one.build.project.clone(), reason.unwrap_or(Reason::User))
        });
        let reasons = reasons.collect();
        let give_way = give_way.into_iter().filter(|(file, _)| file.is_on);
        let give_way = give_way.map(|(file, one)| (one.build.project, file));
        Ok(Look {
            plan,
            lock,
            places,
            give_way: give_way.collect(),
            reasons,
        })
    }

    /// What a mod for an instance has to fit. One without a mod loader `gets` this one.
    pub(crate) async fn fits(&self, id: &str, gets: Option<&Loader>) -> Result<Fits> {
        let played = self.played(id).await?;
        let loader = played.loader.or_else(|| gets.cloned());
        fits_of(&Played { loader, ..played })
    }

    async fn played(&self, id: &str) -> Result<Played> {
        let id = id.to_owned();
        let one = on_the_disk(&self.root, move |root| instance::one(root, &id));
        Ok(one.await?.played())
    }

    pub(super) async fn has_loader(&self, id: &str) -> Result<bool> {
        Ok(self.played(id).await?.loader.is_some())
    }

    /// The projects of the mods that are there, on or off.
    pub async fn there(&self, id: &str) -> Result<Vec<String>> {
        let (lock, _, mods) = self.see(id).await?;
        let (known, others): (Vec<_>, Vec<_>) = mods
            .iter()
            .filter(|file| lock.waits_for(file) != Some(ModChange::Remove))
            .map(|file| (lock.mod_of(file), file))
            .partition(|(entry, _)| entry.is_some());
        let known = known.into_iter().filter_map(|(entry, _)| entry);
        let mut projects: BTreeSet<String> = known.map(|entry| entry.project.clone()).collect();
        let hashes: Vec<String> = others.iter().map(|(_, file)| file.sha512.clone()).collect();
        match self.source.builds_of(&hashes).await {
            Ok(mut builds) => {
                let builds = hashes.iter().filter_map(|sha512| builds.remove(sha512));
                projects.extend(builds.map(|build| build.project));
            }
            // The others are right all the same.
            Err(error) => {
                let line = format!("nobody says which files in the mods of {id:?} are: {error}");
                self.out.log(LogLevel::Warning, line);
            }
        }
        Ok(projects.into_iter().collect())
    }

    /// Brings back every mod of the lockfile whose file is not there, as the work of a task: the same files, by
    /// their hashes, on or off as they were. All of them come, or none.
    pub async fn restore(&self, id: &str, step: &Step) -> Result<Text> {
        let _turn = self.turn(id, step).await?;
        let done = self.restore_now(id, step).await;
        // As above.
        self.do_what_waits(id).await;
        done
    }

    async fn restore_now(&self, id: &str, step: &Step) -> Result<Text> {
        let instance = instance::folder_of(&self.root, id)?;
        let lock = on_the_disk(&instance, Lock::read).await?;
        let (_, places, there) = step.unless_stopped(self.see(id)).await?;
        let is_missing = |entry: &&Entry| {
            let name = entry.file_name().to_lowercase();
            // The player may have given it another name, or put another file in its place.
            let is_it =
                |file: &ModFile| file.sha512 == entry.sha512 || file.name.to_lowercase() == name;
            !there.iter().any(is_it)
        };
        let missing: Vec<&Entry> = lock.mods().filter(is_missing).collect();
        if missing.is_empty() {
            return Ok(say("mods.all-there"));
        }
        let brought = async {
            let hashes: Vec<String> = missing.iter().map(|entry| entry.sha512.clone()).collect();
            let builds = step.unless_stopped(self.source.builds_of(&hashes)).await?;
            let gone = missing
                .iter()
                .filter(|one| !builds.contains_key(&one.sha512));
            let gone: Vec<&str> = gone.map(|entry| entry.name.as_str()).collect();
            if !gone.is_empty() {
                let message = fill("mods.gone-some", &[("names", &gone.join(", "))]);
                return Err(Error::new(ErrorCode::Unavailable, message, id));
            }
            let aside = Aside::new(&self.root, MODS);
            let (mut changes, mut files) = (Vec::new(), Vec::new());
            for entry in missing {
                let name = folder::file_name(entry.file_name(), entry.enabled);
                let file = BuildFile {
                    name: name.clone(),
                    ..builds[&entry.sha512].file.clone()
                };
                files.push(file.into_folder(aside.path())?);
                changes.push(Change::New(name));
            }
            self.fetch(aside, changes, files, places, step, |_| Ok(()))
                .await
        };
        brought.await.map_err(nothing_added)?;
        Ok(say("mods.restored"))
    }

    /// Looks at the mods of an instance, and at what the launcher has put there.
    pub(crate) async fn see(&self, id: &str) -> Result<(Lock, Places, Vec<ModFile>)> {
        let places = Places {
            instance: instance::folder_of(&self.root, id)?,
            mods: instance::mods_of(&self.root, id)?,
        };
        let folder = places.mods.clone();
        let (lock, damage, mods, unread) = on_the_disk(&places.instance, move |instance| {
            let (mut lock, damage) = match Lock::read(instance) {
                Ok(lock) => (lock, None),
                // The files are there all the same, and are known by their hashes.
                Err(error) if error.code == ErrorCode::DamagedFile => {
                    (Lock::default(), Some(error))
                }
                Err(error) => return Err(error),
            };
            let (mods, unread) = folder::mods_in(&folder);
            lock.are_as(&mods);
            Ok((lock, damage, mods, unread))
        })
        .await?;
        if let Some(error) = damage {
            self.out.log(LogLevel::Warning, error.to_string());
        }
        for file in unread {
            let line = format!("the mod {} cannot be read", file.display());
            self.out.log(LogLevel::Warning, line);
        }
        Ok((lock, places, mods))
    }
}

/// What the files say about themselves, by their paths. One that says nothing that can be read is left out.
pub(super) async fn what_they_say(
    places: &Places,
    files: &[ModFile],
) -> Result<HashMap<PathBuf, About>> {
    let files: Vec<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
    on_the_disk(&places.mods, move |_| {
        let read = files.into_iter().filter_map(|file| {
            let about = About::read(&file)?;
            Some((file, about))
        });
        Ok(read.collect())
    })
    .await
}

/// What the player reads for a mod.
pub(super) fn name_of(file: &ModFile, lock: &Lock, says: &HashMap<PathBuf, About>) -> String {
    if let Some(entry) = lock.mod_of(file) {
        return entry.name.clone();
    }
    let name = says.get(&file.path).and_then(About::name);
    // The name of a file is not cut, because its end says what it is.
    name.unwrap_or_else(|| on_one_line(&file.name))
}

/// Writes down that the player wants a mod, which may have come as a library before. Says whether that is new.
fn is_wanted(project: &str, lock: &mut Lock) -> bool {
    match lock.of_mut(Kind::Mod, project) {
        Some(entry) if entry.reason != Reason::User => {
            entry.reason = Reason::User;
            true
        }
        _ => false,
    }
}

/// The files that these steps fetch into a folder, and what then happens to the mods.
pub(super) fn changes_of(
    steps: &[plan::Step],
    aside: &Path,
) -> Result<(Vec<Change>, Vec<Download>)> {
    let (mut changes, mut files) = (Vec::new(), Vec::new());
    for one in steps {
        changes.push(match &one.what {
            What::Fetch(build) => {
                files.push(build.file.into_folder(aside)?);
                Change::New(build.file.name.clone())
            }
            // It is on until the game ends, and only what waits for that is taken back.
            What::TurnOn(file, _) if folder::is_on(file) => continue,
            What::TurnOn(file, _) => Change::On(file.clone()),
        });
    }
    Ok((changes, files))
}

/// Writes down what a plan puts into the instance, and why. A mod that the player took away by hand and that
/// comes back because another one needs it is a library from then on. `wanted` is the reason of those that no mod needs.
pub(super) fn record(steps: Vec<plan::Step>, lock: &mut Lock, wanted: &Reason) {
    for one in steps {
        match one.what {
            What::Fetch(build) => {
                let reason = one
                    .by
                    .map_or_else(|| wanted.clone(), |id| Reason::Dependency { id });
                let entry = Entry::of_mod(&build, &one.name, &build.file.name, reason);
                lock.put(entry);
            }
            What::TurnOn(file, build) => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                lock.waiting.retain(|one| one.file != name);
                let entry = lock.of_mut(Kind::Mod, &one.project);
                match entry.filter(|entry| entry.sha512 == build.file.sha512) {
                    Some(entry) => entry.enabled = true,
                    // Whoever put it there by hand wanted it.
                    None => {
                        let name = folder::name_when_on(&file);
                        lock.put(Entry::of_mod(&build, &one.name, &name, Reason::User));
                    }
                }
            }
        }
    }
}

/// From now on going back from the last update leaves what came with it, because the mod that the player asks
/// for or turns on may need it. It says whether that is new.
pub(super) fn keeps_what_came(lock: &mut Lock) -> bool {
    let Some(last) = &mut lock.last_update else {
        return false;
    };
    let is_new = !last.brought.is_empty() || !last.turned_on.is_empty();
    last.brought.clear();
    last.turned_on.clear();
    if last.mods.is_empty() && last.removed.is_empty() {
        // There is nothing left to go back to.
        lock.last_update = None;
    }
    is_new
}

/// The files of a plan, for the log.
fn names_of(plan: &Plan) -> String {
    let files = plan.steps.iter().map(|one| match &one.what {
        What::Fetch(build) => build.file.name.clone(),
        What::TurnOn(file, _) => format!("{} (turned on)", folder::name_when_on(file)),
    });
    files.collect::<Vec<_>>().join(", ")
}

fn nothing_added(error: Error) -> Error {
    match error.code {
        ErrorCode::Cancelled => error,
        _ => error.with_state(say("mods.nothing-added")),
    }
}

#[cfg(test)]
pub(crate) mod tests;
