//! Finds the mods that do not fit, most of which stop the game at its start: what each says about itself is held against
//! the others, the version of the game and the loader. A launch asks before the game starts, and so can anybody
//! else. What a mod says in a way that nobody knows is no finding.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use specta::Type;

use super::about::{About, Packed, Unreadable, shown};
use super::add::Adder;
use super::change::ModChange;
use super::folder;
use super::lock::{Lock, Waiting};
use super::plan::projects_needed;
use super::version::{Version, allows};
use crate::instance::{self, Instance};
use crate::meta::versions::Kind;
use crate::signs::on_one_line;
use crate::store::on_the_disk;

/// What is there without a file in the folder: the game, and what comes with the loader.
const GAME: &str = "minecraft";
const LOADER: &str = "fabricloader";
/// The Java of a version is chosen by the launcher.
const NOT_CHECKED: [&str; 2] = ["java", "mixinextras"];

/// The library that nearly every mod needs. Mods name it, or one of the many parts that are packed into it.
const FABRIC_API: &str = "fabric-api";
const FABRIC_API_NAME: &str = "Fabric API";
const FABRIC_API_PROJECT: &str = "P7dR8mSH";

/// How many of the things that a mod asks for are looked at, and how many findings there are. The mods with the most
/// ask for some 60.
const MOST_ASKED: usize = 500;
const MOST_FOUND: usize = 100;

/// Something about the mods of an instance that does not fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModFinding {
    pub problem: ModFault,
    /// What the mod does not have or does not run with: the name of a mod, or a version of the game or the loader.
    pub other: String,
    /// The mods that it is about. The first is the one to turn off or to remove.
    pub mods: Vec<FaultyMod>,
    /// Whether any of them would do as well, because nobody can tell which one the player wants.
    pub is_either: bool,
    /// The file of the mod that is missing, when it is there and off.
    pub off: Option<String>,
    /// The project of the mod that is missing, when the launcher knows where it is.
    pub project: Option<String>,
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
    /// Two files of the same mod. The game takes one of them, and starts.
    Twice,
    /// Two mods of which one stands for the other. The game takes one of them, and starts.
    SameId,
}

impl ModFault {
    /// Whether the game stops at its start because of it.
    pub(crate) fn stops_the_game(self) -> bool {
        !matches!(self, Self::Twice | Self::SameId)
    }
}

impl ModFinding {
    fn of(problem: ModFault, other: &str, mods: Vec<FaultyMod>) -> Self {
        Self {
            problem,
            other: other.to_owned(),
            mods,
            is_either: false,
            off: None,
            project: None,
        }
    }

    fn adds(&mut self, mods: Vec<FaultyMod>) {
        for one in mods {
            if !self.mods.contains(&one) {
                self.mods.push(one);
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

/// A finding, and what the launcher needs to look for a fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub finding: ModFinding,
    /// The ID of what is missing, as the mods write it.
    needs: String,
}

/// A mod of the folder.
struct There {
    path: PathBuf,
    about: About,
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
            path,
            about,
            this,
        }))
    }

    fn has(&self, id: &str) -> bool {
        self.about.ids().any(|own| own == id)
    }
}

/// Looks at the mods of an instance as they will be at the next start of its game: `waiting` is what happens to
/// them when a game that runs has ended. Without a loader nothing reads them. It blocks.
///
/// Of all mods with the same ID the loader takes one, whichever fits, also one that is packed into another. So a
/// mod lacks something only when none of them will do. The table in the tests has what the real one does.
pub(crate) fn look(folder: &Path, instance: &Instance, waiting: &[Waiting]) -> Vec<Found> {
    let Some(loader) = &instance.loader else {
        return Vec::new();
    };
    let files = files_in(folder, waiting);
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
    let (servers, on): (Vec<There>, Vec<There>) =
        on.into_iter().partition(|one| one.about.is_for_a_server());
    let groups = groups_of(&on);
    let mut among = Among {
        // The versions of a snapshot have an order that only the loader knows.
        game: (instance.game.kind == Kind::Release)
            .then(|| Version::read(&instance.game.version))
            .flatten(),
        loader: Version::read(&loader.version),
        on: &on,
        servers: &servers,
        packed: Vec::new(),
    };
    let mut judged = among.judge(&groups);
    // To look into the mods takes longer, and is of use only when something is not there otherwise.
    if judged
        .iter()
        .any(|group| group.wrongs.iter().any(Wrong::is_about_mods))
    {
        for one in &on {
            let inside = one.about.inside(&one.path);
            is_all &= inside.is_all;
            if !is_all {
                break;
            }
            among.packed.extend(inside.mods);
        }
        judged = among.judge(&groups);
        if !is_all {
            // What is not there can be in what cannot be read.
            for group in &mut judged {
                group.wrongs.retain(|wrong| !wrong.is_about_mods());
            }
        }
    }
    let versions = [&instance.game.version, &loader.version];
    in_words(&judged, &on, &off, versions)
}

