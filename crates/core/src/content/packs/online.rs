//! Packs from a source: one comes into an instance, and newer builds take the place of those that are there.
//! The files wait aside until all of them have come and are the right ones.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use specta::Type;
use tokio::sync::MutexGuard;

use super::add::{not_added, settle};
use super::find::{best, fits};
use super::{PackKind, in_folder, iris, is_pack_name, on_later, options, stamp_of};
use crate::Outlet;
use crate::content::change::Changer;
use crate::content::lock::{Entry, Lock};
use crate::content::update::nothing_changed;
use crate::content::{Build, Source, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::net::{Download, Net, sha512_of};
use crate::signs::on_one_line;
use crate::store::aside::{Aside, PACKS};
use crate::store::{on_the_disk, patiently};
use crate::task::Step;
use crate::text::{Text, fill, say};

/// What the source says about the packs of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PackUpdates {
    /// The projects with a newer build for the version of the game.
    pub newer: Vec<String>,
    /// The names of the files that the source knows as the project of the lockfile.
    pub known: Vec<String>,
    /// Those of the lockfile that it does not know, not any more, or as another project.
    pub unknown: Vec<String>,
    /// The lockfile says something else about the files now, so the packs are worth another look.
    pub joined: bool,
}

/// What the files are, by their paths, as long as they stay as they are: a pack can have hundreds of megabytes.
#[derive(Default)]
pub(crate) struct Hashes(Mutex<HashMap<PathBuf, (String, String)>>);

impl Hashes {
    pub(super) fn of(&self, path: &Path) -> io::Result<String> {
        let kept = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let stamp = stamp_of(path);
        if let Some((known, sha512)) = kept().get(path)
            && *known == stamp
        {
            return Ok(sha512.clone());
        }
        let sha512 = sha512_of(path)?;
        kept().insert(path.to_owned(), (stamp, sha512.clone()));
        Ok(sha512)
    }
}

/// The name of a file with what the lockfile knows about it.
pub(crate) type Known = (String, Option<Entry>);

/// What the work with packs of a source needs. It is a copy of its own, because the work goes on in the background.
#[derive(Clone)]
pub(crate) struct Packer {
    pub kind: PackKind,
    pub source: Arc<dyn Source>,
    pub net: Net,
    /// The data folder.
    pub root: PathBuf,
    pub out: Arc<Outlet>,
    /// Whoever has it changes packs of the lockfile.
    pub turn: Arc<tokio::sync::Mutex<()>>,
    pub hashes: Arc<Hashes>,
    pub changer: Arc<Changer>,
}

/// A pack in the folder that is one file.
#[derive(Debug, Clone)]
struct PackFile {
    name: String,
    path: PathBuf,
    sha512: String,
}

/// The packs of an instance as they are now.
struct Seen {
    kind: PackKind,
    /// The folder of the instance, which has the lockfile.
    instance: PathBuf,
    folder: PathBuf,
    lock: Lock,
    files: Vec<PackFile>,
}

impl Seen {
    fn entry_of(&self, file: &PackFile) -> Option<&Entry> {
        let mut packs = self.lock.packs(self.kind);
        packs.find(|one| one.sha512 == file.sha512)
    }

    /// The file of a project that the lockfile has. The player can have a copy of it, which is not the one that the
    /// lockfile names.
    fn file_of(&self, project: &str) -> Option<&PackFile> {
        let entry_of = |file| self.entry_of(file).filter(|one| one.project == project);
        let of_it = || {
            self.files
                .iter()
                .filter_map(|file| Some((file, entry_of(file)?)))
        };
        let named = of_it().find(|(file, entry)| file.name == entry.file_name());
        named.or_else(|| of_it().next()).map(|(file, _)| file)
    }
}

/// A build that takes the place of a file.
struct Coming {
    build: Build,
    /// What the player calls the pack.
    name: String,
    before: PackFile,
    /// Where its own file waits.
    aside: PathBuf,
}

impl Packer {
    /// The name of a pack, for the title of the task.
    pub async fn name_of(&self, project: &str) -> Result<String> {
        let details = self.source.project(project).await?;
        let gone = self.kind.pick(say("packs.gone"), say("shaders.gone"));
        let details = details.ok_or_else(|| Error::new(ErrorCode::Unavailable, gone, project))?;
        Ok(on_one_line(&details.project.name))
    }

    /// The projects of the packs that are there.
    pub async fn there(&self, id: &str) -> Result<Vec<String>> {
        Ok(self.files(id).await?.into_keys().collect())
    }

