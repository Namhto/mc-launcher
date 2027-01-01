//! The mods of an instance as its tab shows them, and newer builds for them. The files that they replace are kept
//! until the next update, so the player can go back.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use specta::Type;

use super::about::{About, seen, shown};
use super::add::{Adder, Places, changes_of, name_of, record, turned_off, what_they_say};
use super::change::ModChange;
use super::folder::{self, Change, ModFile};
use super::lock::{Entry, FromPreset, GaveWay, KEPT, Lock, Reason, Update, Updated, is_mod_name};
use super::plan::{self, Called, Plan, Present, What, plan};
use super::resolve;
use super::{Build, BuildFile, Fits, Kind, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance::{self, InstanceChange};
use crate::loader::Loader;
use crate::net::sha512_of;
use crate::store::aside::{Aside, MODS};
use crate::store::{on_the_disk, patiently};
use crate::task::Step;
use crate::text::{Text, fill, say};

/// The mods in the folder of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InstanceMods {
    /// By their names.
    pub mods: Vec<InstanceMod>,
    /// What the player can go back from.
    pub last_update: Option<LastUpdate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InstanceMod {
    /// The name of its file.
    pub file: String,
    /// The same for the player to read, without the signs that nobody can see.
    pub shown_file: String,
    pub sha512: String,
    /// Without a project it is what the file says, or the name of the file.
    pub name: String,
    /// The ID of its project. The launcher knows it for the mods that are in the lockfile.
    pub project: Option<String>,
    pub is_on: bool,
    /// The name of its file while it is on. It stays when the mod is turned off or on.
    pub base: String,
    /// The player has chosen its version, so no update takes its place.
    pub is_pinned: bool,
    /// What is done with it once the game has ended.
    pub waiting: Option<ModChange>,
    /// What it does, as its file says it on one line. It can be empty.
    pub description: String,
    /// What the player reads for its version. It can be empty.
    pub version: String,
    /// How finished its build is, when somebody has said so.
    pub stage: Option<Stage>,
    /// Why it is there, as far as somebody knows.
    pub why: Option<WhyThere>,
    /// What its file says it is.
    pub says: ModSays,
    /// It is off, and another file of the same mod is on, with another content.
    pub is_replaced: bool,
}

/// Why a mod is in an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum WhyThere {
    /// The player has chosen it, or put it there.
    Player,
    /// The mod with this name needs it, and is there as well.
    Needed(String),
}

/// What the file of a mod says about itself. Anybody can have written it, and either can be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct ModSays {
    /// The ID by which other mods know it.
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LastUpdate {
    /// The names of the mods that got another build.
    pub names: Vec<String>,
    /// The player has chosen that build, which can be an older one.
    pub is_chosen: bool,
    /// The name of the preset that was applied, when it was no update.
    pub preset: Option<String>,
    /// In seconds since 1970.
    pub at: i64,
}

/// What the source says about the mods of an instance that are in its lockfile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ModUpdates {
    /// The projects with a newer build.
    pub newer: Vec<String>,
    /// Those of them whose newer build did not go together with the other mods when the player tried.
    pub left: Vec<String>,
    /// The SHA-512 of the files that the source knows as the project of the lockfile. A strange lockfile can call
    /// two files the same project, so the project alone does not say it.
    pub known: Vec<String>,
    /// The SHA-512 of those that the source does not know, not any more, or as another project.
    pub unknown: Vec<String>,
    /// Files that the player has put there are in the lockfile now, so the mods are worth another look.
    pub joined: bool,
}

/// What is known about the mods of an instance and their newer builds.
pub(super) struct Newer {
    pub lock: Lock,
    pub places: Places,
    pub fits: Fits,
    pub files: Vec<ModFile>,
    /// What the files are, by their SHA-512.
    pub known: HashMap<String, Build>,
    /// The newer build of each project that has one, or the one that the player chose.
    pub builds: BTreeMap<String, Build>,
}

/// The mods of an instance as they are now.
pub(crate) type Seen = (Lock, Places, Vec<ModFile>);

