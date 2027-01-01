//! What a preset gives in an instance: the build of each entry, the libraries that come along, what cannot be had, and
//! what goes away because the preset does not have it any more. It is worked out from what the source says and from the
//! mods that are there. Nothing is fetched or changed here.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::Preset;
use crate::content::folder::ModFile;
use crate::content::iris;
use crate::content::lock::Reason;
use crate::content::plan::{ModProblem, NamedMod, Names, Present, Step, What, steps_of};
use crate::content::resolve::{
    From, Outcome, Question, Told, Wanted, Worked, best, projects_needed, resolve, with_answers,
};
use crate::content::there::Mods;
use crate::content::{Build, Fits, Kind, Source, SourceId};
use crate::error::Result;
use crate::text::say;

/// The instance that gets a preset. A new one has nothing yet.
#[derive(Debug, Default)]
pub(crate) struct Here {
    pub there: HashMap<String, Present>,
    /// Why the mods of the lockfile are there, by their projects.
    pub why: HashMap<String, Reason>,
    /// The projects that the other presets of the instance have.
    pub others: HashSet<String>,
    /// The entries that the player does without.
    pub skipped: BTreeSet<String>,
    /// A file is there of which nobody can say what it needs. It may be any library.
    pub is_unsure: bool,
    /// Its shader packs need Iris, and the preset does not have it. One that is there stays then.
    pub wants_iris: bool,
    /// All the files of them.
    pub mods: Mods,
    /// The files that are on and are turned off, in the order in which the player reads their names.
    pub give_way: Vec<GivesWay>,
}

/// A mod for another version of the game that is turned off, because a build that fits takes its place.
#[derive(Debug, Clone)]
pub(crate) struct GivesWay {
    pub project: String,
    pub name: String,
    pub file: ModFile,
}

/// What a preset gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetPlan {
    /// In the order of the preset.
    pub entries: Vec<PlannedEntry>,
    /// The mods that come along because one of the others needs them.
    pub added: Vec<AddedMod>,
    /// The mods that came with the preset before, and that it does not have any more, with the libraries that nothing
    /// needs without them.
    pub removed: Vec<NamedMod>,
    pub problems: Vec<ModProblem>,
    pub torn: Vec<Torn>,
    /// What Iris gives when it is wanted for the shader packs. It is none of the entries.
    pub iris: Option<Gives>,
    /// What has to happen for it. A mod comes after those that it needs.
    pub(crate) steps: Vec<Step>,
    /// The mods that are needed, and that are there and on already.
    pub(crate) uses: BTreeSet<String>,
}

/// One entry of a preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedEntry {
    pub project: String,
    /// What it is called.
    pub name: String,
    pub gives: Gives,
    /// The player decides about it each time.
    pub is_optional: bool,
    /// The preset names a build of it.
    pub is_pinned: bool,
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
    /// It is there because of a preset or another mod, and gets the build that this preset names.
    Changed { build: Box<Build>, from: String },
    /// The instance has it, and it stays as it is.
    There,
    /// The instance has it turned off.
    TurnedOn,
    /// The player does without it. `build` is what would come, or what comes all the same because this mod needs it.
    Skipped {
        build: Option<Box<Build>>,
        needed_by: Option<NamedMod>,
    },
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Torn {
    pub what: NamedMod,
    /// The mods that name a build of it.
    pub wanted_by: Vec<NamedMod>,
    /// The preset names one too, and that is the one that comes.
    pub is_named_by_the_preset: bool,
}

/// Works out what a preset with this ID gives in an instance. `games` are the versions of the game, the newest first.
pub(crate) async fn plan(
    source: Arc<dyn Source>,
    fits: &Fits,
    (id, preset): (&str, &Preset),
    here: &Here,
    games: &[String],
) -> Result<PresetPlan> {
    with_answers(&source, fits, |told| {
        work_out((id, preset), here, games, told)
    })
    .await
}

