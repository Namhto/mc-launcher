//! Finds the mods that do not fit, most of which stop the game at its start: what each says about itself is held against
//! the others, the version of the game and the loader. A launch asks before the game starts, and so can anybody
//! else. What a mod says in a way that nobody knows is no finding.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;
use specta::Type;

use super::about::{About, Unreadable, shown};
use super::add::Adder;
use super::change::ModChange;
use super::folder;
use super::lock::{Lock, Waiting};
use super::resolve::projects_needed;
use super::version::Version;
use crate::instance::{self, Instance};
use crate::meta::versions::Kind;
use crate::net::sha512_of;
use crate::signs::on_one_line;
use crate::store::on_the_disk;

mod choice;

use choice::{Among, LONGEST_SEARCH, Taken, Wrong};

/// The library that nearly every mod needs. Mods name it, or one of the many parts that are packed into it.
const FABRIC_API: &str = "fabric-api";
const FABRIC_API_NAME: &str = "Fabric API";
const FABRIC_API_PROJECT: &str = "P7dR8mSH";

/// How many findings there are at most.
const MOST_FOUND: usize = 100;

/// Something about the mods of an instance that does not fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModFinding {
    pub problem: ModFault,
    /// Whether the game stops at its start because of it. Of two files with the same ID it mostly takes one.
    pub stops_the_game: bool,
    /// What the mod does not have or does not run with: the name of a mod, or a version of the game or the loader.
    pub other: String,
    /// The IDs of what is missing, as the mods write them. Unlike `other` they stay when the source has answered. There
    /// are several when one project has them all.
    pub needs: Vec<String>,
    /// The mods that it is about. The first is the one to turn off or to remove.
    pub mods: Vec<FaultyMod>,
    /// Whether any of them would do as well, because nobody can tell which one the player wants.
    pub is_either: bool,
    /// The file of the mod that is missing, when it is there and off.
    pub off: Option<String>,
    /// The project of `other`, when the launcher knows where it is: of a mod that is missing, or of one that is there
    /// in another version.
    pub project: Option<String>,
    /// The name of the file of `other`, when that is there in another version.
    #[serde(skip)]
    pub(super) file: Option<String>,
    /// The IDs by which the mod asks for `other`, when that is there in another version.
    #[serde(skip)]
    asks: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ModFault {
    /// All of `mods` need `other`, which is not there or off.
    Missing,
    /// The mod needs another version of `other`, which is there.
    OtherBuild,
    /// The mod does not run together with `other`, which is the second of `mods`.
    Together,
    /// The mod is for another version of the game than `other`.
    OtherGame,
    /// The mod is for another version of the loader than `other`.
    OtherLoader,
    /// Two files of the same mod.
    Twice,
    /// Two mods of which one stands for the other.
    SameId,
}

impl ModFinding {
    fn of(problem: ModFault, other: &str, mods: Vec<FaultyMod>) -> Self {
        Self {
            problem,
            stops_the_game: !matches!(problem, ModFault::Twice | ModFault::SameId),
            other: other.to_owned(),
            needs: Vec::new(),
            mods,
            is_either: false,
            off: None,
            project: None,
            file: None,
            asks: Vec::new(),
        }
    }

    /// Whether the player has this one already, when they had `self`. `other` is only a name, and two mods can have
    /// the same.
    pub(super) fn covers(&self, other: &Self) -> bool {
        let has = |file: &str| self.mods.iter().any(|one| one.file == file);
        self.problem == other.problem
            && self.needs == other.needs
            && other.asks.iter().all(|id| self.asks.contains(id))
            && other.mods.iter().all(|one| has(&one.file))
    }

    /// Whether the mod with this file has a part in it.
    pub(super) fn is_about(&self, file: &str) -> bool {
        self.file.as_deref() == Some(file) || self.mods.iter().any(|one| one.file == file)
    }

