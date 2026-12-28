//! The mods that the player can choose from for an instance: a page of a search, of which only those stay
//! that have a build for its version of the game and its loader.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::task::JoinSet;

use super::{Fits, Found, Kind, Order, Project, Search, Source, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::loader::Played;
use crate::signs::without_unseen;
use crate::text::say;

/// How many a page has at most.
const PAGE: u32 = 10;

/// How much of what the player types is looked for. An address has no room for a whole book.
const LONGEST_WORDS: usize = 100;

/// What a mod is about, as Modrinth sorts them. Its names are those of Modrinth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum ModCategory {
    Adventure,
    Cursed,
    Decoration,
    Economy,
    Equipment,
    Food,
    GameMechanics,
    Library,
    Magic,
    Management,
    Minigame,
    Mobs,
    Optimization,
    Social,
    Storage,
    Technology,
    Transportation,
    Utility,
    Worldgen,
}

/// What the player wants to see.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModSearch {
    pub words: String,
    /// A mod has to be in one of these, when there are any.
    pub categories: Vec<ModCategory>,
    pub order: Order,
    /// The first one is 0.
    pub page: u32,
    /// Whether mods are wanted as well that have only betas and alphas for this version of the game.
    pub unfinished: bool,
}

/// One page of mods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FoundMods {
    pub mods: Vec<FoundMod>,
    /// How many Modrinth has on all pages. A few of them may turn out to have no build that fits.
    pub total: u32,
    /// How many mods were left out of this page because they have only betas or alphas.
    pub left_out: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FoundMod {
    /// The ID of the project.
    pub id: String,
    pub name: String,
    /// One line about it, in the words of its authors.
    pub summary: String,
    pub downloads: u64,
    /// Those that the launcher knows.
    pub categories: Vec<ModCategory>,
    /// How finished its best build for the instance is.
    pub stage: Stage,
}

/// The mods for an instance. A search of Modrinth knows for which versions and which loaders a project has
/// builds, but neither whether one build is for both nor how finished it is, so the builds of each mod of the
/// page are looked at.
pub(crate) async fn find(
    source: Arc<dyn Source>,
    played: &Played,
    wanted: ModSearch,
) -> Result<FoundMods> {
    let Some(loader) = &played.loader else {
        let message = say("mods.no-loader");
        return Err(Error::new(ErrorCode::InvalidInput, message, ""));
    };
    let fits = Fits {
        kind: Kind::Mod,
        game: Some(played.game.clone()),
        loader: Some(loader.kind),
    };
    let search = Search {
        words: wanted.words.trim().chars().take(LONGEST_WORDS).collect(),
        fits: fits.clone(),
        categories: wanted.categories.iter().map(name_of).collect(),
        order: wanted.order,
        skip: wanted.page.saturating_mul(PAGE),
        take: PAGE,
    };
    let Found { projects, total } = source.search(&search).await?;
    let stages = stages(source, &projects, fits).await?;

    let least = match wanted.unfinished {
        true => Stage::Alpha,
        false => Stage::Release,
    };
    let left_out = stages.iter().flatten().filter(|stage| **stage < least);
    let left_out = left_out.count() as u32;
    let mods = projects.into_iter().zip(stages);
    let mods = mods.filter_map(|(project, stage)| {
        let stage = stage.filter(|stage| *stage >= least)?;
        Some(found(project, stage))
    });
    Ok(FoundMods {
        mods: mods.collect(),
        total,
        left_out,
    })
}

/// How finished the best build of each project is, or nothing when none fits.
async fn stages(
    source: Arc<dyn Source>,
    projects: &[Project],
    fits: Fits,
) -> Result<Vec<Option<Stage>>> {
    // When one of them fails, the others end with this.
    let mut asked = JoinSet::new();
    for (at, project) in projects.iter().enumerate() {
        let (source, id, fits) = (Arc::clone(&source), project.id.clone(), fits.clone());
        asked.spawn(async move { (at, source.builds(&id, &fits).await) });
    }
    let mut stages = vec![None; projects.len()];
    while let Some(answer) = asked.join_next().await {
        let (at, builds) = answer.map_err(|error| {
            let detail = format!("looking at the builds of a mod: {error}");
            Error::new(ErrorCode::Internal, say("task.broken"), detail)
        })?;
        let builds = builds?.unwrap_or_default();
        stages[at] = builds.iter().map(|build| build.stage).max();
    }
    Ok(stages)
}

fn found(project: Project, stage: Stage) -> FoundMod {
    let known = |name: &String| serde_json::from_value(name.as_str().into()).ok();
    FoundMod {
        categories: project.categories.iter().filter_map(known).collect(),
        id: project.id,
        name: without_unseen(&project.name),
        summary: without_unseen(&project.summary),
        downloads: project.downloads,
        stage,
    }
}

/// The name that Modrinth has for it.
fn name_of(category: &ModCategory) -> String {
    let name = serde_json::to_value(category).ok();
    let name = name.as_ref().and_then(|name| name.as_str());
    name.unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests;