/// The same from what the source has said so far.
fn work_out(
    (id, preset): (&str, &Preset),
    here: &Here,
    games: &[String],
    told: &Told,
) -> Result<Worked<PresetPlan>> {
    // What is there already cannot be skipped.
    let is_skipped =
        |project: &str| here.skipped.contains(project) && !here.there.contains_key(project);
    let mods = preset.entries.iter().filter(|one| one.kind == Kind::Mod);
    let wanted = mods.filter(|one| !is_skipped(&one.project));
    let wanted = wanted.map(|one| Wanted {
        project: one.project.clone(),
        build: one.version.clone(),
    });
    let mut wanted: Vec<Wanted> = wanted.collect();
    if here.wants_iris {
        wanted.push(Wanted {
            project: iris::PROJECT.to_owned(),
            build: None,
        });
    }
    let mut asks: BTreeSet<Question> = here
        .skipped
        .iter()
        .filter(|project| is_skipped(project) && !told.builds.contains_key(*project))
        .map(|project| Question::Builds(project.clone()))
        .collect();
    let changed = match changed(&wanted, here, told) {
        Worked::Out(changed) => changed,
        Worked::Asks(more) => {
            asks.extend(more);
            BTreeMap::new()
        }
    };
    if !asks.is_empty() {
        return Ok(Worked::Asks(asks));
    }

    let mut there = here.there.clone();
    there.retain(|project, _| !changed.contains_key(project));
    let mut outcome = match resolve(&wanted, preset.builds, &there, told)? {
        Worked::Out(outcome) => outcome,
        Worked::Asks(questions) => return Ok(Worked::Asks(questions)),
    };
    let reached: HashSet<&str> = outcome.order.iter().map(|(id, _)| id.as_str()).collect();
    let leaving = here.leaving(id, preset, &reached);
    if !leaving.is_empty() {
        // One that comes now may not go together with one that goes away.
        there.retain(|project, _| !leaving.contains(project));
        outcome = match resolve(&wanted, preset.builds, &there, told)? {
            Worked::Out(outcome) => outcome,
            Worked::Asks(questions) => return Ok(Worked::Asks(questions)),
        };
    }

    let mut names = Names::new(&here.there, told);
    let iris = here.wants_iris.then(|| {
        let entry = super::Entry::new(SourceId::Modrinth, iris::PROJECT);
        gives(&entry, preset, &outcome, games, &mut names, &changed)
    });
    // Those that are packs have a plan of their own.
    let entries = preset.entries.iter();
    let entries = entries.filter(|one| matches!(one.kind, Kind::Mod | Kind::DataPack));
    let entries = entries.map(|one| PlannedEntry {
        name: called(one, &mut names),
        gives: match one.kind {
            Kind::Mod if is_skipped(&one.project) => {
                let builds = told.builds.get(&one.project);
                let best = builds.and_then(|all| best(all, preset.builds));
                Gives::Skipped {
                    build: best.cloned().map(Box::new),
                    needed_by: None,
                }
            }
            Kind::Mod => gives(one, preset, &outcome, games, &mut names, &changed),
            _ => Gives::NotAMod,
        },
        project: one.project.clone(),
        is_optional: one.optional,
        is_pinned: one.version.is_some(),
    });
    let mut entries: Vec<PlannedEntry> = entries.collect();
    let torn = outcome.torn.clone();
    let uses = outcome.uses();
    let (steps, problems) = steps_of(outcome, &wanted, preset.builds, &mut names);
    let is_wanted = |project: &str| wanted.iter().any(|one| one.project == project);
    let mut added: Vec<&Step> = steps
        .iter()
        .filter(|one| !is_wanted(&one.project))
        .collect();
    added.sort_by_key(|one| one.found);
    let added = added.into_iter().map(|one| AddedMod {
        needed_by: names.named(one.by.as_deref().unwrap_or_default()),
        project: one.project.clone(),
        name: one.name.clone(),
        build: match &one.what {
            What::Fetch(build) => Some(build.clone()),
            What::TurnOn(..) => None,
        },
    });
    let mut added: Vec<AddedMod> = added.collect();
    // One that the player skips and that another mod needs has its own place already.
    for one in &mut entries {
        let at = added.iter().position(|other| other.project == one.project);
        if let (Gives::Skipped { .. }, Some(at)) = (&one.gives, at) {
            let AddedMod {
                needed_by, build, ..
            } = added.remove(at);
            one.gives = Gives::Skipped {
                build,
                needed_by: Some(needed_by),
            };
        }
    }
    let torn = torn.into_iter().map(|one| Torn {
        what: names.named(&one.project),
        wanted_by: one.by.iter().map(|by| names.named(by)).collect(),
        is_named_by_the_preset: one.is_named_by_them,
    });
    let torn = torn.collect();
    let removed = leaving.iter().map(|project| names.named(project)).collect();
    Ok(names.unless_unknown(PresetPlan {
        entries,
        added,
        removed,
        problems,
        torn,
        iris,
        steps,
        uses,
    }))
}

