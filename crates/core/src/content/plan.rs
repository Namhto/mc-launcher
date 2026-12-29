//! What comes into an instance with a mod: the mods that it needs, through the whole chain, and what does not
//! go together. It is worked out from what the source says and from the mods that are there. Nothing is
//! fetched or changed here.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::mem::discriminant;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::lock::is_mod_name;
use super::{Build, DependencyKind, Fits, Source, Stage, side_by_side};
use crate::error::{Error, ErrorCode, Result};
use crate::signs::on_one_line;
use crate::text::{fill, say};

/// How many mods the source is asked about for one, at most. The largest chains there are have about ten.
const MOST: usize = 64;

/// A mod in the folder of the instance that the source knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Present {
    pub file: PathBuf,
    /// Whether the loader loads it.
    pub is_on: bool,
    /// Its name, when it is known without the source.
    pub name: Option<String>,
    pub build: Build,
    /// Whether this build takes the place of another one now.
    pub is_new: bool,
}

/// What has to happen so that a mod works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The project of the mod that the player chose.
    pub wanted: String,
    pub name: String,
    /// What happens, in this order: a mod comes after those that it needs, so the chosen one is the last. Of
    /// two that need each other, one has to be the first.
    pub steps: Vec<Step>,
    pub problems: Vec<ModProblem>,
}

/// One mod that something happens with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub project: String,
    pub name: String,
    /// The project that needs it first. The chosen mod has none.
    pub by: Option<String>,
    pub what: What,
    /// Its place in the order that the player reads. What the chosen mod needs itself comes first.
    found: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    Fetch(Box<Build>),
    /// The file that is there and turned off, and what it is.
    TurnOn(PathBuf, Box<Build>),
}

/// The same for the player, before anything is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModPlan {
    /// The name of the mod that the player chose.
    pub name: String,
    /// The names of the mods that come along because they are needed.
    pub brings: Vec<String>,
    /// The names of those that are there and are turned on again.
    pub turns_on: Vec<String>,
    /// What the player has to decide first.
    pub problems: Vec<ModProblem>,
    /// The mod is there, and so is all of what it needs that can be had.
    pub is_there: bool,
}

/// A mod as a problem names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct NamedMod {
    /// By this the launcher tells it apart.
    pub project: String,
    /// This is for the player alone: two mods can have the same.
    pub name: String,
}

/// Why a mod may not work once it is added. `Incompatible`: one of the two says that it does not run with the
/// other. `Unfinished`: a mod that is needed has only a beta or an alpha. `Missing`: it has no build that fits.
/// `Gone`: it is gone from the source, which does not say its name either, and its project only when the mod that
/// needs it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ModProblem {
    Incompatible {
        one: NamedMod,
        other: NamedMod,
    },
    Unfinished {
        needed: NamedMod,
        stage: Stage,
    },
    Missing {
        needed: NamedMod,
        needed_by: NamedMod,
    },
    Gone {
        project: Option<String>,
        needed_by: NamedMod,
    },
}

impl ModProblem {
    /// Whether both say the same about the same projects, whatever they are called.
    pub fn is_the_same_as(&self, other: &Self) -> bool {
        discriminant(self) == discriminant(other) && self.is_about() == other.is_about()
    }

    fn is_about(&self) -> ([Option<&str>; 2], Option<Stage>) {
        match self {
            Self::Incompatible { one, other } => ([Some(&one.project), Some(&other.project)], None),
            Self::Unfinished { needed, stage } => ([Some(&needed.project), None], Some(*stage)),
            Self::Missing { needed, needed_by } => {
                ([Some(&needed.project), Some(&needed_by.project)], None)
            }
            Self::Gone { project, needed_by } => {
                ([project.as_deref(), Some(&needed_by.project)], None)
            }
        }
    }
}