/// The mods in the folder, and whether each will be on.
fn files_in(folder: &Path, waiting: &[Waiting]) -> Vec<(PathBuf, bool)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = files
        .map(|entry| entry.path())
        .filter(|path| path.is_file());
    let files = files.filter_map(|path| {
        let (_, is_on) = folder::mod_name(&path)?;
        let name = path.file_name()?.to_string_lossy();
        let waits = waiting.iter().find(|one| one.file == name);
        match waits.map(|one| one.change) {
            Some(ModChange::Remove) => None,
            Some(ModChange::TurnOn) => Some((path, true)),
            Some(ModChange::TurnOff) => Some((path, false)),
            Some(ModChange::Keep) | None => Some((path, is_on)),
        }
    });
    files.collect()
}

/// The mods that count as the same one, because they share an ID. The loader takes one of each.
fn groups_of(on: &[There]) -> Vec<Vec<&There>> {
    let mut groups: Vec<Vec<&There>> = Vec::new();
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for one in on {
        let theirs: BTreeSet<usize> = one
            .about
            .ids()
            .filter_map(|id| by_id.get(id).copied())
            .collect();
        let mut theirs = theirs.into_iter();
        let at = theirs.next().unwrap_or(groups.len());
        if at == groups.len() {
            groups.push(Vec::new());
        }
        groups[at].push(one);
        for other in theirs {
            let moved = std::mem::take(&mut groups[other]);
            groups[at].extend(moved);
            for group in by_id.values_mut().filter(|group| **group == other) {
                *group = at;
            }
        }
        for id in one.about.ids() {
            by_id.insert(id, at);
        }
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// What is wrong with a mod.
enum Wrong<'a> {
    Game,
    Loader,
    /// None of the mods with this ID is there.
    Lacks(&'a str),
    /// None of them has a version that will do. This is one of them.
    Build(String),
    Together(&'a There),
}

impl Wrong<'_> {
    /// Whether it can be different when more mods are known.
    fn is_about_mods(&self) -> bool {
        !matches!(self, Self::Game | Self::Loader)
    }
}

/// The mods with one ID.
struct Group<'a> {
    /// The one that the loader takes, as far as it can be told, and the others.
    best: &'a There,
    others: Vec<Other<'a>>,
    /// What is wrong with the best one. When it has nothing, the loader takes it.
    wrongs: Vec<Wrong<'a>>,
}

struct Other<'a> {
    this: &'a There,
    /// Whether nobody can tell which of the two is the better one.
    is_equal: bool,
}

/// What the mods are held against.
struct Among<'a> {
    game: Option<Version>,
    loader: Option<Version>,
    on: &'a [There],
    servers: &'a [There],
    packed: Vec<Packed>,
}