    /// The names of the files that are there, by their projects. The lockfile can come from somebody else, so the source
    /// has the last word about what a file is.
    pub async fn files(&self, id: &str) -> Result<BTreeMap<String, String>> {
        let seen = self.see(id).await?;
        let known = self.known(&seen).await.unwrap_or_else(|error| {
            let line = format!("nobody says which packs {id:?} has: {error}");
            self.out.log(LogLevel::Warning, line);
            HashMap::new()
        });
        let mut files = BTreeMap::new();
        // The one that the lockfile names comes before a copy of it.
        let is_named = |file: &&PackFile| {
            let entry = seen.entry_of(file);
            entry.is_some_and(|entry| entry.file_name() == file.name)
        };
        let (named, others): (Vec<_>, Vec<_>) = seen.files.iter().partition(is_named);
        for file in named.into_iter().chain(others) {
            let project = match known.get(&file.sha512) {
                // What only adds to a pack is not the pack.
                Some(build) => build.is_main.then_some(&build.project),
                None => seen.entry_of(file).map(|entry| &entry.project),
            };
            if let Some(project) = project {
                files
                    .entry(project.clone())
                    .or_insert_with(|| file.name.clone());
            }
        }
        Ok(files)
    }

    /// The files that are there with what the lockfile knows about them, beginning with the one that wins, and then the
    /// resource packs that are off. Where the player chooses the one in use in the game, none of them counts as off.
    pub async fn in_order(&self, id: &str) -> Result<(Vec<Known>, Vec<Known>)> {
        let seen = self.see(id).await?;
        let (this_id, kind) = (id.to_owned(), self.kind);
        let look = move |root: &Path| {
            Ok((
                on_later(root, &this_id, kind)?,
                instance::one(root, &this_id)?.pack_in_game,
            ))
        };
        let (on, is_in_game) = on_the_disk(&self.root, look).await?;
        let place = |file: &PackFile| on.iter().position(|one| *one == file.name);
        let mut files: Vec<&PackFile> = seen.files.iter().collect();
        files.sort_by_key(|file| (place(file).unwrap_or(usize::MAX), file.name.to_lowercase()));
        let counts = |file: &&PackFile| !kind.is_resource() || is_in_game || place(file).is_some();
        let (on, off): (Vec<&PackFile>, Vec<&PackFile>) = files.into_iter().partition(counts);
        let known = |file: &PackFile| (file.name.clone(), seen.entry_of(file).cloned());
        Ok((
            on.into_iter().map(known).collect(),
            off.into_iter().map(known).collect(),
        ))
    }

    /// Adds the best build of a pack for the version of the game, or its newest one, as the work of a task.
    pub async fn add(&self, id: &str, project: &str, name: &str, step: &Step) -> Result<Text> {
        let _turn = self.turn(step).await?;
        let added = self.add_now(id, project, name, step).await;
        added.map_err(|error| match error.code {
            ErrorCode::Cancelled => error,
            _ => error.with_state(say("mods.nothing-added")),
        })
    }

    async fn add_now(&self, id: &str, project: &str, name: &str, step: &Step) -> Result<Text> {
        let (game, seen) = step
            .unless_stopped(async { Ok((self.game(id).await?, self.see(id).await?)) })
            .await?;
        if seen.file_of(project).is_some() {
            return Ok(say("mods.there"));
        }
        let build = step.unless_stopped(self.build_for(project, &game)).await?;
        let aside = Aside::new(&self.root, PACKS);
        self.fetch(vec![build.file.into_folder(aside.path())?], step)
            .await?;
        let line = format!("{id:?} has the pack {} now", build.file.name);
        let (root, this_id, called) = (self.root.clone(), id.to_owned(), name.to_owned());
        let (changer, kind) = (Arc::clone(&self.changer), self.kind);
        let said = on_the_disk(&seen.folder, move |folder| {
            // An instance that is gone does not come back.
            instance::game_of(&root, &this_id)?;
            fs::create_dir_all(folder).map_err(|error| not_added(folder, &error))?;
            let copy = aside.path().join(&build.file.name);
            let (file, is_new) = settle(&copy, folder, &build.file.name)?;
            let entry = Entry::of_pack(kind, &build, &called, &file);
            Lock::change_packs(&seen.instance, |lock| lock.put(entry)).inspect_err(|_| {
                if is_new {
                    let _ = patiently(|| fs::rename(folder.join(&file), &copy));
                }
            })?;
            let said = fill("packs.added", &[("names", &called)]);
            Ok(changer.turn_on_new(&this_id, kind, &[file], said))
        })
        .await?;
        self.out.log(LogLevel::Info, line);
        Ok(said)
    }