/// What changes about the mods of an instance, all of it or nothing.
#[derive(Default)]
pub(crate) struct Settled {
    /// The builds that take the place of others, by their projects.
    pub builds: BTreeMap<String, Build>,
    /// What comes with them.
    pub steps: Vec<plan::Step>,
    /// The projects of those that stay as they are.
    pub left: BTreeSet<String>,
    /// The player has chosen these builds, so no update takes their place.
    pub stays: bool,
    /// The projects of the mods that go away.
    pub removed: BTreeSet<String>,
    /// The files that are turned off, because a build that fits takes their place, with their projects.
    pub give_way: Vec<(String, ModFile)>,
    /// All of it comes from a preset.
    pub preset: Option<Applied>,
}

/// The preset that changes the mods of an instance.
pub(crate) struct Applied {
    pub about: FromPreset,
    /// The projects of which the preset names the build that comes.
    pub pinned: BTreeSet<String>,
    /// The projects that the preset gives. One of them is no library, also when another mod needs it.
    pub mods: BTreeSet<String>,
    /// The projects that come beside it because the player has agreed to them. They are the player's own.
    pub own: BTreeSet<String>,
    /// The mod loader that the instance gets with it, when it has none.
    pub loader: Option<Loader>,
}

impl Adder {
    /// The mods of an instance, without asking anybody.
    pub async fn mods(&self, id: &str) -> Result<InstanceMods> {
        let (lock, places, files) = self.see(id).await?;
        let says = what_they_say(&places, &files).await?;
        let why = |entry: &Entry| match &entry.reason {
            Reason::User => Some(WhyThere::Player),
            Reason::Dependency { id } => {
                let mut there = files.iter().filter_map(|file| lock.mod_of(file));
                let by = there.find(|one| one.project == *id)?;
                Some(WhyThere::Needed(by.name.clone()))
            }
            Reason::Preset { .. } => None,
        };
        let id_of = |file: &ModFile| says.get(&file.path).map(About::id).unwrap_or_default();
        let on = files.iter().filter(|file| file.is_on);
        let ids_on: HashSet<String> = on.clone().map(id_of).filter(|id| !id.is_empty()).collect();
        let files_on: HashSet<&str> = on.map(|file| file.sha512.as_str()).collect();
        let mut mods: Vec<InstanceMod> = files
            .iter()
            .map(|file| {
                let entry = lock.mod_of(file);
                let about = says.get(&file.path);
                InstanceMod {
                    file: file.name_now(),
                    shown_file: seen(&file.name_now()),
                    sha512: file.sha512.clone(),
                    name: name_of(file, &lock, &says),
                    description: about.map(About::description).unwrap_or_default(),
                    version: match entry {
                        Some(entry) => shown(&entry.version_name),
                        None => about.map(About::version).unwrap_or_default(),
                    },
                    stage: entry.and_then(|entry| entry.stage),
                    why: entry.and_then(why),
                    says: ModSays {
                        id: about.map(About::id).unwrap_or_default(),
                        version: about.map(About::version).unwrap_or_default(),
                    },
                    is_replaced: !file.is_on
                        && ids_on.contains(&id_of(file))
                        && !files_on.contains(file.sha512.as_str()),
                    project: entry.map(|entry| entry.project.clone()),
                    is_on: file.is_on,
                    base: file.name.clone(),
                    is_pinned: entry.is_some_and(|entry| entry.pinned),
                    waiting: lock.waits_for(file),
                }
            })
            .collect();
        mods.sort_by_cached_key(|one| (one.name.to_lowercase(), one.file.clone()));
        Ok(InstanceMods {
            mods,
            last_update: lock.last_update.map(|last| LastUpdate {
                names: names(last.mods.iter().map(|one| &one.before)),
                at: last.at,
                is_chosen: last.chosen,
                preset: last.preset.map(|one| one.name),
            }),
        })
    }

    /// Which mods have a newer build for the instance. A file that the player has put there, and that the source
    /// knows, is in the lockfile from then on. `anew` asks also when the last answer is not old.
    pub async fn updates(&self, id: &str, anew: bool) -> Result<ModUpdates> {
        if anew {
            self.source.forget();
        }
        let fits = self.fits(id, None).await?;
        let (mut lock, places, files) = self.see(id).await?;
        let known = self.known(&files).await?;
        let mut joined = false;
        if let Some(with_them) = self.join(id, &lock, &files, &known).await {
            joined = true;
            lock = with_them;
        }
        let newer = self.newer_of(fits, (lock, places, files), known).await?;
        let (mut known, mut unknown) = (Vec::new(), Vec::new());
        for file in &newer.files {
            let Some(entry) = newer.lock.mod_of(file) else {
                continue;
            };
            // The file of another project is not what the lockfile says either.
            let build = newer.known.get(&file.sha512);
            match build.is_some_and(|build| build.project == entry.project) {
                true => known.push(file.sha512.clone()),
                false => unknown.push(file.sha512.clone()),
            }
        }
        Ok(ModUpdates {
            known,
            unknown,
            joined,
            left: self.left.among(id, &newer.files, &newer.builds),
            newer: newer.builds.into_keys().collect(),
        })
    }

