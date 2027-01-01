//! What shader packs need: the mod Iris with the mods that it needs itself, and Fabric, which loads them. All of it
//! comes in one step.

use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::add::{Adder, Terms, what_they_say};
use super::folder::ModFile;
use super::plan::{ModProblem, NamedMod, What};
use super::there::{self, Coming, Mods};
use super::update::Seen;
use super::{Build, Fits, Source, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::loader::Loader;
use crate::task::Step;
use crate::text::{Text, fill, say};

/// Its project at Modrinth, and what the player reads for it. The name of the project is "Iris Shaders".
pub const PROJECT: &str = "YL57xq9U";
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
    /// The names of the mods that are there and on in a build for another version of the game. They are turned off.
    pub replaced: Vec<String>,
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
    if !adder.has_loader(id).await? {
        return Ok(false);
    }
    is_in(&adder.see(id).await?).await
}

/// The same for the mods of an instance, whether anything loads them or not.
pub(crate) async fn is_in((lock, places, files): &Seen) -> Result<bool> {
    let files = files.iter().filter(|file| lock.will_be_on(file));
    let files: Vec<ModFile> = files.cloned().collect();
    let says = what_they_say(places, &files).await?;
    // Modrinth is one way to it, and the player's own hand another.
    Ok(files.iter().any(|file| {
        let from_modrinth = lock.mod_of(file).is_some_and(|one| one.project == PROJECT);
        let about = says.get(&file.path);
        from_modrinth || about.is_some_and(|about| about.ids().iter().any(|id| id == ID))
    }))
}

/// What comes with Iris beside the mods that are there, and what gives way to it. Nothing when it has no build for this
/// version of the game, among them neither. A file of Iris or Sodium for another version would stop the game at its
/// start, so none counts.
pub(crate) async fn coming(
    mods: &Mods,
    source: &Arc<dyn Source>,
    fits: &Fits,
) -> Result<Option<Coming>> {
    let builds = source.builds(PROJECT, fits).await?;
    if builds.is_none_or(|builds| builds.is_empty()) && !mods.has_fitting(PROJECT) {
        return Ok(None);
    }
    let coming = mods.coming(source, fits, PROJECT, true);
    coming.await.map(Some)
}

/// What has to come, before anything is done.
pub(crate) async fn plan(adder: &Adder, id: &str, loader: ForIris) -> Result<IrisPlan> {
    let gets = match loader {
        ForIris::Has => None,
        ForIris::Gets(loader) => Some(loader),
        ForIris::None => return Ok(IrisPlan::NoFabric),
    };
    let fits = adder.fits(id, gets.as_ref()).await?;
    let there = there::look(adder, id, &fits).await?;
    if adder.has_loader(id).await? && is_in(&there.seen).await? {
        return Ok(IrisPlan::There);
    }
    let Some(coming) = coming(&there.mods, &adder.source, &fits).await? else {
        return Ok(IrisPlan::NoBuild(vec![NAME.to_owned()]));
    };
    let adds_fabric = gets.is_some();
    let mut lacks: Vec<String> = Vec::new();
    let mut lack = |name: String| {
        if !lacks.contains(&name) {
            lacks.push(name);
        }
    };
    let mut problems = Vec::new();
    for problem in coming.plan.problems.clone() {
        match problem {
            ModProblem::Missing { needed, .. } => lack(needed.name),
            // Nobody knows what it was called, so Iris itself has no build that works.
            ModProblem::Gone { .. } => lack(NAME.to_owned()),
            other => problems.push(other),
        }
    }
    if !lacks.is_empty() {
        return Ok(IrisPlan::NoBuild(lacks));
    }
    let steps = &coming.plan.steps;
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
    mods.extend(coming.plan.others(|_| true));
    let mut replaced = coming.replaced();
    replaced.sort_by_key(|(project, _)| *project != PROJECT);
    let replaced = replaced.into_iter();
    let replaced = replaced.map(|(project, name)| match project == PROJECT {
        true => NAME.to_owned(),
        false => name.to_owned(),
    });
    let stays_out = |file: &ModFile, build: Option<&Build>| {
        build.is_some_and(|build| build.project == PROJECT)
            || coming.give_way().any(|one| one.file.path == file.path)
    };
    let wakes = match adds_fabric {
        true => there.wakes(stays_out),
        false => 0,
    };
    Ok(IrisPlan::Ready(IrisComes {
        adds_fabric,
        mods,
        bytes,
        wakes,
        replaced: replaced.collect(),
        problems,
    }))
}

fn terms_with(gets: Option<Loader>) -> Terms {
    Terms {
        gets,
        only_fitting: true,
    }
}

/// Brings all of it, as the work of a task. `despite` says that the player has read the problems of the plan.
pub(crate) async fn add(
    adder: &Adder,
    id: &str,
    loader: ForIris,
    despite: bool,
    step: &Step,
) -> Result<Text> {
    let gets = match &loader {
        ForIris::Gets(loader) => Some(loader.clone()),
        // Without a loader the work says what is wrong.
        ForIris::Has | ForIris::None => None,
    };
    // Whoever adds one mod is not told that this very mod is unfinished. Here the player reads it before.
    let now = step.unless_stopped(plan(adder, id, loader)).await?;
    match now {
        IrisPlan::Ready(comes) if !comes.problems.is_empty() && !despite => {
            let detail = format!("{:?}", comes.problems);
            return Err(Error::new(
                ErrorCode::InvalidInput,
                say("iris.changed"),
                detail,
            ));
        }
        // Iris does not start without what it needs, whatever the player says.
        IrisPlan::NoBuild(names) => {
            let message = fill("mods.no-build", &[("name", &names.join(", "))]);
            return Err(Error::new(ErrorCode::Unavailable, message, PROJECT));
        }
        IrisPlan::Ready(_) | IrisPlan::There | IrisPlan::NoFabric => {}
    }
    adder
        .add(id, PROJECT, terms_with(gets), despite, step)
        .await?;
    Ok(say("iris.added"))
}

#[cfg(test)]
pub(crate) mod tests;
