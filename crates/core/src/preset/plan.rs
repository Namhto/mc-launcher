//! What a preset gives on a version of the game, before anything is downloaded: which build of each entry comes,
//! which libraries come with them, and what is in the way. The builds are chosen anew for each version, so a
//! preset never holds any.

use std::collections::HashMap;
use std::sync::Arc;

use super::Preset;
use crate::content::plan::{ModProblem, NamedMod, Names, Present, What, steps_of};
use crate::content::resolve::{
    From, Outcome, Told, Wanted, Worked, by_project, resolve, with_answers,
};
use crate::content::{Build, Fits, Kind, Source};
use crate::error::Result;

/// What a preset gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetPlan {
    /// In the order of the preset.
    pub entries: Vec<PlannedEntry>,
    /// The mods that come along because one of these needs them.
    pub added: Vec<AddedMod>,
    /// What may not work, without what is said at an entry already.
    pub problems: Vec<ModProblem>,
    pub torn: Vec<Torn>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedEntry {
    pub project: String,
    /// What it is called, or its ID when nobody says.
    pub name: String,
    pub gives: Gives,
}

/// What an entry gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gives {
    /// A build that is as finished as the preset asks for, or the one that the preset names. When there is a
    /// finished one, another mod can name one that is older or less finished, and that one comes.
    Ready {
        build: Box<Build>,
        /// The preset names another build, which does not fit.
        is_another: bool,
    },
    /// There are only less finished ones, of which this is the best or the one that another mod names. The player
    /// decides about it.
    Unfinished(Box<Build>),
    /// The instance has it.
    There,
    /// It has no build that fits, but maybe one for another version of the game, of which this is the newest.
    Missing { newest_game: Option<String> },
    /// The source does not have it any more.
    Gone,
    /// It is not a mod, and nothing else can be applied yet.
    NotAMod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddedMod {
    pub project: String,
    pub name: String,
    /// The first that needs it.
    pub needed_by: NamedMod,
    /// The build that is fetched, or nothing when it is in the instance and is turned on.
    pub build: Option<Box<Build>>,
}

/// A mod of which two builds are wanted at once. Only one can come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Torn {
    pub what: NamedMod,
    /// The mods that name a build of it.
    pub wanted_by: Vec<NamedMod>,
    /// The preset names one too, and that is the one that comes.
    pub is_named_by_the_preset: bool,
}

/// Works out what a preset gives in an instance that has these mods. `games` are the versions of the game, the
/// newest first.
pub(crate) async fn plan(
    source: Arc<dyn Source>,
    fits: &Fits,
    preset: &Preset,
    present: Vec<Present>,
    games: &[String],
) -> Result<PresetPlan> {
    let there = by_project(present);
    with_answers(&source, fits, |told| work_out(preset, &there, games, told)).await
}

/// The same from what the source has said so far.
fn work_out(
    preset: &Preset,
    there: &HashMap<String, Present>,
    games: &[String],
    told: &Told,
) -> Result<Worked<PresetPlan>> {
    let mods = preset.entries.iter().filter(|one| one.kind == Kind::Mod);
    let wanted = mods.map(|one| Wanted {
        project: one.project.clone(),
        build: one.version.clone(),
    });
    let wanted: Vec<Wanted> = wanted.collect();
    let outcome = match resolve(&wanted, preset.builds, there, told)? {
        Worked::Out(outcome) => outcome,
        Worked::Asks(questions) => return Ok(Worked::Asks(questions)),
    };
    let mut names = Names::new(there, told);
    let entries = preset.entries.iter().map(|one| PlannedEntry {
        name: names.of(&one.project),
        gives: match one.kind {
            Kind::Mod => gives(one, preset, &outcome, games, &mut names),
            _ => Gives::NotAMod,
        },
        project: one.project.clone(),
    });
    let entries = entries.collect();
    let torn = outcome.torn.clone();
    let (steps, problems) = steps_of(outcome, &wanted, preset.builds, &mut names);
    let is_wanted = |project: &str| wanted.iter().any(|one| one.project == project);
    let mut added: Vec<_> = steps
        .into_iter()
        .filter(|one| !is_wanted(&one.project))
        .collect();
    added.sort_by_key(|one| one.found);
    let added = added.into_iter().map(|one| AddedMod {
        needed_by: names.named(&one.by.unwrap_or_default()),
        project: one.project,
        name: one.name,
        build: match one.what {
            What::Fetch(build) => Some(build),
            What::TurnOn(..) => None,
        },
    });
    let added = added.collect();
    let torn = torn.into_iter().map(|one| Torn {
        what: names.named(&one.project),
        wanted_by: one.by.iter().map(|by| names.named(by)).collect(),
        is_named_by_the_preset: one.is_named_by_them,
    });
    let torn = torn.collect();
    Ok(names.unless_unknown(PresetPlan {
        entries,
        added,
        problems,
        torn,
    }))
}

fn gives(
    entry: &super::Entry,
    preset: &Preset,
    outcome: &Outcome,
    games: &[String],
    names: &mut Names,
) -> Gives {
    let project = &entry.project;
    let Some(one) = outcome.chosen.get(project) else {
        if names.is_gone(project) {
            return Gives::Gone;
        }
        let known = names.games_of(project);
        let newest_game = games.iter().find(|game| known.contains(game)).cloned();
        return Gives::Missing { newest_game };
    };
    let From::Source(all) = &one.from else {
        return Gives::There;
    };
    let build = Box::new(one.build.clone());
    let named = entry.version.as_ref();
    // Only the player can say that one that is not finished will do. A mod that names it cannot.
    let is_finished = all.iter().any(|build| build.stage >= preset.builds);
    match is_finished || named == Some(&build.id) {
        true => Gives::Ready {
            is_another: named.is_some_and(|id| *id != build.id),
            build,
        },
        false => Gives::Unfinished(build),
    }
}

#[cfg(test)]
mod tests;