    /// Updates one mod with what it needs, or all of them, as the work of a task. All of it comes, or nothing. An
    /// update that does not go together with the other mods is left out.
    pub async fn update(&self, id: &str, project: Option<&str>, step: &Step) -> Result<Text> {
        let _turn = self.turn(id, step).await?;
        let mut newer = step.unless_stopped(self.newer(id)).await?;
        if let Some(project) = project {
            let wanted = with_what_it_needs(project, &newer.builds);
            newer.builds.retain(|project, _| wanted.contains(project));
        }
        if newer.builds.is_empty() {
            return Ok(say("mods.up-to-date"));
        }
        let mut settled = step.unless_stopped(self.settle(&newer)).await?;
        if let Some(project) = project.filter(|project| settled.left.contains(*project)) {
            // The player did not ask for what it needs alone.
            settled.builds.clear();
            settled.left.retain(|one| one == project);
        }
        let of = |project: &String| {
            let mut mods = newer.lock.mods();
            mods.find(|entry| entry.project == *project)
        };
        let left = names(settled.left.iter().filter_map(of)).join(", ");
        let build_of =
            |project: &String| Some((project.clone(), newer.builds.get(project)?.id.clone()));
        let left_out: BTreeMap<String, String> = settled.left.iter().filter_map(build_of).collect();
        if settled.builds.is_empty() {
            self.left.put(id, &newer.files, left_out);
            let message = fill("mods.update-left", &[("names", &left)]);
            return Err(Error::new(ErrorCode::Unavailable, message, id));
        }
        let updated = names(settled.builds.keys().filter_map(of)).join(", ");
        let brought: Vec<&str> = settled.steps.iter().map(|one| one.name.as_str()).collect();
        let line = format!("{id:?} has newer builds now: {updated}; with them came {brought:?}");
        let Newer {
            lock,
            places,
            files,
            ..
        } = newer;
        self.replace((lock, places, files), settled, step)
            .await
            .map_err(nothing_changed)?;
        self.out.log(LogLevel::Info, line);
        if !left_out.is_empty()
            && let Ok((_, _, files)) = self.see(id).await
        {
            self.left.put(id, &files, left_out);
        }
        Ok(match left.is_empty() {
            true => fill("mods.updated", &[("names", &updated)]),
            false => fill(
                "mods.updated-but",
                &[("names", &updated), ("others", &left)],
            ),
        })
    }