impl Plan {
    pub fn is_nothing(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn for_the_player(self) -> ModPlan {
        ModPlan {
            name: self.name.clone(),
            brings: self.others(|what| matches!(what, What::Fetch(_))),
            turns_on: self.others(|what| matches!(what, What::TurnOn(..))),
            is_there: self.is_nothing(),
            problems: self.problems,
        }
    }

    /// The names of all but the chosen one that this happens with.
    pub fn others(&self, is_meant: impl Fn(&What) -> bool) -> Vec<String> {
        let others = self.steps.iter();
        let mut others: Vec<&Step> = others
            .filter(|one| one.project != self.wanted && is_meant(&one.what))
            .collect();
        others.sort_by_key(|one| one.found);
        others.into_iter().map(|one| one.name.clone()).collect()
    }
}

/// A mod that somebody needs: the project, or a build of it, or both.
struct Need {
    project: Option<String>,
    build: Option<String>,
    /// The project that needs it. The one that the player chose is needed by nobody.
    by: Option<String>,
}

impl Need {
    /// Its project, or nothing when the source does not have the build any more.
    fn project_in(&self, of_builds: &HashMap<String, Option<String>>) -> Option<String> {
        let of_build = || of_builds.get(self.build.as_ref()?)?.clone();
        self.project.clone().or_else(of_build)
    }
}

/// What a mod really needs, once it is settled which build of each comes. Another build that was looked at
/// before may have needed more.
#[derive(Default)]
struct Chain {
    /// One comes after those that it needs. Each has the first that needs it beside it.
    order: Vec<(String, Option<String>)>,
    /// The projects that cannot be had, each with the first that needs it.
    lacks: Vec<(String, String)>,
    /// Those that need a build which is gone.
    gone: Vec<String>,
}

impl Chain {
    fn of(
        first: Need,
        chosen: &HashMap<String, Chosen>,
        of_builds: &HashMap<String, Option<String>>,
    ) -> Self {
        enum Visit {
            Enter(Need),
            Leave(String, Option<String>),
        }
        let mut chain = Self::default();
        let mut seen = HashSet::new();
        let mut next = vec![Visit::Enter(first)];
        while let Some(visit) = next.pop() {
            let need = match visit {
                Visit::Enter(need) => need,
                Visit::Leave(project, by) => {
                    chain.order.push((project, by));
                    continue;
                }
            };
            let by = need.by.clone().unwrap_or_default();
            let Some(project) = need.project_in(of_builds) else {
                if !chain.gone.contains(&by) {
                    chain.gone.push(by);
                }
                continue;
            };
            if !seen.insert(project.clone()) {
                continue;
            }
            let Some(one) = chosen.get(&project) else {
                chain.lacks.push((project, by));
                continue;
            };
            next.push(Visit::Leave(project, need.by));
            let needs: Vec<Need> = needs_of(&one.build).collect();
            next.extend(needs.into_iter().rev().map(Visit::Enter));
        }
        chain
    }
}

/// Counts what the source is asked about, before it is asked.
fn count(looked_up: &mut usize, wanted: &str) -> Result<()> {
    *looked_up += 1;
    if *looked_up <= MOST {
        return Ok(());
    }
    let detail = format!("{wanted:?} needs more than {MOST} mods");
    Err(Error::new(
        ErrorCode::WrongContent,
        say("mods.too-many"),
        detail,
    ))
}

/// A mod that will be there.
struct Chosen {
    build: Build,
    from: From,
}

enum From {
    /// It is there already. The file is one that has to be turned on.
    Folder(Option<PathBuf>),
    /// It is fetched. These are all builds that fit.
    Source { all: Vec<Build>, is_named: bool },
}

/// What a source says about a mod that is not there.
struct Looked {
    need: Need,
    project: String,
    name: Option<String>,
    builds: Vec<Build>,
}

/// Works out what the mod with this project needs in an instance that has these.
pub(crate) async fn plan(
    source: Arc<dyn Source>,
    fits: &Fits,
    wanted: &str,
    present: Vec<Present>,
) -> Result<Plan> {
    let mut there: HashMap<String, Present> = HashMap::new();
    for one in present {
        // Of two files of one mod, the one that is loaded counts.
        let before = there.get(&one.build.project);
        if before.is_none_or(|before| !before.is_on) {
            there.insert(one.build.project.clone(), one);
        }
    }

    let names = there.iter();
    let names = names.filter_map(|(project, one)| Some((project.clone(), one.name.clone()?)));
    let mut names: HashMap<String, String> = names.collect();
    let mut chosen: HashMap<String, Chosen> = HashMap::new();
    // The projects in the order they were found, which is the one that the player reads them in.
    let mut found: Vec<String> = Vec::new();
    // Those that are not there and cannot be had, with the name when the source still has one.
    let mut lacking: HashMap<String, Option<String>> = HashMap::new();
    // The projects of the builds that were named alone. One that is gone has none.
    let mut of_builds: HashMap<String, Option<String>> = HashMap::new();
    let mut looked_up = 0;
    let first = || Need {
        project: Some(wanted.to_owned()),
        build: None,
        by: None,
    };
    let mut next = vec![first()];
    while !next.is_empty() {
        let mut unknown: Vec<(String, Need)> = Vec::new();
        for need in std::mem::take(&mut next) {
            if let (None, Some(build)) = (&need.project, &need.build)
                && !of_builds.contains_key(build)
            {
                count(&mut looked_up, wanted)?;
                let project = source.build(build).await?.map(|build| build.project);
                of_builds.insert(build.clone(), project);
            }
            let Some(project) = need.project_in(&of_builds) else {
                continue;
            };
            if let Some(chosen) = chosen.get_mut(&project) {
                if chosen.is_better_as(need.build.as_deref()) {
                    next.extend(needs_of(&chosen.build));
                }
            } else if let Some(there) = there.get(&project) {
                next.extend(needs_of(&there.build));
                found.push(project.clone());
                let file = (!there.is_on).then(|| there.file.clone());
                chosen.insert(
                    project,
                    Chosen {
                        build: there.build.clone(),
                        from: From::Folder(file),
                    },
                );
            } else if let Some((_, before)) = unknown.iter_mut().find(|(one, _)| *one == project) {
                before.build = before.build.take().or(need.build);
            } else if !lacking.contains_key(&project) {
                count(&mut looked_up, wanted)?;
                unknown.push((project, need));
            }
        }
        for looked in look(&source, fits, unknown).await? {
            if let Some(name) = &looked.name {
                names.insert(looked.project.clone(), name.clone());
            }
            let Some(one) = Chosen::of(&looked) else {
                lacking.insert(looked.project, looked.name);
                continue;
            };
            next.extend(needs_of(&one.build));
            found.push(looked.project.clone());
            chosen.insert(looked.project, one);
        }
    }
    let Chain { order, lacks, gone } = Chain::of(first(), &chosen, &of_builds);
    chosen.retain(|project, _| order.iter().any(|(one, _)| one == project));

    // What does not go together, of all that will be loaded.
    let mut loaded: HashMap<&str, &Build> = HashMap::new();
    let on = there.values().filter(|one| one.is_on);
    loaded.extend(on.map(|one| (one.build.project.as_str(), &one.build)));
    loaded.extend(
        chosen
            .values()
            .map(|one| (one.build.project.as_str(), &one.build)),
    );
    let is_new = |project: &str| {
        chosen.get(project).is_some_and(Chosen::is_a_change)
            || there.get(project).is_some_and(|one| one.is_new)
    };
    let mut against: BTreeSet<(String, String)> = BTreeSet::new();
    for build in loaded.values() {
        for other in against_of(build, &loaded) {
            if is_new(&build.project) || is_new(other) {
                let mut two = [build.project.clone(), other.to_owned()];
                two.sort();
                against.insert(two.into());
            }
        }
    }

    // Those that were there have no name yet.
    let wanted = wanted.to_owned();
    let turned_on = order.iter().map(|(project, _)| project);
    let turned_on = turned_on.filter(|project| is_new(project));
    let nameless: BTreeSet<&String> = turned_on
        .chain([&wanted])
        .chain(against.iter().flat_map(|(one, other)| [one, other]))
        .chain(lacks.iter().map(|(_, by)| by))
        .chain(&gone)
        .filter(|project| !project.is_empty() && !names.contains_key(*project))
        .collect();
    let nameless: Vec<String> = nameless.into_iter().cloned().collect();
    let asked = Arc::clone(&source);
    let named = side_by_side(nameless, move |project| {
        let source = Arc::clone(&asked);
        async move { Ok((name_of(&source, &project).await?, project)) }
    });
    for (name, project) in named.await? {
        // The ID leads to its page, and is better than nothing.
        names.insert(project.clone(), name.unwrap_or(project));
    }
    let name_of = |project: &String| names.get(project).unwrap_or(project).clone();
    let named = |project: &String| NamedMod {
        project: project.clone(),
        name: name_of(project),
    };

    if let Some(name) = lacking.get(&wanted) {
        let message = match name {
            Some(name) => fill("mods.no-build", &[("name", name)]),
            None => say("mods.gone"),
        };
        return Err(Error::new(ErrorCode::Unavailable, message, wanted));
    }

    let mut problems = Vec::new();
    for (one, other) in &against {
        problems.push(ModProblem::Incompatible {
            one: named(one),
            other: named(other),
        });
    }
    for (project, by) in lacks {
        let needed_by = named(&by);
        problems.push(match lacking.remove(&project).flatten() {
            Some(name) => ModProblem::Missing {
                needed: NamedMod { project, name },
                needed_by,
            },
            None => ModProblem::Gone {
                project: Some(project),
                needed_by,
            },
        });
    }
    let needed_by = |by: &String| ModProblem::Gone {
        project: None,
        needed_by: named(by),
    };
    problems.extend(gone.iter().map(needed_by));
    let mut steps = Vec::new();
    for (project, by) in order {
        let Some(Chosen { build, from }) = chosen.remove(&project) else {
            continue;
        };
        let name = name_of(&project);
        let what = match from {
            From::Folder(None) => continue,
            From::Folder(Some(file)) => What::TurnOn(file, Box::new(build)),
            From::Source { all, .. } => {
                // One that a mod names is what its author wants, also when there is a release.
                let has_release = all.iter().any(|build| build.stage == Stage::Release);
                if !has_release && project != wanted {
                    let (needed, stage) = (named(&project), build.stage);
                    problems.push(ModProblem::Unfinished { needed, stage });
                }
                What::Fetch(Box::new(build))
            }
        };
        steps.push(Step {
            found: found.iter().position(|one| *one == project).unwrap_or(0),
            project,
            name,
            by,
            what,
        });
    }
    Ok(Plan {
        name: name_of(&wanted),
        wanted,
        steps,
        problems,
    })
}

impl Chosen {
    /// The build to fetch. That is the one that whoever needs it names, and otherwise the best.
    fn of(looked: &Looked) -> Option<Self> {
        let named = looked.need.build.as_deref();
        let named = named.and_then(|id| looked.builds.iter().find(|build| build.id == id));
        Some(Self {
            build: named.or_else(|| best(&looked.builds))?.clone(),
            from: From::Source {
                all: looked.builds.clone(),
                is_named: named.is_some(),
            },
        })
    }

