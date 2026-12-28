//! Finds the mods with which the game would stop at its start: what each says about itself is held against
//! the others, the version of the game and the loader. A launch asks before the game starts, and so can anybody
//! else. What a mod says in a way that nobody knows is no finding.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use specta::Type;

use super::about::{About, shown};
use super::add::Adder;
use super::folder::{self, is_on};
use super::plan::projects_needed;
use super::version::{Version, allows};
use crate::error::Result;
use crate::event::LogLevel;
use crate::instance::{self, Instance};
use crate::meta::versions::Kind;
use crate::signs::on_one_line;
use crate::store::on_the_disk;

/// What is there without a file in the folder: the game, and what comes with the loader.
const GAME: &str = "minecraft";
const LOADER: [&str; 2] = ["fabricloader", "fabric-loader"];
/// The Java of a version is chosen by the launcher.
const NOT_CHECKED: [&str; 2] = ["java", "mixinextras"];

/// The library that nearly every mod needs. Mods name it, or one of the many parts that are packed into it.
const FABRIC_API: &str = "fabric-api";
const FABRIC_API_NAME: &str = "Fabric API";
const FABRIC_API_PROJECT: &str = "P7dR8mSH";

/// Something about the mods of an instance that keeps the game from starting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ModFinding {
    pub problem: ModFault,
    /// What the mod does not have or does not run with: the name of a mod, or a version of the game or the loader.
    pub other: String,
    /// The mods that it is about. The first is the one to turn off or to remove.
    pub mods: Vec<FaultyMod>,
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
    /// Both of `mods` have the same ID. The first is the older one.
    Twice,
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
    fn read(path: PathBuf) -> Option<Self> {
        let about = About::read(&path)?;
        let this = FaultyMod {
            file: path.file_name()?.to_string_lossy().into_owned(),
            name: about.name_in(&path),
            version: about.version(),
        };
        Some(Self {
            version: Version::read(&this.version),
            path,
            about,
            this,
        })
    }

    fn has(&self, id: &str) -> bool {
        self.about.ids().any(|own| own == id)
    }
}

/// Looks at the mods of an instance that are on. Without a loader nothing reads them. It blocks.
pub(crate) fn look(folder: &Path, instance: &Instance) -> Vec<Found> {
    let Some(loader) = &instance.loader else {
        return Vec::new();
    };
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = files
        .map(|entry| entry.path())
        .filter(|path| path.is_file());
    let (on, off): (Vec<PathBuf>, Vec<PathBuf>) = files.partition(|path| is_on(path));
    let mut on: Vec<There> = on.into_iter().filter_map(There::read).collect();
    on.retain(|one| !one.about.is_for_a_server());
    on.sort_by_cached_key(|one| (one.this.name.to_lowercase(), one.this.file.clone()));

    let mut found = twice(&on);
    let among = Among {
        // The versions of a snapshot have an order that only the loader knows.
        game: (instance.game.kind == Kind::Release)
            .then(|| Version::read(&instance.game.version))
            .flatten(),
        loader: Version::read(&loader.version),
        on: &on,
    };
    let mut lacking = Vec::new();
    for one in &on {
        for (id, asked) in &one.about.depends {
            match among.fits(id, asked) {
                Fit::Not(problem, other) => found.push((problem, other, vec![one])),
                Fit::Missing => lacking.push((id.as_str(), one)),
                Fit::Good => {}
            }
        }
        for (id, asked) in one.about.breaks() {
            found.extend(among.breaks(one, id, asked));
        }
    }
    let games = &instance.game.version;
    let found = found.into_iter().map(|(problem, other, mods)| Found {
        finding: ModFinding {
            problem,
            other: match problem {
                ModFault::OtherGame => games.clone(),
                ModFault::OtherLoader => loader.version.clone(),
                _ => other,
            },
            mods: mods.into_iter().map(|one| one.this.clone()).collect(),
            off: None,
            project: None,
        },
        needs: String::new(),
    });
    let mut all: Vec<Found> = Vec::new();
    for one in found.chain(missing(lacking, &on, off)) {
        // Of one library a mod can need several parts.
        if !all.contains(&one) {
            all.push(one);
        }
    }
    all
}

/// What is wrong, what stands against it, and the mods that it is about.
type Fault<'a> = (ModFault, String, Vec<&'a There>);

/// The mods of which another one has the ID as well. The newest is the one to keep.
fn twice(on: &[There]) -> Vec<Fault<'_>> {
    let mut by_id: HashMap<&str, Vec<&There>> = HashMap::new();
    for one in on {
        for id in one.about.ids().collect::<HashSet<_>>() {
            by_id.entry(id).or_default().push(one);
        }
    }
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for mut same in by_id.into_values().filter(|same| same.len() > 1) {
        same.sort_by_key(|one| (Reverse(&one.version), &one.this.file));
        let newest = same[0];
        for older in &same[1..] {
            if seen.insert((&newest.path, &older.path)) {
                found.push((
                    ModFault::Twice,
                    newest.this.name.clone(),
                    vec![*older, newest],
                ));
            }
        }
    }
    found.sort_by_key(|(_, _, mods)| &mods[0].this.file);
    found
}

/// What the mods are held against.
struct Among<'a> {
    game: Option<Version>,
    loader: Option<Version>,
    on: &'a [There],
}

enum Fit {
    /// Also when nobody can tell.
    Good,
    Not(ModFault, String),
    Missing,
}