impl<'a> Among<'a> {
    fn judge(&self, groups: &[Vec<&'a There>]) -> Vec<Group<'a>> {
        let groups = groups.iter();
        groups.filter_map(|group| self.judge_one(group)).collect()
    }

    fn judge_one(&self, group: &[&'a There]) -> Option<Group<'a>> {
        let mut all: Vec<_> = group
            .iter()
            .map(|one| (*one, self.wrongs_of(one)))
            .collect();
        // One that fits comes before one that does not, and then the newer one.
        all.sort_by_key(|(one, wrongs)| {
            (!wrongs.is_empty(), Reverse(&one.version), &one.this.file)
        });
        let mut all = all.into_iter();
        let (best, wrongs) = all.next()?;
        let others = all.map(|(one, its)| {
            let is_as_good = its.is_empty() == wrongs.is_empty();
            let is_older = one.version.is_some() && one.version < best.version;
            let is_a_copy =
                one.about.is_the_same_as(&best.about) && one.this.version == best.this.version;
            Other {
                this: one,
                is_equal: is_as_good && !is_older && !is_a_copy,
            }
        });
        let others = others.collect();
        Some(Group {
            best,
            others,
            wrongs,
        })
    }

    fn wrongs_of(&self, one: &'a There) -> Vec<Wrong<'a>> {
        let depends = one.about.depends.iter().take(MOST_ASKED);
        let depends = depends.filter_map(|(id, asked)| self.lacks(id, asked));
        let breaks = one.about.breaks().take(MOST_ASKED);
        let breaks = breaks.filter_map(|(id, asked)| self.breaks(one, id, asked));
        depends.chain(breaks).collect()
    }

    /// The versions of everything with this ID, and the name of one that the player has put there.
    fn those(&self, id: &str) -> (Vec<Option<&Version>>, Option<String>) {
        let files = self.on.iter().chain(self.servers);
        let files: Vec<&There> = files.filter(|one| one.has(id)).collect();
        let packed = self
            .packed
            .iter()
            .filter(|one| one.ids.iter().any(|own| own == id));
        let packed: Vec<&Packed> = packed.collect();
        let name = files.first().map(|one| one.this.name.clone());
        let name = name.or_else(|| Some(packed.first()?.name.clone()));
        let versions = files.iter().map(|one| one.version.as_ref());
        let versions = versions.chain(packed.iter().map(|one| one.version.as_ref()));
        (versions.collect(), name)
    }

    fn lacks(&self, id: &'a str, asked: &Value) -> Option<Wrong<'a>> {
        // Without a version that can be read nobody can tell.
        let is_wrong = |version: Option<&Version>| {
            version.and_then(|version| allows(asked, version)) == Some(false)
        };
        if NOT_CHECKED.contains(&id) {
            return None;
        }
        if id == GAME {
            return is_wrong(self.game.as_ref()).then_some(Wrong::Game);
        }
        if id == LOADER {
            return is_wrong(self.loader.as_ref()).then_some(Wrong::Loader);
        }
        let (versions, name) = self.those(id);
        let Some(name) = name else {
            return Some(Wrong::Lacks(id));
        };
        versions
            .into_iter()
            .all(is_wrong)
            .then_some(Wrong::Build(name))
    }

    fn breaks(&self, one: &'a There, id: &str, asked: &Value) -> Option<Wrong<'a>> {
        let is_broken = |version: Option<&Version>| {
            asked.as_str() == Some("*")
                || version.and_then(|version| allows(asked, version)) == Some(true)
        };
        if id == GAME {
            return is_broken(self.game.as_ref()).then_some(Wrong::Game);
        }
        if id == LOADER {
            return is_broken(self.loader.as_ref()).then_some(Wrong::Loader);
        }
        // The loader leaves out one that is only packed into another.
        let other = self.on.iter().find(|other| other.has(id))?;
        let is_itself = other.path == one.path;
        let (versions, _) = self.those(id);
        (!is_itself && versions.into_iter().all(is_broken)).then_some(Wrong::Together(other))
    }
}

/// What the player gets to know.
fn in_words(
    judged: &[Group],
    on: &[There],
    off: &[There],
    [game, loader]: [&String; 2],
) -> Vec<Found> {
    let mut all: Vec<Found> = Vec::new();
    let mut pairs = HashSet::new();
    for group in judged {
        let best = group.best;
        for Other { this, is_equal } in &group.others {
            let problem = match this.about.is_the_same_as(&best.about) {
                true => ModFault::Twice,
                false => ModFault::SameId,
            };
            let mods = vec![this.this.clone(), best.this.clone()];
            let mut finding = ModFinding::of(problem, &best.this.name, mods);
            finding.is_either = *is_equal;
            put(&mut all, finding, "");
        }
        let one = || vec![best.this.clone()];
        for wrong in &group.wrongs {
            match wrong {
                Wrong::Game => put(
                    &mut all,
                    ModFinding::of(ModFault::OtherGame, game, one()),
                    "",
                ),
                Wrong::Loader => {
                    put(
                        &mut all,
                        ModFinding::of(ModFault::OtherLoader, loader, one()),
                        "",
                    );
                }
                Wrong::Build(name) => {
                    put(
                        &mut all,
                        ModFinding::of(ModFault::OtherBuild, name, one()),
                        "",
                    );
                }
                Wrong::Together(other) => {
                    // Each can say it of the other.
                    let mut pair = [&best.path, &other.path];
                    pair.sort();
                    if pairs.insert(pair) {
                        let mods = vec![best.this.clone(), other.this.clone()];
                        let mut finding =
                            ModFinding::of(ModFault::Together, &other.this.name, mods);
                        finding.is_either = true;
                        put(&mut all, finding, "");
                    }
                }
                Wrong::Lacks(id) => {
                    let (finding, needs) = missing(id, best, on, off);
                    put(&mut all, finding, needs);
                }
            }
        }
    }
    all
}

/// Adds a finding, unless it is there. All mods that lack the same are one.
fn put(all: &mut Vec<Found>, finding: ModFinding, needs: &str) {
    let is_missing = finding.problem == ModFault::Missing;
    let same = |other: &&mut Found| match is_missing {
        true => other.finding.problem == ModFault::Missing && other.needs == needs,
        false => other.finding == finding,
    };
    let is_full = all.len() >= MOST_FOUND;
    match all.iter_mut().find(same) {
        Some(same) => same.finding.adds(finding.mods),
        // Nobody reads more of them, and a mod can ask for whatever it likes.
        None if is_full => {}
        None => all.push(Found {
            finding,
            needs: needs.to_owned(),
        }),
    }
}

/// What a mod lacks, and the ID by which to look for it.
fn missing<'a>(id: &'a str, one: &There, on: &[There], off: &[There]) -> (ModFinding, &'a str) {
    let is_of_the_api = is_of_the_api(id);
    let whole = if is_of_the_api { FABRIC_API } else { id };
    let mods = vec![one.this.clone()];
    if let Some(host) = on.iter().find(|host| is_of_the_api && host.has(whole)) {
        // It is there, and is too old or too new to have this part.
        return (
            ModFinding::of(ModFault::OtherBuild, &host.this.name, mods),
            "",
        );
    }
    let turned_off = off.iter().find(|host| host.has(whole));
    let name = match (turned_off, is_of_the_api) {
        (Some(host), _) => host.this.name.clone(),
        (None, true) => FABRIC_API_NAME.to_owned(),
        (None, false) => shown(id),
    };
    let mut finding = ModFinding::of(ModFault::Missing, &name, mods);
    match turned_off {
        Some(host) => finding.off = Some(host.this.file.clone()),
        None if is_of_the_api => finding.project = Some(FABRIC_API_PROJECT.to_owned()),
        None => {}
    }
    (finding, whole)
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
            Ok(look(
                &instance::mods_of(root, &this)?,
                &instance,
                &lock.waiting,
            ))
        };
        let mut found = on_the_disk(&self.root, look).await?;
        if with_projects {
            self.look_for_projects(id, &mut found).await?;
        }
        let mut all: Vec<ModFinding> = Vec::new();
        for Found { finding, .. } in found {
            let is_same = |other: &&mut ModFinding| {
                finding.project.is_some() && other.project == finding.project
            };
            // Two IDs can be in one file.
            match all.iter_mut().find(is_same) {
                Some(same) => same.adds(finding.mods),
                None => all.push(finding),
            }
        }
        Ok(all)
    }

    /// Finds the projects of what is missing. Only one that the authors of the mod name on its page counts:
    /// anybody can give a project the ID of another mod as its name.
    async fn look_for_projects(&self, id: &str, found: &mut [Found]) -> crate::error::Result<()> {
        let is_open = |one: &Found| {
            let finding = &one.finding;
            finding.problem == ModFault::Missing
                && finding.off.is_none()
                && finding.project.is_none()
        };
        let open: Vec<&Found> = found.iter().filter(|one| is_open(one)).collect();
        if open.is_empty() {
            return Ok(());
        }
        // How many a mod lacks, by its file.
        let mut lacks: HashMap<String, usize> = HashMap::new();
        for file in open.iter().flat_map(|one| &one.finding.mods) {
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
            let wanted = plain(&one.needs);
            let project = one.finding.mods.iter().find_map(|needing| {
                let all = candidates.get(needing.file.as_str())?;
                let is_it = |project: &&String| {
                    let known = known.get(*project);
                    known.is_some_and(|it| {
                        [&it.slug, &it.name]
                            .map(|name| plain(name))
                            .contains(&wanted)
                    })
                };
                let is_only = all.len() == 1 && lacks.get(&needing.file) == Some(&1);
                let by_name = all.iter().find(is_it);
                by_name.or_else(|| all.first().filter(|_| is_only))
            });
            if let Some(project) = project.and_then(|project| known.get(project)) {
                one.finding.other = on_one_line(&project.name);
                one.finding.project = Some(project.id.clone());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