    /// Puts the builds back that the last update replaced, and takes away what came with it, as the work of a
    /// task. A mod that the player has removed since stays away, and one that is off stays off.
    pub async fn go_back(&self, id: &str, step: &Step) -> Result<Text> {
        let _turn = self.turn(id, step).await?;
        let (mut lock, places, files) = step.unless_stopped(self.see(id)).await?;
        let Some(last) = lock.last_update.take() else {
            return Ok(say("mods.nothing-to-go-back"));
        };
        let instance = places.instance.clone();
        let place = last.place(&instance);
        let is_ours = move |_: &Path| leads_nowhere_else(&instance, &place);
        on_the_disk(&places.instance, is_ours)
            .await
            .map_err(nothing_changed)?;
        let aside = Aside::new(&self.root, MODS);
        let kept = last.place(&places.instance);
        let away = |file: &ModFile| {
            let name = file.path.file_name().unwrap_or_default();
            Change::Move(file.path.clone(), aside.path().join(name))
        };
        let (mut changes, mut back, mut there) = (Vec::new(), Vec::new(), Vec::new());
        for sha512 in &last.turned_on {
            let is_updated = last.mods.iter().any(|one| one.now == *sha512);
            let file = copies_of(&files, sha512).into_iter().next();
            let Some(file) = file.filter(|file| file.is_on && !is_updated) else {
                continue;
            };
            let off = folder::file_name(&file.name, false);
            back.push(Change::Move(file.path.clone(), places.mods.join(off)));
            if let Some(project) = lock.mod_of(file).map(|one| one.project.clone())
                && let Some(entry) = lock.of_mut(Kind::Mod, &project)
            {
                entry.enabled = false;
            }
        }
        for Updated { mut before, now } in last.mods {
            let copies = copies_of(&files, &now);
            let Some(file) = copies.first() else {
                continue;
            };
            changes.extend(copies.iter().map(|file| away(file)));
            let from = kept.join(before.name_now());
            // What the update has turned on goes off again. The rest is as the player has it now.
            before.enabled = file.is_on && !last.turned_on.contains(&now);
            back.push(Change::Move(
                from.clone(),
                places.mods.join(before.name_now()),
            ));
            there.push((from, before.sha512.clone()));
            // The player may have asked for a library since.
            if lock
                .mod_of(file)
                .is_some_and(|one| one.reason == Reason::User)
            {
                before.reason = Reason::User;
            }
            lock.put(before);
        }
        for before in last.removed {
            // The player may have added it again since.
            if lock.mods().any(|one| one.project == before.project) {
                continue;
            }
            let from = kept.join(before.name_now());
            back.push(Change::Move(
                from.clone(),
                places.mods.join(before.name_now()),
            ));
            there.push((from, before.sha512.clone()));
            lock.put(before);
        }
        if let Some(preset) = &last.preset {
            for (project, by) in &preset.adopted {
                let entry = lock.of_mut(Kind::Mod, project);
                let is_of_it = |one: &&mut Entry| matches!(&one.reason, Reason::Preset { id } if *id == preset.id);
                if let Some(entry) = entry.filter(is_of_it) {
                    entry.reason = Reason::Dependency { id: by.clone() };
                }
            }
            for project in &preset.held {
                if let Some(entry) = lock.of_mut(Kind::Mod, project) {
                    entry.pinned = false;
                }
            }
        }
        let before = last.preset.map(|one| (one.before, one.added_loader));
        for sha512 in &last.brought {
            let is_it = |one: &Entry| one.kind == Kind::Mod && one.sha512 == *sha512;
            // The player may have asked for it since.
            let mut content = lock.content.iter();
            let is_asked_for = |one: &Entry| is_it(one) && one.reason == Reason::User;
            if !last.own.contains(sha512) && content.any(is_asked_for) {
                continue;
            }
            changes.extend(copies_of(&files, sha512).into_iter().map(away));
            lock.content.retain(|one| !is_it(one));
        }
        // What gave way is on again. One file can be there several times, and have another name since.
        let (mut seen, mut on_again) = (HashSet::new(), Vec::new());
        for one in last.gave_way {
            let mut copies = copies_of(&files, &one.sha512);
            copies.retain(|file| !seen.contains(&file.path));
            let named = copies.iter().find(|file| file.name == one.file);
            let Some(file) = named.or(copies.first()) else {
                continue;
            };
            seen.insert(&file.path);
            if file.is_on {
                continue;
            }
            back.push(Change::On(file.path.clone()));
            on_again.push(file.name.clone());
            if let Some(before) = one.before {
                lock.put(before);
            }
        }
        changes.append(&mut back);
        let mods = places.mods.clone();
        let (root, this_id) = (self.root.clone(), id.to_owned());
        let put = on_the_disk(&places.instance, move |instance| {
            for (file, sha512) in &there {
                if sha512_of(file).ok().as_ref() != Some(sha512) {
                    let detail = file.display().to_string();
                    return Err(Error::new(ErrorCode::Storage, say("mods.not-kept"), detail));
                }
            }
            let moves = folder::moves(&changes, aside.path(), &mods)?;
            folder::put(&moves, &mods, || lock.write(instance))?;
            if let Some((presets, added)) = before {
                // The mods are back, and what is left is only that the preset still names this instance.
                let _ = instance::set_presets(&root, &this_id, presets);
                // One that the player has chosen since stays.
                let now = instance::one(&root, &this_id)
                    .ok()
                    .and_then(|one| one.loader);
                if added.is_some() && added == now.map(|one| one.version) {
                    let _ = instance::change(&root, &this_id, InstanceChange::Loader(None));
                }
            }
            // Behind it is nothing any more that somebody could go back to.
            let _ = patiently(|| fs::remove_dir_all(&kept));
            drop(aside);
            Ok(())
        });
        put.await.map_err(nothing_changed)?;
        for name in on_again {
            let line = format!("{name:?} of {id:?} is turned on again");
            self.out.log(LogLevel::Info, line);
        }
        let line = format!("{id:?} has the mods from before the last update again");
        self.out.log(LogLevel::Info, line);
        Ok(say("mods.gone-back"))
    }