    /// Takes the build that another mod names, when nobody has named one yet or this one is newer. The answer
    /// says whether it is another build now. What is there stays as it is.
    fn is_better_as(&mut self, named: Option<&str>) -> bool {
        let From::Source { all, is_named } = &mut self.from else {
            return false;
        };
        let named = named.and_then(|id| all.iter().find(|build| build.id == id));
        let Some(named) = named else {
            return false;
        };
        if *is_named && named.published <= self.build.published {
            return false;
        }
        *is_named = true;
        let is_another = named.id != self.build.id;
        self.build = named.clone();
        is_another
    }

    /// Whether it is not loaded yet.
    fn is_a_change(&self) -> bool {
        !matches!(self.from, From::Folder(None))
    }
}

/// The newest of the most finished builds. They come with the newest first.
fn best(builds: &[Build]) -> Option<&Build> {
    let stage = builds.iter().map(|build| build.stage).max()?;
    builds.iter().find(|build| build.stage == stage)
}

fn needs_of(build: &Build) -> impl Iterator<Item = Need> {
    let required = build.needs.iter();
    let required = required.filter(|need| need.kind == DependencyKind::Required);
    required.map(|need| Need {
        project: need.project.clone(),
        build: need.build.clone(),
        by: Some(build.project.clone()),
    })
}

/// The projects that a build needs. It can name another build alone, and nobody says here whose that is when it is
/// not among `all`.
pub(super) fn projects_needed<'a>(
    build: &Build,
    all: impl Iterator<Item = &'a Build> + Clone,
) -> impl Iterator<Item = Option<String>> {
    needs_of(build).map(move |need| {
        let is_it = |other: &&Build| Some(&other.id) == need.build.as_ref();
        let by_build = || all.clone().find(is_it).map(|one| one.project.clone());
        need.project.clone().or_else(by_build)
    })
}

