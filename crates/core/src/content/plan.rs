//! What comes into an instance with a mod: the mods that it needs, through the whole chain, and what does not
//! go together. It is worked out from what the source says and from the mods that are there. Nothing is
//! fetched or changed here.

use std::collections::{BTreeSet, HashMap};
use std::mem::discriminant;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::resolve::{
    From, Outcome, Question, Told, Wanted, Worked, by_project, resolve, with_answers,
};
use super::{Build, Fits, Source, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::text::{fill, say};

/// A mod in the folder of the instance that the source knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Present {
    pub file: PathBuf,
    /// Whether the loader loads it.
    pub is_on: bool,
    /// Its name, when somebody else than the source says one.
    pub name: Option<Called>,
    pub build: Build,
    /// Whether this build takes the place of another one now.
    pub is_new: bool,
}

/// What a mod that is there is called without the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Called {
    /// Nobody asks the source. An update names many mods, and only those that the player has seen under these names.
    Surely(String),
    /// It counts when the source does not have the mod any more. The lockfile can come from somebody else.
    AtLeast(String),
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
    /// The mods that are needed, and that are there and on already.
    pub uses: BTreeSet<String>,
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
    pub found: usize,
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
    /// The names of those that are there for another version of the game, and are turned off for the build that fits.
    pub replaces: Vec<String>,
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

    /// Whether a project comes with it.
    pub fn comes_with(&self, project: &str) -> bool {
        self.steps.iter().any(|one| one.project == project)
    }

    /// The same, or whether it would have to.
    pub fn is_about(&self, project: &str) -> bool {
        let lacks = |one: &ModProblem| matches!(one, ModProblem::Missing { needed, .. } if needed.project == project);
        self.comes_with(project) || self.problems.iter().any(lacks)
    }

    pub fn for_the_player(self) -> ModPlan {
        ModPlan {
            name: self.name.clone(),
            brings: self.others(|what| matches!(what, What::Fetch(_))),
            turns_on: self.others(|what| matches!(what, What::TurnOn(..))),
            replaces: Vec::new(),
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

/// Works out what the mod with this project needs in an instance that has these.
pub(crate) async fn plan(
    source: Arc<dyn Source>,
    fits: &Fits,
    wanted: &str,
    present: Vec<Present>,
) -> Result<Plan> {
    let there = by_project(present);
    let wanted = [Wanted::any_of(wanted)];
    let work = |told: &Told| {
        let outcome = match resolve(&wanted, Stage::Release, &there, told)? {
            Worked::Out(outcome) => outcome,
            Worked::Asks(questions) => return Ok(Worked::Asks(questions)),
        };
        let mut names = Names::new(&there, told);
        let [Wanted { project, .. }] = &wanted;
        if !outcome.chosen.contains_key(project) {
            let message = match told.names.get(project) {
                Some(Some(name)) => fill("mods.no-build", &[("name", name)]),
                _ => say("mods.gone"),
            };
            return Err(Error::new(ErrorCode::Unavailable, message, project));
        }
        let name = names.of(project);
        let uses = outcome.uses();
        let (steps, problems) = steps_of(outcome, &wanted, Stage::Release, &mut names);
        Ok(names.unless_unknown(Plan {
            wanted: project.clone(),
            name,
            steps,
            problems,
            uses,
        }))
    };
    with_answers(&source, fits, work).await
}

/// What the mods are called, and those of which nobody knows it yet.
pub(crate) struct Names<'a> {
    there: &'a HashMap<String, Present>,
    told: &'a Told,
    unknown: BTreeSet<Question>,
}

impl<'a> Names<'a> {
    pub fn new(there: &'a HashMap<String, Present>, told: &'a Told) -> Self {
        Self {
            there,
            told,
            unknown: BTreeSet::new(),
        }
    }

    /// The name of a project. The player reads no ID when nobody says one.
    pub fn of(&mut self, project: &str) -> String {
        let called = self.there.get(project).and_then(|one| one.name.as_ref());
        match (called, self.told.names.get(project)) {
            (Some(Called::Surely(name)), _)
            | (_, Some(Some(name)))
            | (Some(Called::AtLeast(name)), Some(None)) => name.clone(),
            (None, Some(None)) => say("mods.unknown").to_string(),
            (_, None) => {
                let project = project.to_owned();
                self.unknown.insert(Question::Name(project.clone()));
                project
            }
        }
    }

    /// Whether the source does not have the project any more.
    pub fn is_gone(&self, project: &str) -> bool {
        matches!(self.told.names.get(project), Some(None))
    }

    /// The versions of the game that any build of a project for the loader is for.
    pub fn games_of(&mut self, project: &str) -> &'a [String] {
        let told: &'a Told = self.told;
        told.games.get(project).map_or_else(
            || {
                self.unknown.insert(Question::Games(project.to_owned()));
                &[][..]
            },
            Vec::as_slice,
        )
    }

    pub fn named(&mut self, project: &str) -> NamedMod {
        NamedMod {
            project: project.to_owned(),
            name: self.of(project),
        }
    }

    /// This, unless the source has to be asked for a name in it.
    pub fn unless_unknown<T>(self, all: T) -> Worked<T> {
        match self.unknown.is_empty() {
            true => Worked::Out(all),
            false => Worked::Asks(self.unknown),
        }
    }
}

/// What has to happen, and what may not work.
pub(crate) fn steps_of(
    outcome: Outcome,
    wanted: &[Wanted],
    least: Stage,
    names: &mut Names,
) -> (Vec<Step>, Vec<ModProblem>) {
    let Outcome {
        mut chosen,
        found,
        order,
        lacks,
        gone,
        against,
        ..
    } = outcome;
    let mut problems = Vec::new();
    for (one, other) in &against {
        problems.push(ModProblem::Incompatible {
            one: names.named(one),
            other: names.named(other),
        });
    }
    for (project, by) in lacks {
        let needed_by = names.named(&by);
        let is_there = !names.is_gone(&project);
        problems.push(match is_there {
            true => ModProblem::Missing {
                needed: names.named(&project),
                needed_by,
            },
            false => ModProblem::Gone {
                project: Some(project),
                needed_by,
            },
        });
    }
    for by in &gone {
        problems.push(ModProblem::Gone {
            project: None,
            needed_by: names.named(by),
        });
    }
    let mut steps = Vec::new();
    for (project, by) in order {
        let Some(one) = chosen.remove(&project) else {
            continue;
        };
        let build = one.build;
        let what = match one.from {
            From::Folder(None) => continue,
            From::Folder(Some(file)) => What::TurnOn(file, Box::new(build)),
            From::Source(all) => {
                // One that a mod names is what its author wants, also when there is a more finished one.
                let is_finished = all.iter().any(|build| build.stage >= least);
                if !is_finished && wanted.iter().all(|one| one.project != project) {
                    let (needed, stage) = (names.named(&project), build.stage);
                    problems.push(ModProblem::Unfinished { needed, stage });
                }
                What::Fetch(Box::new(build))
            }
        };
        steps.push(Step {
            found: found.iter().position(|one| *one == project).unwrap_or(0),
            name: names.of(&project),
            project,
            by,
            what,
        });
    }
    (steps, problems)
}

#[cfg(test)]
mod tests;