    /// Asks which mods of the lockfile have a newer build. An unfinished mod may get an unfinished one.
    async fn newer(&self, id: &str) -> Result<Newer> {
        let fits = self.fits(id, None).await?;
        let seen = self.see(id).await?;
        let known = self.known(&seen.2).await?;
        self.newer_of(fits, seen, known).await
    }

    /// What these files are, asked in one question.
    pub(crate) async fn known(&self, files: &[ModFile]) -> Result<HashMap<String, Build>> {
        let hashes: Vec<String> = files.iter().map(|file| file.sha512.clone()).collect();
        self.source.builds_of(&hashes).await
    }

    /// Writes the files into the lockfile that the player has put there and that the source knows, and gives what is
    /// in it then. Nothing when it has none of them.
    async fn join(
        &self,
        id: &str,
        lock: &Lock,
        files: &[ModFile],
        known: &HashMap<String, Build>,
    ) -> Option<Lock> {
        let new = files.iter().filter(|file| lock.mod_of(file).is_none());
        let new = new.filter_map(|file| Some((file.name_now(), known.get(&file.sha512)?.clone())));
        let new: Vec<(String, Build)> = new.collect();
        if new.is_empty() {
            return None;
        }
        let projects: BTreeSet<String> = new.iter().map(|(_, one)| one.project.clone()).collect();
        let projects: Vec<String> = projects.into_iter().collect();
        let joined = async {
            let known = self.source.projects_of(&projects).await?;
            let names = known.into_iter().map(|(id, project)| (id, project.name));
            let names = names.collect();
            let (changer, id) = (Arc::clone(&self.changer), id.to_owned());
            let join = move |_: &Path| changer.join(&id, &new, &names);
            on_the_disk(&self.root, join).await
        };
        joined.await.unwrap_or_else(|error| {
            // The mods are there all the same, and the next look tries again.
            let line = format!("the files in the mods of {id:?} stay unknown: {error}");
            self.out.log(LogLevel::Warning, line);
            None
        })
    }

    async fn newer_of(
        &self,
        fits: Fits,
        (lock, places, files): (Lock, Places, Vec<ModFile>),
        known: HashMap<String, Build>,
    ) -> Result<Newer> {
        let mut asked: BTreeMap<Stage, Vec<String>> = BTreeMap::new();
        for file in &files {
            let Some(entry) = lock.mod_of(file) else {
                continue;
            };
            let build = known.get(&file.sha512);
            if entry.pinned {
                continue;
            }
            // The file of another project is not what the lockfile says.
            if let Some(build) = build.filter(|build| build.project == entry.project) {
                let alike = asked.entry(build.stage).or_default();
                alike.push(file.sha512.clone());
            }
        }
        let mut builds = BTreeMap::new();
        for (stage, hashes) in asked {
            let mut newest = self.source.newest_of(&hashes, &fits, stage).await?;
            for sha512 in hashes {
                let (Some(now), Some(build)) = (known.get(&sha512), newest.remove(&sha512)) else {
                    continue;
                };
                let is_newer = build.id != now.id
                    && build.project == now.project
                    && build.published > now.published;
                if is_newer && is_mod_name(&build.file.name) {
                    builds.insert(build.project.clone(), build);
                }
            }
        }
        Ok(Newer {
            lock,
            places,
            fits,
            files,
            known,
            builds,
        })
    }

    /// Finds out what the newer builds need, and leaves out those that would not work here.
    async fn settle(&self, newer: &Newer) -> Result<Settled> {
        let mut builds = newer.builds.clone();
        let mut left = Vec::new();
        let mut steps = loop {
            match self.steps_for(newer, &builds).await? {
                Ok(steps) => break steps,
                Err(refused) => {
                    builds.remove(&refused);
                    left.push(refused);
                }
            }
        };
        // Of two that do not go together, the wrong one may have been left out first.
        let mut out = BTreeSet::new();
        for project in left {
            let mut more = builds.clone();
            more.extend(
                newer
                    .builds
                    .get_key_value(&project)
                    .map(|(id, build)| (id.clone(), build.clone())),
            );
            match self.steps_for(newer, &more).await? {
                Ok(with_it) => (builds, steps) = (more, with_it),
                Err(_) => {
                    out.insert(project);
                }
            }
        }
        Ok(Settled {
            builds,
            steps,
            left: out,
            ..Settled::default()
        })
    }