    /// The build that is installed for a version of the game.
    async fn build_for(&self, project: &str, game: &str) -> Result<Build> {
        for game_asked in [Some(game), None] {
            let builds = self
                .source
                .builds(project, &fits(self.kind, game_asked))
                .await?;
            if let Some(build) = best(&builds.unwrap_or_default(), game) {
                return Ok(build.clone());
            }
        }
        let message = self
            .kind
            .pick(say("packs.no-build"), say("shaders.no-build"));
        Err(Error::new(ErrorCode::Unavailable, message, project))
    }

    /// Which packs have a newer build for the version of the game. A file that the player has put there, and that the
    /// source knows, is in the lockfile from then on. `anew` asks also when the last answer is not old.
    pub async fn updates(&self, id: &str, anew: bool) -> Result<PackUpdates> {
        if anew {
            self.source.forget();
        }
        let game = self.game(id).await?;
        let mut seen = self.see(id).await?;
        let known = self.known(&seen).await?;
        let joined = self.join(id, &known).await;
        if joined {
            seen = self.see(id).await?;
        }
        let (is_known, unknown): (Vec<_>, Vec<_>) = seen
            .files
            .iter()
            .filter_map(|file| Some((file, seen.entry_of(file)?)))
            .partition(|(file, entry)| {
                let build = known.get(&file.sha512);
                build.is_some_and(|build| build.project == entry.project)
            });
        let names = |files: Vec<(&PackFile, &Entry)>| {
            let names = files.into_iter().map(|(file, _)| file.name.clone());
            names.collect()
        };
        Ok(PackUpdates {
            newer: self
                .newer(&game, &seen, &known)
                .await?
                .into_keys()
                .collect(),
            known: names(is_known),
            unknown: names(unknown),
            joined,
        })
    }

    /// Puts newer builds in the place of one pack, or of all that have one, as the work of a task. All of them come,
    /// or none.
    pub async fn update(&self, id: &str, project: Option<&str>, step: &Step) -> Result<Text> {
        let _turn = self.turn(step).await?;
        self.update_now(id, project, step)
            .await
            .map_err(nothing_changed)
    }

    async fn update_now(&self, id: &str, project: Option<&str>, step: &Step) -> Result<Text> {
        let look = async {
            let (changer, this_id) = (Arc::clone(&self.changer), id.to_owned());
            // What waits names the files as they are now.
            let settle = move |_: &Path| {
                changer.settle_packs(&this_id);
                Ok(())
            };
            on_the_disk(&self.root, settle).await?;
            let game = self.game(id).await?;
            let seen = self.see(id).await?;
            let known = self.known(&seen).await?;
            let newer = self.newer(&game, &seen, &known).await?;
            Ok((seen, newer))
        };
        let (seen, mut newer) = step.unless_stopped(look).await?;
        newer.retain(|one, _| project.is_none_or(|project| project == one));
        if newer.is_empty() {
            return Ok(self
                .kind
                .pick(say("packs.up-to-date"), say("shaders.up-to-date")));
        }
        let aside = Aside::new(&self.root, PACKS);
        let (mut coming, mut files) = (Vec::new(), Vec::new());
        for (at, (project, build)) in newer.into_iter().enumerate() {
            let Some(before) = seen.file_of(&project).cloned() else {
                continue;
            };
            let name = seen.entry_of(&before).map(|entry| entry.name.clone());
            // Two packs can have the same name for their files.
            let file = build.file.into_folder(&aside.path().join(at.to_string()))?;
            coming.push(Coming {
                aside: file.target.clone(),
                name: name.unwrap_or_default(),
                build,
                before,
            });
            files.push(file);
        }
        self.fetch(files, step).await?;
        let mut names: Vec<String> = coming.iter().map(|one| one.name.clone()).collect();
        names.sort_by_cached_key(|name| name.to_lowercase());
        let names = names.join(", ");
        let (hashes, root, this_id) = (Arc::clone(&self.hashes), self.root.clone(), id.to_owned());
        let (kind, out) = (self.kind, Arc::clone(&self.out));
        let left = on_the_disk(&seen.folder, move |folder| {
            let game = instance::game_of(&root, &this_id)?;
            let renamed = exchange(kind, folder, &seen.instance, aside.path(), &coming, &hashes)?;
            // The packs are there, and what may be wrong now is only that one of them is off.
            Ok(match kind {
                PackKind::Resource => options::rename_packs(&game, &renamed).err(),
                PackKind::Shader => {
                    let log = |line| out.log(LogLevel::Warning, line);
                    iris::rename_packs(&game, folder, &renamed, log).err()
                }
            })
        })
        .await?;
        let line = format!("{id:?} has newer packs now: {names}");
        self.out.log(LogLevel::Info, line);
        Ok(match left {
            None => fill("mods.updated", &[("names", &names)]),
            Some(error) => {
                let line = format!("the game of {id:?} may not find its packs: {error}");
                self.out.log(LogLevel::Warning, line);
                kind.pick(
                    fill("packs.updated-but-off", &[("names", &names)]),
                    fill("shaders.updated-but-off", &[("names", &names)]),
                )
            }
        })
    }