impl<'a> Among<'a> {
    fn fits(&self, id: &str, asked: &Value) -> Fit {
        let is_not = |version: &Option<Version>| {
            version.as_ref().and_then(|version| allows(asked, version)) == Some(false)
        };
        if NOT_CHECKED.contains(&id) {
            return Fit::Good;
        }
        let (problem, other, version) = if id == GAME {
            (ModFault::OtherGame, "", &self.game)
        } else if LOADER.contains(&id) {
            (ModFault::OtherLoader, "", &self.loader)
        } else {
            let mut those = self.on.iter().filter(|one| one.has(id));
            let Some(first) = those.next() else {
                return Fit::Missing;
            };
            // Which one is there in the end is another finding.
            if those.next().is_some() {
                return Fit::Good;
            }
            (
                ModFault::OtherBuild,
                first.this.name.as_str(),
                &first.version,
            )
        };
        match is_not(version) {
            true => Fit::Not(problem, other.to_owned()),
            false => Fit::Good,
        }
    }

    fn breaks(&self, one: &'a There, id: &str, asked: &Value) -> Option<Fault<'a>> {
        let is_any = asked.as_str() == Some("*");
        let breaks = |version: &Option<Version>| {
            is_any || version.as_ref().and_then(|version| allows(asked, version)) == Some(true)
        };
        if id == GAME {
            return breaks(&self.game).then(|| (ModFault::OtherGame, String::new(), vec![one]));
        }
        if LOADER.contains(&id) {
            return breaks(&self.loader).then(|| (ModFault::OtherLoader, String::new(), vec![one]));
        }
        let is_it = |other: &&There| other.has(id) && other.path != one.path;
        let other = self.on.iter().find(is_it)?;
        breaks(&other.version).then(|| {
            (
                ModFault::Together,
                other.this.name.clone(),
                vec![one, other],
            )
        })
    }
}

/// What no mod in the folder is. It can be packed into one, which takes longer to find out.
fn missing(mut lacking: Vec<(&str, &There)>, on: &[There], off: Vec<PathBuf>) -> Vec<Found> {
    let mut hosts: Vec<&There> = on.iter().collect();
    hosts.sort_by_key(|one| !one.has(FABRIC_API));
    for host in hosts {
        if lacking.is_empty() {
            break;
        }
        let inside = host.about.inside(&host.path);
        if !inside.is_all {
            // Any of them can be in what cannot be read.
            return Vec::new();
        }
        lacking.retain(|(id, _)| !inside.ids.contains(*id));
    }
    if lacking.is_empty() {
        return Vec::new();
    }
    let off: Vec<There> = off
        .into_iter()
        .filter(|path| folder::mod_name(path).is_some())
        .filter_map(There::read)
        .collect();
    let mut found: Vec<Found> = Vec::new();
    for (id, one) in lacking {
        let is_of_the_api = is_of_the_api(id);
        let whole = if is_of_the_api { FABRIC_API } else { id };
        let host = on.iter().find(|host| is_of_the_api && host.has(whole));
        let turned_off = off.iter().find(|host| host.has(whole));
        let name = match (host.or(turned_off), is_of_the_api) {
            (Some(host), _) => host.this.name.clone(),
            (None, true) => FABRIC_API_NAME.to_owned(),
            (None, false) => shown(id),
        };
        let finding = ModFinding {
            // It is there, and is too old or too new to have this part.
            problem: match host {
                Some(_) => ModFault::OtherBuild,
                None => ModFault::Missing,
            },
            other: name,
            mods: vec![one.this.clone()],
            off: turned_off
                .filter(|_| host.is_none())
                .map(|host| host.this.file.clone()),
            project: None,
        };
        let needs = match host {
            Some(_) => String::new(),
            None => whole.to_owned(),
        };
        let same =
            |other: &&mut Found| finding.problem == ModFault::Missing && other.needs == needs;
        match found.iter_mut().find(same) {
            Some(other) if other.finding.mods.contains(&one.this) => {}
            Some(other) => other.finding.mods.push(one.this.clone()),
            None => found.push(Found { finding, needs }),
        }
    }
    found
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
    /// What keeps the game of an instance from starting, and which mods can be installed against it.
    pub async fn findings(&self, id: &str) -> Result<Vec<ModFinding>> {
        let this = id.to_owned();
        let look = move |root: &Path| {
            let instance = instance::one(root, &this)?;
            Ok(look(&instance::mods_of(root, &this)?, &instance))
        };
        let mut found = on_the_disk(&self.root, look).await?;
        for one in &mut found {
            if one.needs == FABRIC_API && one.finding.off.is_none() {
                one.finding.project = Some(FABRIC_API_PROJECT.to_owned());
            }
        }
        if let Err(error) = self.look_for_projects(id, &mut found).await {
            let line = format!("nobody says where the missing mods of {id:?} are: {error}");
            self.out.log(LogLevel::Warning, line);
        }
        let mut all: Vec<ModFinding> = Vec::new();
        for Found { finding, .. } in found {
            let is_same = |other: &&mut ModFinding| {
                finding.project.is_some() && other.project == finding.project
            };
            // Two IDs can be in one file.
            match all.iter_mut().find(is_same) {
                Some(same) => {
                    let new = finding.mods.into_iter();
                    let new: Vec<_> = new.filter(|one| !same.mods.contains(one)).collect();
                    same.mods.extend(new);
                }
                None => all.push(finding),
            }
        }
        Ok(all)
    }

    /// Finds the projects of what is missing. Only one that the authors of the mod name on its page counts:
    /// anybody can give a project the ID of another mod as its name.
    async fn look_for_projects(&self, id: &str, found: &mut [Found]) -> Result<()> {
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