    /// What comes with these builds, or the project of the first one that brings a problem which was not there
    /// before.
    async fn steps_for(
        &self,
        newer: &Newer,
        builds: &BTreeMap<String, Build>,
    ) -> Result<std::result::Result<Vec<plan::Step>, String>> {
        let mut present = newer.present(builds);
        let mut steps = Vec::new();
        for project in builds.keys() {
            let plan = self.plan_for(newer, project, present.clone());
            let Some(mut plan) = plan.await? else {
                continue;
            };
            if !plan.problems.is_empty() {
                // The player has lived with those that the builds of now have as well.
                let mut now = newer.present(&BTreeMap::new());
                for one in &mut now {
                    one.is_new = builds.contains_key(&one.build.project);
                }
                let before = self.plan_for(newer, project, now).await?;
                let before = before.map(|plan| plan.problems).unwrap_or_default();
                plan.problems
                    .retain(|one| !before.iter().any(|old| old.is_the_same_as(one)));
            }
            if !plan.problems.is_empty() {
                let line = format!("{project} does not fit: {:?}", plan.problems);
                self.out.log(LogLevel::Info, line);
                return Ok(Err(project.clone()));
            }
            // The next one finds there what this one brings.
            present.extend(plan.steps.iter().map(|one| {
                let (What::Fetch(build) | What::TurnOn(_, build)) = &one.what;
                Present {
                    file: PathBuf::new(),
                    is_on: true,
                    name: Some(Called::Surely(one.name.clone())),
                    build: (**build).clone(),
                    is_new: true,
                }
            }));
            steps.extend(plan.steps);
        }
        Ok(Ok(steps))
    }

    /// What the build of a project among these mods needs beside them, and what may not work. Nothing for a mod that is
    /// off: it is not loaded, so it needs nothing.
    pub(super) async fn plan_for(
        &self,
        newer: &Newer,
        project: &str,
        present: Vec<Present>,
    ) -> Result<Option<Plan>> {
        let is_on = |one: &Present| one.is_on && one.build.project == project;
        if !present.iter().any(is_on) {
            return Ok(None);
        }
        let plan = plan(Arc::clone(&self.source), &newer.fits, project, present);
        plan.await.map(Some)
    }