    pub(crate) async fn turn(&self, step: &Step) -> Result<MutexGuard<'_, ()>> {
        step.stage(say("packs.waiting"));
        let turn = async { Ok(self.turn.lock().await) };
        let turn = step.unless_stopped(turn).await?;
        step.stage(say("packs.looking"));
        Ok(turn)
    }

    pub(crate) async fn fetch(&self, files: Vec<Download>, step: &Step) -> Result<()> {
        step.stage(say("mods.downloading"));
        self.net
            .download_all(files, step.transfer(), step.stop())
            .await?;
        match step.stop().is_cancelled() {
            true => Err(Error::cancelled()),
            false => Ok(()),
        }
    }

    /// What the source knows about the files of an instance, by their names.
    pub(super) async fn builds_by_file(&self, id: &str) -> Result<HashMap<String, Build>> {
        let seen = self.see(id).await?;
        let known = self.known(&seen).await?;
        let files = seen.files.into_iter();
        let builds = files.filter_map(|file| Some((file.name, known.get(&file.sha512)?.clone())));
        Ok(builds.collect())
    }

    pub(super) async fn game(&self, id: &str) -> Result<String> {
        let id = id.to_owned();
        let one = on_the_disk(&self.root, move |root| instance::one(root, &id));
        Ok(one.await?.played().game)
    }

    async fn see(&self, id: &str) -> Result<Seen> {
        let (id, kind, hashes) = (id.to_owned(), self.kind, Arc::clone(&self.hashes));
        let look = move |root: &Path| {
            let instance = instance::folder_of(root, &id)?;
            let folder = instance::packs_of(root, &id, kind)?;
            let mut lines = Vec::new();
            let lock = Lock::read(&instance).or_else(|error| match error.code {
                // The files are there all the same, and are known by their hashes.
                ErrorCode::DamagedFile => {
                    lines.push(error.to_string());
                    Ok(Lock::default())
                }
                _ => Err(error),
            })?;
            let packs = in_folder(&folder, kind);
            let packs = packs.map_err(|error| super::not_read(&folder, kind, &error))?;
            let mut files = Vec::new();
            for (name, path) in packs.into_iter().filter(|(_, path)| path.is_file()) {
                match hashes.of(&path) {
                    Ok(sha512) => files.push(PackFile { name, path, sha512 }),
                    Err(error) => lines.push(format!("{}: {error}", path.display())),
                }
            }
            let seen = Seen {
                kind,
                instance,
                folder,
                lock,
                files,
            };
            Ok((seen, lines))
        };
        let (seen, lines) = on_the_disk(&self.root, look).await?;
        for line in lines {
            self.out.log(LogLevel::Warning, line);
        }
        Ok(seen)
    }

    /// What these files are, asked in one question.
    async fn known(&self, seen: &Seen) -> Result<HashMap<String, Build>> {
        let hashes: Vec<String> = seen.files.iter().map(|file| file.sha512.clone()).collect();
        self.source.builds_of(&hashes).await
    }

    /// Writes down what the player has done by hand: a file that the source knows, and another name of one that is in
    /// the lockfile. It says whether there was something. While packs are added or updated it waits for the next look.
    async fn join(&self, id: &str, known: &HashMap<String, Build>) -> bool {
        let Ok(_turn) = self.turn.try_lock() else {
            return false;
        };
        let joined = async {
            // What was seen before may be old by now.
            let seen = self.see(id).await?;
            let new = seen
                .files
                .iter()
                .filter(|file| seen.entry_of(file).is_none());
            // One that belongs to a pack and is not the pack itself would get the pack as its update.
            let new = new.filter_map(|file| known.get(&file.sha512).filter(|one| one.is_main));
            let projects: BTreeSet<String> = new.map(|build| build.project.clone()).collect();
            let projects: Vec<String> = projects.into_iter().collect();
            let names = match projects.is_empty() {
                true => HashMap::new(),
                false => self.source.projects_of(&projects).await?,
            };
            let (kind, mut lock) = (self.kind, seen.lock.clone());
            for file in &seen.files {
                let entry = lock.packs_mut(kind).find(|one| one.sha512 == file.sha512);
                if let Some(entry) = entry {
                    let is_there = |name: &str| seen.files.iter().any(|one| one.name == name);
                    if !is_there(entry.file_name()) {
                        entry.is_called(&file.name);
                    }
                    continue;
                }
                let build = known.get(&file.sha512).filter(|one| one.is_main);
                let Some(build) = build else { continue };
                let entry = lock.packs(kind).find(|one| one.project == build.project);
                let is_there =
                    |one: &Entry| seen.files.iter().any(|file| file.sha512 == one.sha512);
                if let Some(project) = names.get(&build.project)
                    && !entry.is_some_and(is_there)
                {
                    lock.put(Entry::of_pack(
                        kind,
                        build,
                        &on_one_line(&project.name),
                        &file.name,
                    ));
                }
            }
            if lock == seen.lock {
                return Ok(false);
            }
            let change = move |instance: &Path| {
                let before: Vec<Entry> = seen.lock.packs(kind).cloned().collect();
                let packs = lock.packs(kind).cloned().collect();
                Lock::change_packs(instance, |lock| lock.has_packs(kind, &before, packs))
            };
            let instance = seen.instance.clone();
            on_the_disk(&instance, change).await?;
            Ok(true)
        };
        joined.await.unwrap_or_else(|error: Error| {
            // The packs are there all the same, and the next look tries again.
            let line = format!("the packs of {id:?} stay unknown: {error}");
            self.out.log(LogLevel::Warning, line);
            false
        })
    }

    /// The newer build of each project that has one. An unfinished pack may get an unfinished one.
    async fn newer(
        &self,
        game: &str,
        seen: &Seen,
        known: &HashMap<String, Build>,
    ) -> Result<BTreeMap<String, Build>> {
        let mut asked: BTreeMap<Stage, Vec<String>> = BTreeMap::new();
        for file in &seen.files {
            let (Some(entry), Some(build)) = (seen.entry_of(file), known.get(&file.sha512)) else {
                continue;
            };
            // The file of another project is not what the lockfile says.
            if build.project == entry.project && build.is_main {
                let alike = asked.entry(build.stage).or_default();
                alike.push(file.sha512.clone());
            }
        }
        let (fits, mut builds) = (fits(self.kind, Some(game)), BTreeMap::new());
        for (stage, hashes) in asked {
            let newest = self.source.newest_of(&hashes, &fits, stage);
            for (sha512, build) in newest.await? {
                let is_newer = known.get(&sha512).is_some_and(|now| {
                    build.id != now.id
                        && build.project == now.project
                        && build.published > now.published
                });
                if is_newer && is_pack_name(&build.file.name) {
                    builds.insert(build.project.clone(), build);
                }
            }
        }
        Ok(builds)
    }
}