/// The projects among these that a build does not run with.
fn against_of<'a>(build: &'a Build, loaded: &'a HashMap<&str, &Build>) -> Vec<&'a str> {
    let refused = build.needs.iter();
    let refused = refused.filter(|need| need.kind == DependencyKind::Incompatible);
    let mut projects = Vec::new();
    for need in refused {
        let is_meant = |other: &&&Build| {
            let is_project = need.project.as_ref().is_none_or(|id| *id == other.project);
            let is_build = need.build.as_ref().is_none_or(|id| *id == other.id);
            is_project && is_build && other.project != build.project
        };
        let meant = loaded.values().filter(is_meant);
        projects.extend(meant.map(|other| other.project.as_str()));
    }
    projects
}

/// Asks for the names and the builds of these projects.
async fn look(
    source: &Arc<dyn Source>,
    fits: &Fits,
    unknown: Vec<(String, Need)>,
) -> Result<Vec<Looked>> {
    let (source, fits) = (Arc::clone(source), fits.clone());
    side_by_side(unknown, move |(project, need)| {
        let (source, fits) = (Arc::clone(&source), fits.clone());
        async move {
            let name = name_of(&source, &project).await?;
            let builds = source.builds(&project, &fits).await?.unwrap_or_default();
            // The loader takes no other file for a mod.
            let is_mod = |build: &Build| is_mod_name(&build.file.name);
            Ok(Looked {
                builds: builds.into_iter().filter(is_mod).collect(),
                need,
                project,
                name,
            })
        }
    })
    .await
}

async fn name_of(source: &Arc<dyn Source>, project: &str) -> Result<Option<String>> {
    let details = source.project(project).await?;
    let name = details.map(|details| on_one_line(&details.project.name));
    Ok(name.filter(|name| !name.is_empty()))
}

#[cfg(test)]
mod tests;