    /// Makes the changes. The files that go away are kept until the next time, so the player can go back.
    pub(crate) async fn replace(&self, seen: Seen, settled: Settled, step: &Step) -> Result<()> {
        let (mut lock, places, files) = seen;
        let Settled {
            builds,
            steps,
            stays,
            removed,
            give_way,
            preset,
            ..
        } = settled;
        // One that is off, and that an updated mod needs now, comes in on.
        let (turned_on, mut steps): (Vec<_>, Vec<_>) = steps
            .into_iter()
            .partition(|one| builds.contains_key(&one.project));
        if let Some(preset) = &preset {
            let mut own = steps.iter_mut();
            let is_own =
                |project: &String| preset.mods.contains(project) || preset.own.contains(project);
            while let Some(one) = own.find(|one| is_own(&one.project)) {
                one.by = None;
            }
        }
        let aside = Aside::new(&self.root, MODS);
        let folder = format!("{:016x}", fastrand::u64(..));
        let mut last = Update {
            at: now(),
            folder,
            mods: Vec::new(),
            brought: Vec::new(),
            own: Vec::new(),
            turned_on: Vec::new(),
            gave_way: Vec::new(),
            chosen: stays && preset.is_none(),
            removed: Vec::new(),
            preset: None,
        };
        let kept = last.place(&places.instance);
        let (instance, place) = (places.instance.clone(), kept.clone());
        let is_ours = move |_: &Path| leads_nowhere_else(&instance, &place);
        on_the_disk(&places.instance, is_ours).await?;

        let (mut away, mut new) = (Vec::new(), Vec::new());
        let (brought, mut downloads) = changes_of(&steps, aside.path())?;
        for one in &steps {
            let (list, build) = match &one.what {
                What::Fetch(build) => (&mut last.brought, build),
                What::TurnOn(_, build) => (&mut last.turned_on, build),
            };
            list.push(build.file.sha512.clone());
        }
        let wanted = match &preset {
            None => Reason::User,
            Some(one) => Reason::Preset {
                id: one.about.id.clone(),
            },
        };
        let came: BTreeSet<String> = steps.iter().map(|one| one.project.clone()).collect();
        // What takes the place of another one is there for the same reason.
        let reasons = give_way
            .iter()
            .map(|(project, _)| (project.clone(), lock.reason_of(project)));
        let reasons: Vec<(String, Reason)> = reasons.collect();
        let gives_way = |(_, file): &(String, ModFile)| GaveWay {
            file: file.name.clone(),
            sha512: file.sha512.clone(),
            before: lock.mod_of(file).cloned(),
        };
        last.gave_way = give_way.iter().map(gives_way).collect();
        record(steps, &mut lock, &wanted);
        let own = preset.iter().flat_map(|one| &one.own);
        let own = own.filter(|project| came.contains(*project));
        let own = own.map(|project| (project.clone(), Reason::User));
        for (project, reason) in reasons.into_iter().chain(own) {
            if let Some(entry) = lock.of_mut(Kind::Mod, &project) {
                entry.reason = reason;
            }
        }
        let is_own = |sha512: &&String| {
            let mut entries = lock.mods();
            entries.any(|one| one.sha512 == **sha512 && one.reason == Reason::User)
        };
        last.own = last.brought.iter().filter(is_own).cloned().collect();
        // Their names are free then.
        away.extend(give_way.iter().map(|(_, file)| turned_off(file, &places)));
        for (project, build) in &builds {
            let entry = lock.of_mut(Kind::Mod, project);
            let sha512 = entry.map(|one| one.sha512.clone());
            let copies = copies_of(&files, &sha512.unwrap_or_default());
            let Some((file, others)) = copies.split_first() else {
                continue;
            };
            lock.is_as(file);
            let Some(before) = lock.mod_of(file).cloned() else {
                continue;
            };
            away.push(Change::Move(
                file.path.clone(),
                kept.join(before.name_now()),
            ));
            // The loader would load them beside the new one.
            for copy in others {
                let name = copy.path.file_name().unwrap_or_default();
                away.push(Change::Move(copy.path.clone(), kept.join(name)));
            }
            let is_turned_on = !file.is_on && turned_on.iter().any(|one| one.project == *project);
            if is_turned_on {
                last.turned_on.push(build.file.sha512.clone());
            }
            let is_on = file.is_on || is_turned_on;
            let name = folder::file_name(&build.file.name, is_on);
            let download = BuildFile {
                name: name.clone(),
                ..build.file.clone()
            };
            downloads.push(download.into_folder(aside.path())?);
            new.push(Change::New(name));
            let reason = before.reason.clone();
            let mut entry = Entry::of_mod(build, &before.name, &build.file.name, reason);
            entry.enabled = is_on;
            entry.pinned = stays;
            last.mods.push(Updated {
                before,
                now: build.file.sha512.clone(),
            });
            lock.put(entry);
        }
        for project in &removed {
            let entry = lock.of_mut(Kind::Mod, project);
            let sha512 = entry.map(|one| one.sha512.clone());
            let copies = copies_of(&files, &sha512.unwrap_or_default());
            // Only the first one is kept under the name that the entry says.
            if let Some(file) = copies.first() {
                lock.is_as(file);
            }
            let Some(before) = lock.of_mut(Kind::Mod, project).cloned() else {
                continue;
            };
            for (at, copy) in copies.into_iter().enumerate() {
                let name = match at {
                    0 => before.name_now(),
                    _ => copy.name_now(),
                };
                away.push(Change::Move(copy.path.clone(), kept.join(name)));
            }
            lock.content
                .retain(|one| one.kind != Kind::Mod || one.project != *project);
            last.removed.push(before);
        }
        let applied = preset
            .as_ref()
            .map(|one| (one.about.clone(), one.loader.clone()));
        if let Some(Applied {
            mut about, pinned, ..
        }) = preset
        {
            // Going back lets go only of those that nobody has kept before.
            about.held.retain(|project| {
                let entry = lock.of_mut(Kind::Mod, project);
                entry.is_some_and(|entry| !entry.pinned)
            });
            for project in about.adopted.keys() {
                if let Some(entry) = lock.of_mut(Kind::Mod, project) {
                    entry.reason = wanted.clone();
                }
            }
            for project in pinned.iter().chain(&about.held) {
                if let Some(entry) = lock.of_mut(Kind::Mod, project) {
                    entry.pinned = true;
                }
            }
            last.preset = Some(about);
        }
        let changes = away.into_iter().chain(brought).chain(new).collect();
        let older = lock.last_update.replace(last);
        let root = self.root.clone();
        let place = kept.clone();
        let done = self.fetch(aside, changes, downloads, places, step, move |instance| {
            let id = instance.file_name().unwrap_or_default().to_string_lossy();
            let (about, gets) = applied.unzip();
            instance::with_loader(&root, &id, gets.flatten(), |is_given| {
                let Some(one) = about else {
                    return lock.write(instance);
                };
                // The one that was applied last comes last.
                let mut presets = one.before.clone();
                presets.retain(|preset| *preset != one.id);
                presets.push(one.id);
                instance::set_presets(&root, &id, presets)?;
                // Going back takes no loader away that the player has chosen meanwhile.
                let last = lock.last_update.as_mut();
                if let Some(last) = last
                    .and_then(|last| last.preset.as_mut())
                    .filter(|_| !is_given)
                {
                    last.added_loader = None;
                }
                lock.write(instance).inspect_err(|_| {
                    let _ = instance::set_presets(&root, &id, one.before);
                })
            })?;
            if let Some(older) = older {
                let _ = patiently(|| fs::remove_dir_all(older.place(instance)));
            }
            Ok(())
        });
        let done = done.await;
        if done.is_err() {
            // It is empty then.
            let gone = on_the_disk(&place, |place| Ok(fs::remove_dir(place).is_ok()));
            let _ = gone.await;
        }
        done
    }
}

