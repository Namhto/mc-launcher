//! What comes into an instance with a mod: the mods that it needs, through the whole chain, and what does not
//! go together. It is worked out from what the source says and from the mods that are there. Nothing is
//! fetched or changed here.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::{Build, DependencyKind, Fits, Source, Stage, side_by_side};
use crate::error::{Error, ErrorCode, Result};
use crate::signs::on_one_line;
use crate::text::{fill, say};

/// How many mods one may bring at most. The largest chains there are have about ten.
const MOST: usize = 64;

/// The ending of a file that the loader looks at.
const ENDING: &str = ".jar";

/// A mod in the folder of the instance that the source knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Present {
    pub file: PathBuf,
    /// Whether the loader loads it.
    pub is_on: bool,
    pub build: Build,
}

/// What has to happen so that a mod works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The project of the mod that the player chose.
    pub wanted: String,
    pub name: String,
    /// The mods to fetch. One comes after those that it needs, so the chosen one is the last.
    pub add: Vec<Step<Build>>,
    /// The mods that are there and turned off, each with its file, in the same order.
    pub turn_on: Vec<Step<PathBuf>>,
    pub problems: Vec<ModProblem>,
}

/// One mod that something happens with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step<T> {
    pub project: String,
    pub name: String,
    pub with: T,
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

/// Why a mod may not work once it is added. Every name is one that the player reads. `Incompatible`: one of the
/// two says that it does not run with the other. `Unfinished`: a mod that is needed has only a beta or an
/// alpha. `Missing`: it has no build that fits. `Gone`: it is gone from the source, which does not say its
/// name either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ModProblem {
    Incompatible { one: String, other: String },
    Unfinished { name: String, stage: Stage },
    Missing { name: String, needed_by: String },
    Gone { needed_by: String },
}

impl Plan {
    pub fn is_nothing(&self) -> bool {
        self.add.is_empty() && self.turn_on.is_empty()
    }

    pub fn for_the_player(self) -> ModPlan {
        ModPlan {
            name: self.name.clone(),
            brings: self.others(&self.add),
            turns_on: self.others(&self.turn_on),
            is_there: self.is_nothing(),
            problems: self.problems,
        }
    }

    /// The names of all but the chosen one. What it needs itself comes first.
    pub fn others<T>(&self, steps: &[Step<T>]) -> Vec<String> {
        let others = steps.iter().rev().filter(|one| one.project != self.wanted);
        others.map(|one| one.name.clone()).collect()
    }
}

/// A mod that somebody needs: the project, or a build of it, or both.
struct Need {
    project: Option<String>,
    build: Option<String>,
    /// The project that needs it. The one that the player chose is needed by nobody.
    by: Option<String>,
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

    let mut names: HashMap<String, String> = HashMap::new();
    let mut chosen: HashMap<String, Chosen> = HashMap::new();
    // The projects as they were found: one comes after the first that needs it.
    let mut found: Vec<String> = Vec::new();
    let mut lacking: Vec<Looked> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    let mut next = vec![Need {
        project: Some(wanted.to_owned()),
        build: None,
        by: None,
    }];
    while !next.is_empty() {
        let mut unknown: Vec<(String, Need)> = Vec::new();
        for need in std::mem::take(&mut next) {
            let project = match (&need.project, &need.build) {
                (Some(project), _) => Some(project.clone()),
                (None, Some(build)) => source.build(build).await?.map(|build| build.project),
                (None, None) => None,
            };
            let Some(project) = project else {
                gone.extend(need.by);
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
            } else if !lacking.iter().any(|looked| looked.project == project) {
                unknown.push((project, need));
            }
        }
        if found.len() + unknown.len() > MOST {
            let detail = format!("{wanted:?} needs more than {MOST} mods");
            return Err(Error::new(
                ErrorCode::WrongContent,
                say("mods.too-many"),
                detail,
            ));
        }
        for looked in look(&source, fits, unknown).await? {
            names.extend(
                looked
                    .name
                    .iter()
                    .map(|name| (looked.project.clone(), name.clone())),
            );
            let Some(one) = Chosen::of(&looked) else {
                lacking.push(looked);
                continue;
            };
            next.extend(needs_of(&one.build));
            found.push(looked.project.clone());
            chosen.insert(looked.project, one);
        }
    }

    // What does not go together, of all that will be loaded.
    let mut loaded: HashMap<&str, &Build> = HashMap::new();
    let on = there.values().filter(|one| one.is_on);
    loaded.extend(on.map(|one| (one.build.project.as_str(), &one.build)));
    loaded.extend(
        chosen
            .values()
            .map(|one| (one.build.project.as_str(), &one.build)),
    );
    let is_new = |project: &str| chosen.get(project).is_some_and(Chosen::is_a_change);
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
    let turned_on = found.iter().filter(|project| is_new(project));
    let nameless: BTreeSet<&String> = turned_on
        .chain(against.iter().flat_map(|(one, other)| [one, other]))
        .chain(lacking.iter().filter_map(|looked| looked.need.by.as_ref()))
        .chain(&gone)
        .filter(|project| !names.contains_key(*project))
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

    let wanted = wanted.to_owned();
    if let Some(looked) = lacking.iter().find(|looked| looked.project == wanted) {
        let message = match &looked.name {
            Some(name) => fill("mods.no-build", &[("name", name)]),
            None => say("mods.gone"),
        };
        return Err(Error::new(ErrorCode::Unavailable, message, wanted));
    }

    let mut problems = Vec::new();
    for (one, other) in &against {
        problems.push(ModProblem::Incompatible {
            one: name_of(one),
            other: name_of(other),
        });
    }
    for looked in lacking {
        let needed_by = looked.need.by.as_ref().map(name_of).unwrap_or_default();
        problems.push(match looked.name {
            Some(name) => ModProblem::Missing { name, needed_by },
            None => ModProblem::Gone { needed_by },
        });
    }
    let needed_by = |by: &String| ModProblem::Gone {
        needed_by: name_of(by),
    };
    problems.extend(gone.iter().map(needed_by));
    let (mut add, mut turn_on) = (Vec::new(), Vec::new());
    for project in found.iter().rev() {
        let Some(Chosen { build, from }) = chosen.remove(project) else {
            continue;
        };
        let name = name_of(project);
        match from {
            From::Folder(None) => {}
            From::Folder(Some(file)) => turn_on.push(Step {
                project: project.clone(),
                name,
                with: file,
            }),
            From::Source { .. } => {
                if build.stage < Stage::Release && *project != wanted {
                    let (name, stage) = (name.clone(), build.stage);
                    problems.push(ModProblem::Unfinished { name, stage });
                }
                add.push(Step {
                    project: project.clone(),
                    name,
                    with: build,
                });
            }
        }
    }
    Ok(Plan {
        name: name_of(&wanted),
        wanted,
        add,
        turn_on,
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
            let is_mod = |build: &Build| build.file.name.to_lowercase().ends_with(ENDING);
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
