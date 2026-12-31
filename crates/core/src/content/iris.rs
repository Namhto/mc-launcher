//! What shader packs need: the mod Iris with the mods that it needs itself, and Fabric, which loads them. All of it
//! comes in one step.

use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::add::{Adder, what_they_say};
use super::folder::ModFile;
use super::plan::{ModProblem, NamedMod, What};
use super::{Source, Stage};
use crate::error::Result;
use crate::loader::Loader;
use crate::task::Step;
use crate::text::{Text, say};

/// Its project at Modrinth, and what the player reads for it. The name of the project is "Iris Shaders".
pub(crate) const PROJECT: &str = "YL57xq9U";
pub(crate) const NAME: &str = "Iris";

/// By this the loader knows it.
const ID: &str = "iris";

/// What an instance lacks for its shader packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum IrisPlan {
    /// Iris is there and is loaded.
    There,
    /// Fabric does not run with this version of the game, so no mod does.
    NoFabric,
    /// These have no build for this version of the game: Iris itself, or mods that it needs.
    NoBuild(Vec<String>),
    /// All of it can come.
    Ready(IrisComes),
}

/// What comes in one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct IrisComes {
    /// Whether the instance gets Fabric, because it has no mod loader yet.
    pub adds_fabric: bool,
    /// The names of the mods that come or are turned on, Iris first. Those that are there already are not among them.
    pub mods: Vec<String>,
    /// How large the files are together that are fetched.
    pub bytes: u64,
    /// How many mods are in the folder already that did nothing without Fabric, and load from then on.
    pub wakes: u32,
    /// What the player has to know before.
    pub problems: Vec<ModProblem>,
}

/// The mod loader for an instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ForIris {
    /// It has one.
    Has,
    Gets(Loader),
    /// There is none for its version of the game.
    None,
}

/// Whether Iris is loaded at the next start of the game. It asks nobody.
pub(crate) async fn is_there(adder: &Adder, id: &str) -> Result<bool> {
    Ok(adder.has_loader(id).await? && is_on(adder, id).await?.0)
}

/// Whether a loader would read Iris at the next start of the game, and how many other mods.
async fn is_on(adder: &Adder, id: &str) -> Result<(bool, usize)> {
    let (lock, places, mut files) = adder.see(id).await?;
    files.retain(|file| lock.will_be_on(file));
    let says = what_they_say(&places, &files).await?;
    // Modrinth is one way to it, and the player's own hand another.
    let is_iris = |file: &ModFile| {
        let from_modrinth = lock.mod_of(file).is_some_and(|one| one.project == PROJECT);
        let about = says.get(&file.path);
        from_modrinth || about.is_some_and(|about| about.ids().iter().any(|id| id == ID))
    };
    let others = files.iter().filter(|file| !is_iris(file)).count();
    Ok((others < files.len(), others))
}

/// What has to come, before anything is done.
pub(crate) async fn plan(adder: &Adder, id: &str, loader: ForIris) -> Result<IrisPlan> {
    if is_there(adder, id).await? {
        return Ok(IrisPlan::There);
    }
    let gets = match loader {
        ForIris::Has => None,
        ForIris::Gets(loader) => Some(loader),
        ForIris::None => return Ok(IrisPlan::NoFabric),
    };
    let fits = adder.fits(id, gets.as_ref()).await?;
    let source: &Arc<dyn Source> = &adder.source;
    let builds = source.builds(PROJECT, &fits).await?.unwrap_or_default();
    if builds.is_empty() {
        return Ok(IrisPlan::NoBuild(vec![NAME.to_owned()]));
    }
    let look = adder.look(id, PROJECT, gets.as_ref()).await?;
    let mut lacks: Vec<String> = Vec::new();
    let mut problems = Vec::new();
    for problem in look.plan.problems.clone() {
        match problem {
            ModProblem::Missing { needed, .. } => lacks.push(needed.name),
            // Nobody knows what it was called, so Iris itself has no build that works.
            ModProblem::Gone { .. } => lacks.push(NAME.to_owned()),
            other => problems.push(other),
        }
    }
    if !lacks.is_empty() {
        lacks.dedup();
        return Ok(IrisPlan::NoBuild(lacks));
    }
    let steps = &look.plan.steps;
    let fetched = steps.iter().filter_map(|one| match &one.what {
        What::Fetch(build) => Some((&one.project, build)),
        What::TurnOn(..) => None,
    });
    let own = fetched.clone().find(|(project, _)| *project == PROJECT);
    let stage = own.map(|(_, build)| build.stage);
    if let Some(stage) = stage.filter(|stage| *stage < Stage::Release) {
        let needed = NamedMod {
            project: PROJECT.to_owned(),
            name: NAME.to_owned(),
        };
        problems.insert(0, ModProblem::Unfinished { needed, stage });
    }
    let sizes = fetched.map(|(_, build)| build.file.size);
    let bytes = sizes.fold(0, u64::saturating_add);
    let is_coming = steps.iter().any(|one| one.project == PROJECT);
    let mut mods: Vec<String> = is_coming.then(|| NAME.to_owned()).into_iter().collect();
    mods.extend(look.plan.others(|_| true));
    let wakes = match &gets {
        Some(_) => u32::try_from(is_on(adder, id).await?.1).unwrap_or(u32::MAX),
        None => 0,
    };
    Ok(IrisPlan::Ready(IrisComes {
        adds_fabric: gets.is_some(),
        mods,
        bytes,
        wakes,
        problems,
    }))
}

/// Brings all of it, as the work of a task. `despite` says that the player has read the problems of the plan.
pub(crate) async fn add(
    adder: &Adder,
    id: &str,
    gets: Option<Loader>,
    despite: bool,
    step: &Step,
) -> Result<Text> {
    adder.add(id, PROJECT, gets, despite, step).await?;
    Ok(say("iris.added"))
}

#[cfg(test)]
mod tests;