impl Newer {
    /// The mods as they will be with these builds.
    pub(super) fn present(&self, builds: &BTreeMap<String, Build>) -> Vec<Present> {
        let present = self.files.iter().filter_map(|file| {
            let entry = self.lock.mod_of(file);
            let locked = entry.filter(|_| file.is_on).map(Entry::as_build);
            let now = self.known.get(&file.sha512).cloned().or(locked)?;
            let new = entry.and_then(|entry| builds.get(&entry.project));
            Some(Present {
                file: file.path.clone(),
                is_on: file.is_on,
                name: entry.map(|entry| Called::Surely(entry.name.clone())),
                is_new: new.is_some(),
                build: new.cloned().unwrap_or(now),
            })
        });
        present.collect()
    }
}

/// A mod and all that it needs, as far as there is a newer build of it: a newer mod often needs a newer library.
fn with_what_it_needs(project: &str, builds: &BTreeMap<String, Build>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut next = vec![project.to_owned()];
    while let Some(project) = next.pop() {
        let Some(build) = builds.get(&project) else {
            continue;
        };
        if found.insert(project) {
            next.extend(resolve::projects_needed(build, builds.values()).flatten());
        }
    }
    found
}

/// The files with this content. The first one is on, when any is.
pub(super) fn copies_of<'a>(files: &'a [ModFile], sha512: &str) -> Vec<&'a ModFile> {
    let mut copies: Vec<&ModFile> = files.iter().filter(|file| file.sha512 == sha512).collect();
    copies.sort_by_key(|file| !file.is_on);
    copies
}

/// Refuses a link in the place of the files from before: behind it is the folder of somebody else. It blocks.
fn leads_nowhere_else(instance: &Path, kept: &Path) -> Result<()> {
    let history = instance.join(KEPT);
    let places = [history.as_path(), kept];
    let is_link = |place: &&Path| {
        let about = fs::symlink_metadata(place);
        about.is_ok_and(|about| about.is_symlink())
    };
    match places.into_iter().find(is_link) {
        None => Ok(()),
        Some(link) => {
            let detail = format!("{} is a link", link.display());
            Err(Error::new(
                ErrorCode::Storage,
                say("mods.kept-elsewhere"),
                detail,
            ))
        }
    }
}

fn names<'a>(entries: impl Iterator<Item = &'a Entry>) -> Vec<String> {
    let mut names: Vec<String> = entries.map(|entry| entry.name.clone()).collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}

fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| i64::try_from(now.as_secs()).unwrap_or(i64::MAX))
}

pub(crate) fn nothing_changed(error: Error) -> Error {
    match error.code {
        ErrorCode::Cancelled => error,
        _ => error.with_state(say("mods.nothing-changed")),
    }
}

#[cfg(test)]
mod tests;