    /// Takes what another finding is about.
    fn adds(&mut self, other: Self) {
        for one in other.mods {
            if !self.mods.contains(&one) {
                self.mods.push(one);
            }
        }
        for id in other.needs {
            if !self.needs.contains(&id) {
                self.needs.push(id);
            }
        }
        for id in other.asks {
            if !self.asks.contains(&id) {
                self.asks.push(id);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FaultyMod {
    /// The name of its file as it is now.
    pub file: String,
    pub name: String,
    /// In whatever form its authors write one. It can be empty.
    pub version: String,
}

/// A mod of the folder.
struct There {
    path: PathBuf,
    about: About,
    /// Its own ID, and those of the mods that it stands for.
    ids: Vec<String>,
    version: Option<Version>,
    this: FaultyMod,
}

impl There {
    /// Nothing for a file that is no mod for Fabric.
    fn read(path: PathBuf) -> Option<Result<Self, Unreadable>> {
        let about = match About::look(&path)? {
            Ok(about) => about,
            Err(unreadable) => return Some(Err(unreadable)),
        };
        let this = FaultyMod {
            file: path.file_name()?.to_string_lossy().into_owned(),
            name: about.name_in(&path),
            version: about.version(),
        };
        Some(Ok(Self {
            version: Version::read(&this.version),
            ids: about.ids(),
            path,
            about,
            this,
        }))
    }

    fn has(&self, id: &str) -> bool {
        self.ids.iter().any(|own| own == id)
    }

    /// Whether both say that they are the same mod.
    fn is_the_same_as(&self, other: &Self) -> bool {
        self.ids.first() == other.ids.first()
    }
}

/// Looks at the mods of an instance as they will be at the next start of its game: `waiting` is what happens to
/// them when a game that runs has ended. Without a loader nothing reads them. It blocks.
pub(crate) fn look(folder: &Path, instance: &Instance, waiting: &[Waiting]) -> Vec<ModFinding> {
    match instance.loader {
        Some(_) => judged(files_in(folder, waiting), instance),
        None => Vec::new(),
    }
}

/// What the files of a folder say.
struct Read {
    on: Vec<There>,
    /// Those that are on and for servers only.
    servers: Vec<There>,
    off: Vec<There>,
    /// Whether each that is on could be read.
    is_all: bool,
}

impl Read {
    fn of(files: Vec<(PathBuf, bool)>) -> Self {
        let (mut on, mut off, mut is_all) = (Vec::new(), Vec::new(), true);
        for (path, is_on) in files {
            match There::read(path) {
                Some(Ok(one)) if is_on => on.push(one),
                Some(Ok(one)) => off.push(one),
                // It has IDs that nobody knows.
                Some(Err(Unreadable)) => is_all &= !is_on,
                None => {}
            }
        }
        on.sort_by_cached_key(|one| (one.this.name.to_lowercase(), one.this.file.clone()));
        // The loader reads a mod for servers and does not load it: what it asks for does not matter.
        let (servers, on) = on.into_iter().partition(|one| one.about.is_for_a_server());
        Self {
            on,
            servers,
            off,
            is_all,
        }
    }
}

/// The versions of the game and of the loader. Those of a snapshot have an order that only the loader knows.
fn versions_of(instance: &Instance) -> [Option<Version>; 2] {
    let is_release = instance.game.kind == Kind::Release;
    let game = is_release.then(|| Version::read(&instance.game.version));
    let loader = instance.loader.as_ref();
    let loader = loader.and_then(|loader| Version::read(&loader.version));
    [game.flatten(), loader]
}

/// The same for these files, of which each is on or off. It blocks.
pub(super) fn judged(files: Vec<(PathBuf, bool)>, instance: &Instance) -> Vec<ModFinding> {
    let Some(loader) = &instance.loader else {
        return Vec::new();
    };
    let Read {
        on,
        servers,
        off,
        mut is_all,
    } = Read::of(files);
    let mut among = Among::of(&on, &servers, versions_of(instance));
    let began = Instant::now();
    let mut judged = among.judge(began + LONGEST_SEARCH);
    let left = LONGEST_SEARCH.saturating_sub(began.elapsed());
    // To look into the mods takes longer, and is of use only when something is not there otherwise.
    if judged.iter().any(|taken| !taken.wrongs.is_empty()) {
        is_all &= among.look_inside();
        judged = among.judge(Instant::now() + left);
        if !is_all {
            // What is not there can be in what cannot be read.
            for taken in &mut judged {
                taken.wrongs.retain(|wrong| !wrong.is_about_mods());
            }
        }
    }
    let versions = [&instance.game.version, &loader.version];
    in_words(&judged, &on, &off, versions)
}

/// The files of the mods that lack something as soon as `gone` is away, and do not lack it before. What another mod
/// has, stands for or has packed into it is not lacking. It blocks.
pub(super) fn lacking_without(
    gone: &Path,
    files: Vec<(PathBuf, bool)>,
    instance: &Instance,
) -> HashSet<String> {
    let mut rest = files.clone();
    rest.retain(|(path, _)| path != gone);
    let before = judged(files, instance);
    let is_new = |one: &ModFinding, file: &str| {
        let same = |other: &ModFinding| {
            other.problem == one.problem
                && other.needs == one.needs
                && one.asks.iter().all(|id| other.asks.contains(id))
                && other.mods.iter().any(|there| there.file == file)
        };
        !before.iter().any(same)
    };
    let mut lacking = HashSet::new();
    for one in judged(rest, instance) {
        if matches!(one.problem, ModFault::Missing | ModFault::OtherBuild) {
            let files = one.mods.iter().map(|there| there.file.clone());
            lacking.extend(files.filter(|file| is_new(&one, file)));
        }
    }
    lacking
}

/// Whether one of these files that is on has a mod with this ID, stands for it or has it packed into it. It blocks.
pub(super) fn is_there(id: &str, files: Vec<(PathBuf, bool)>, instance: &Instance) -> bool {
    let Read { on, servers, .. } = Read::of(files);
    let mut among = Among::of(&on, &servers, versions_of(instance));
    among.look_inside();
    among.has(id)
}

/// The mods in the folder, and whether each will be on.
pub(super) fn files_in(folder: &Path, waiting: &[Waiting]) -> Vec<(PathBuf, bool)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = files
        .map(|entry| entry.path())
        .filter(|path| path.is_file());
    let files = files.filter_map(|path| {
        let (_, is_on) = folder::mod_name(&path)?;
        let name = path.file_name()?.to_string_lossy();
        // Another file with that name is left alone.
        let mut waiting = waiting.iter().filter(|one| one.file == name);
        let waits = waiting.find(|one| sha512_of(&path).is_ok_and(|sha512| sha512 == one.sha512));
        match waits.map(|one| one.change) {
            Some(ModChange::Remove) => None,
            Some(ModChange::TurnOn) => Some((path, true)),
            Some(ModChange::TurnOff) => Some((path, false)),
            Some(ModChange::Keep) | None => Some((path, is_on)),
        }
    });
    files.collect()
}

/// What the player gets to know.
fn in_words(
    judged: &[Taken],
    on: &[There],
    off: &[There],
    [game, loader]: [&String; 2],
) -> Vec<ModFinding> {
    let mut all: Vec<ModFinding> = Vec::new();
    // They stop nothing, so they come last, and are the first that are left out when there are too many.
    let mut doubles: Vec<ModFinding> = Vec::new();
    let mut pairs = HashSet::new();
    for taken in judged {
        for double in &taken.others {
            let mut finding = same([double.worse, double.better]);
            finding.is_either = double.is_equal;
            put(&mut doubles, finding);
        }
        let best = taken.this;
        let one = || vec![best.this.clone()];
        for wrong in &taken.wrongs {
            match wrong {
                Wrong::Game => put(&mut all, ModFinding::of(ModFault::OtherGame, game, one())),
                Wrong::Loader => {
                    put(
                        &mut all,
                        ModFinding::of(ModFault::OtherLoader, loader, one()),
                    );
                }
                Wrong::Build(id, name, file) => {
                    let mut finding = ModFinding::of(ModFault::OtherBuild, name, one());
                    finding.asks = vec![(*id).to_owned()];
                    finding.file = file.map(|host| host.this.file.clone());
                    put(&mut all, finding);
                }
                Wrong::Together(other) | Wrong::SameId(other) => {
                    // Each can say it of the other.
                    let mut pair = [&best.path, &other.path];
                    pair.sort();
                    if pairs.insert(pair) {
                        let mut finding = match wrong {
                            Wrong::SameId(_) if best.is_the_same_as(other) => same([best, other]),
                            _ => {
                                let mods = vec![best.this.clone(), other.this.clone()];
                                ModFinding::of(ModFault::Together, &other.this.name, mods)
                            }
                        };
                        finding.is_either = true;
                        finding.stops_the_game = true;
                        put(&mut all, finding);
                    }
                }
                Wrong::Lacks(id) => {
                    put(&mut all, missing(id, best, on, off));
                }
            }
        }
    }
    all.extend(doubles);
    all.truncate(MOST_FOUND);
    all
}

/// Two files with the same ID, of which the first is the one to remove.
fn same([worse, better]: [&There; 2]) -> ModFinding {
    let problem = match worse.is_the_same_as(better) {
        true => ModFault::Twice,
        false => ModFault::SameId,
    };
    let mods = vec![worse.this.clone(), better.this.clone()];
    ModFinding::of(problem, &better.this.name, mods)
}

/// Adds a finding, unless it is there. All mods that lack the same are one, and so is what one mod says of
/// another by several of its IDs: the player would read the same twice.
fn put(all: &mut Vec<ModFinding>, finding: ModFinding) {
    let is_missing = finding.problem == ModFault::Missing;
    let same = |other: &&mut ModFinding| match is_missing {
        true => other.problem == ModFault::Missing && other.needs == finding.needs,
        false => {
            let mut one = finding.clone();
            one.asks.clone_from(&other.asks);
            **other == one
        }
    };
    let is_full = all.len() >= MOST_FOUND;
    match all.iter_mut().find(same) {
        Some(same) => same.adds(finding),
        // Nobody reads more of them, and a mod can ask for whatever it likes.
        None if is_full => {}
        None => all.push(finding),
    }
}

/// What a mod lacks.
fn missing(id: &str, one: &There, on: &[There], off: &[There]) -> ModFinding {
    let is_of_the_api = is_of_the_api(id);
    let whole = if is_of_the_api { FABRIC_API } else { id };
    let mods = vec![one.this.clone()];
    if let Some(host) = on.iter().find(|host| is_of_the_api && host.has(whole)) {
        // It is there, and is too old or too new to have this part.
        let mut finding = ModFinding::of(ModFault::OtherBuild, &host.this.name, mods);
        finding.file = Some(host.this.file.clone());
        finding.asks = vec![id.to_owned()];
        return finding;
    }
    let turned_off = off.iter().find(|host| host.has(whole));
    let name = match (turned_off, is_of_the_api) {
        (Some(host), _) => host.this.name.clone(),
        (None, true) => FABRIC_API_NAME.to_owned(),
        (None, false) => shown(id),
    };
    let mut finding = ModFinding::of(ModFault::Missing, &name, mods);
    finding.needs = vec![whole.to_owned()];
    match turned_off {
        Some(host) => finding.off = Some(host.this.file.clone()),
        None if is_of_the_api => finding.project = Some(FABRIC_API_PROJECT.to_owned()),
        None => {}
    }
    finding
}

/// Whether an ID is Fabric API or one of its parts: "fabric-rendering-v1".
fn is_of_the_api(id: &str) -> bool {
    let is_numbered = |id: &str| {
        let end = id.rsplit_once("-v").map(|(_, number)| number);
        end.is_some_and(|number| {
            !number.is_empty() && number.bytes().all(|sign| sign.is_ascii_digit())
        })
    };
    // That one is by somebody else.
    let is_other = id == "fabric-permissions-api-v0";
    ["fabric", FABRIC_API, "fabric-api-base"].contains(&id)
        || (id.starts_with("fabric-") && is_numbered(id) && !is_other)
}

/// The letters and digits of a name, by which an ID and the name of a project can be the same.
fn plain(name: &str) -> String {
    let signs = name.chars().filter(|sign| sign.is_alphanumeric());
    signs.flat_map(char::to_lowercase).collect()
}

impl Adder {
    /// What about the mods of an instance does not fit. `with_projects` asks the source as well which mods can be
    /// installed against it.
    pub async fn findings(
        &self,
        id: &str,
        with_projects: bool,
    ) -> crate::error::Result<Vec<ModFinding>> {
        let this = id.to_owned();
        let look = move |root: &Path| {
            let instance = instance::one(root, &this)?;
            // With a lockfile that is damaged nothing waits.
            let lock = Lock::read(&instance::folder_of(root, &this)?).unwrap_or_default();
            let mods = instance::mods_of(root, &this)?;
            let mut found = look(&mods, &instance, &lock.waiting);
            for one in &mut found {
                // Of a file that somebody has put in its place nobody knows other versions.
                let file = one.file.as_ref().map(|name| folder::one(&mods, name));
                let file = file.and_then(|file| file.ok().flatten());
                let entry = file.as_ref().and_then(|file| lock.mod_of(file));
                one.project = entry
                    .map(|entry| entry.project.clone())
                    .or(one.project.take());
            }
            Ok(found)
        };
        let mut found = on_the_disk(&self.root, look).await?;
        if with_projects {
            self.look_for_projects(id, &mut found).await?;
        }
        let mut all: Vec<ModFinding> = Vec::new();
        for finding in found {
            let is_same = |other: &&mut ModFinding| {
                finding.project.is_some()
                    && other.project == finding.project
                    && [finding.problem, other.problem] == [ModFault::Missing; 2]
            };
            // Two IDs can be in one file.
            match all.iter_mut().find(is_same) {
                Some(same) => same.adds(finding),
                None => all.push(finding),
            }
        }
        Ok(all)
    }

    /// Finds the projects of what is missing. Only one that the authors of the mod name on its page counts:
    /// anybody can give a project the ID of another mod as its name.
    async fn look_for_projects(
        &self,
        id: &str,
        found: &mut [ModFinding],
    ) -> crate::error::Result<()> {
        let is_open = |finding: &ModFinding| {
            finding.problem == ModFault::Missing
                && finding.off.is_none()
                && finding.project.is_none()
        };
        let open: Vec<&ModFinding> = found.iter().filter(|one| is_open(one)).collect();
        if open.is_empty() {
            return Ok(());
        }
        // How many a mod lacks, by its file.
        let mut lacks: HashMap<String, usize> = HashMap::new();
        for file in open.iter().flat_map(|one| &one.mods) {
            *lacks.entry(file.file.clone()).or_default() += 1;
        }
        let names: Vec<String> = lacks.keys().cloned().collect();
        let folder = instance::mods_of(&self.root, id)?;
        let hashes: HashMap<String, String> = on_the_disk(&folder, move |folder| {
            let files = names.into_iter();
            let files = files.filter_map(|name| Some((folder::one(folder, &name).ok()??, name)));
            Ok(files.map(|(file, name)| (name, file.sha512)).collect())
        })
        .await?;
        let asked: Vec<String> = hashes.values().cloned().collect();
        let builds = self.source.builds_of(&asked).await?;
        let there = self.there(id).await?;
        // The projects that each file needs and that are not there.
        let mut candidates: HashMap<&str, BTreeSet<String>> = HashMap::new();
        for (file, sha512) in &hashes {
            if let Some(build) = builds.get(sha512) {
                let needed = projects_needed(build, builds.values()).flatten();
                let needed = needed.filter(|one| !there.contains(one) && one != FABRIC_API_PROJECT);
                candidates.insert(file, needed.collect());
            }
        }
        let projects: BTreeSet<String> = candidates.values().flatten().cloned().collect();
        let mut known = HashMap::new();
        for project in projects {
            if let Some(details) = self.source.project(&project).await? {
                known.insert(project, details.project);
            }
        }
        for one in found.iter_mut().filter(|one| is_open(one)) {
            let wanted: Vec<String> = one.needs.iter().map(|id| plain(id)).collect();
            let project = one.mods.iter().find_map(|needing| {
                let all = candidates.get(needing.file.as_str())?;
                let is_it = |project: &&String| {
                    let known = known.get(*project);
                    known.is_some_and(|it| {
                        [&it.slug, &it.name]
                            .map(|name| plain(name))
                            .iter()
                            .any(|name| wanted.contains(name))
                    })
                };
                let is_only = all.len() == 1 && lacks.get(&needing.file) == Some(&1);
                let by_name = all.iter().find(is_it);
                by_name.or_else(|| all.first().filter(|_| is_only))
            });
            if let Some(project) = project.and_then(|project| known.get(project)) {
                one.other = on_one_line(&project.name);
                one.project = Some(project.id.clone());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests;