/// The mods that are there and get the build that the preset names, each with the version that it has now. What the
/// player has put there stays as it is, and so does one whose named build does not fit.
fn changed(wanted: &[Wanted], here: &Here, told: &Told) -> Worked<BTreeMap<String, String>> {
    let mut changed = BTreeMap::new();
    let mut asks = BTreeSet::new();
    for Wanted { project, build } in wanted {
        let (Some(build), Some(there)) = (build, here.there.get(project)) else {
            continue;
        };
        let is_theirs = matches!(here.why.get(project), None | Some(Reason::User));
        if is_theirs || there.build.id == *build {
            continue;
        }
        match told.builds.get(project) {
            None => {
                asks.insert(Question::Builds(project.clone()));
            }
            Some(builds) if builds.iter().any(|one| one.id == *build) => {
                changed.insert(project.clone(), there.build.version.clone());
            }
            Some(_) => {}
        }
    }
    match asks.is_empty() {
        true => Worked::Out(changed),
        false => Worked::Asks(asks),
    }
}

impl Here {
    /// The mods that came with this preset and that it does not have any more, and the libraries that nothing needs
    /// without them. `reached` are the mods that the preset gives now, with all that they need. What another preset has,
    /// or a mod that stays needs, stays as well.
    fn leaving(&self, id: &str, preset: &Preset, reached: &HashSet<&str>) -> BTreeSet<String> {
        let has_it = |project: &str| {
            let mut entries = preset.entries.iter();
            entries.any(|one| one.kind == Kind::Mod && one.project == project)
                || self.others.contains(project)
        };
        let is_from_it = |project: &str| {
            let why = self.why.get(project);
            matches!(why, Some(Reason::Preset { id: from }) if from == id)
        };
        let projects = || self.there.keys().map(String::as_str);
        let dropped: HashSet<&str> = projects()
            .filter(|project| is_from_it(project) && !has_it(project))
            .collect();
        let is_library =
            |project: &str| matches!(self.why.get(project), Some(Reason::Dependency { .. }));
        let (below, _) = self.needed_by(dropped.iter().copied().collect());
        let may_go = |project: &str| {
            dropped.contains(project) || is_library(project) && below.contains(project)
        };
        let stay = projects().filter(|project| !may_go(project));
        let (needed, are_known) = self.needed_by(stay.chain(reached.iter().copied()).collect());
        let is_sure = are_known && !self.is_unsure;
        let goes = |project: &&str| {
            // It may be the library that such a file needs, or a build of which nobody says whose it is.
            may_go(project) && !needed.contains(*project) && (is_sure || !is_library(project))
        };
        projects().filter(goes).map(str::to_owned).collect()
    }

    /// These mods and all that they need, as far as it is there, and whether each of them says what it needs.
    fn needed_by<'a>(&'a self, mut next: Vec<&'a str>) -> (HashSet<&'a str>, bool) {
        let mut found = HashSet::new();
        let mut is_sure = true;
        let builds = || self.there.values().map(|one| &one.build);
        while let Some(project) = next.pop() {
            if !found.insert(project) {
                continue;
            }
            let Some(there) = self.there.get(project) else {
                continue;
            };
            for needed in projects_needed(&there.build, builds()) {
                let needed = needed.map(|project| self.there.get_key_value(&project));
                match needed {
                    None => is_sure = false,
                    Some(there) => next.extend(there.map(|(project, _)| project.as_str())),
                }
            }
        }
        (found, is_sure)
    }
}

/// What an entry is called: by the source, by the preset when the source has it no more, or by nobody.
fn called(entry: &super::Entry, names: &mut Names) -> String {
    let name = names.of(&entry.project);
    if !names.is_gone(&entry.project) {
        return name;
    }
    let unknown = match entry.kind {
        Kind::DataPack => say("mods.unknown-pack"),
        _ => say("mods.unknown"),
    };
    entry.slug.clone().unwrap_or_else(|| unknown.to_string())
}

fn gives(
    entry: &super::Entry,
    preset: &Preset,
    outcome: &Outcome,
    games: &[String],
    names: &mut Names,
    changed: &BTreeMap<String, String>,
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
    let all = match &one.from {
        From::Folder(None) => return Gives::There,
        From::Folder(Some(_)) => return Gives::TurnedOn,
        From::Source(all) => all,
    };
    let build = Box::new(one.build.clone());
    if let Some(from) = changed.get(project) {
        let from = from.clone();
        return Gives::Changed { build, from };
    }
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
pub(crate) mod tests;