/// Puts each file in the place of the one before it, and writes that down. The answer has the old name and the new
/// one of each. When one step fails, those before it are taken back. It blocks.
fn exchange(
    kind: PackKind,
    folder: &Path,
    instance: &Path,
    aside: &Path,
    coming: &[Coming],
    hashes: &Hashes,
) -> Result<Vec<(String, String)>> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut exchange = || {
        let (mut entries, mut names) = (Vec::new(), Vec::new());
        for (at, one) in coming.iter().enumerate() {
            let before = &one.before;
            // The player can have put another file there since, and that is theirs.
            let is_it = hashes.of(&before.path);
            if is_it.map_err(|error| not_added(&before.path, &error))? != before.sha512 {
                let error = io::Error::other("it is another file by now");
                return Err(not_added(&before.path, &error));
            }
            let away = aside.join(format!("before-{at}"));
            patiently(|| fs::rename(&before.path, &away))
                .map_err(|error| not_added(&before.path, &error))?;
            moved.push((away, before.path.clone()));
            let (name, is_new) = settle(&one.aside, folder, &one.build.file.name)?;
            if is_new {
                moved.push((folder.join(&name), one.aside.clone()));
            }
            entries.push(Entry::of_pack(kind, &one.build, &one.name, &name));
            names.push((before.name.clone(), name));
        }
        Lock::change_packs(instance, |lock| {
            entries.into_iter().for_each(|entry| lock.put(entry));
        })?;
        Ok(names)
    };
    exchange().inspect_err(|_| take_back(&moved))
}

/// Puts files back that were moved, the last one first: where each is now, and where it was.
pub(crate) fn take_back(moved: &[(PathBuf, PathBuf)]) {
    for (now, before) in moved.iter().rev() {
        // What cannot be moved can often still be read, and what stays aside is removed.
        let _ =
            patiently(|| fs::rename(now, before)).or_else(|_| fs::copy(now, before).map(|_| ()));
    }
}

#[cfg(test)]
mod tests;
