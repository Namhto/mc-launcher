//! The mods that the player can choose from for an instance: a page of a search, of which only those stay
//! that have a build for its version of the game and its loader.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::{Fits, Found, Kind, Order, Project, Search, Source, Stage, side_by_side};
use crate::error::{Error, ErrorCode, Result};
use crate::loader::{LoaderKind, Played};
use crate::signs::on_one_line;
use crate::text::say;

/// How many a page has at most. The UI has it from the bindings.
pub const MODS_ON_A_PAGE: u32 = 10;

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
    /// The projects that are not wanted, because the player has them already.
    pub without: Vec<String>,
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
    /// How many of those that are not wanted fit as well, when that explains what is missing: the player looks for
    /// certain words, or nothing else is found.
    pub there: u32,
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
    /// How finished its best build for the instance is. Without an instance nobody has looked.
    pub stage: Option<Stage>,
}

/// The mods that a preset can have: a preset is for every version of the game, so no build is looked at.
pub(crate) async fn find_any(
    source: Arc<dyn Source>,
    loader: LoaderKind,
    wanted: ModSearch,
) -> Result<FoundMods> {
    let fits = Fits {
        kind: Kind::Mod,
        game: None,
        loader: Some(loader),
    };
    let search = search_of(&wanted, fits);
    let Found { projects, total } = source.search(&search).await?;
    let there = there(source.as_ref(), &search, total).await?;
    let mods = projects.into_iter().map(|project| found(project, None));
    Ok(FoundMods {
        mods: mods.collect(),
        total,
        left_out: 0,
        there,
    })
}

/// The mods for an instance. A search of Modrinth knows for which versions and which loaders a project has
/// builds, but neither whether one build is for both nor how finished it is, so the builds of each mod of the
/// page are looked at.
pub(crate) async fn find(
    source: Arc<dyn Source>,
    played: &Played,
    wanted: ModSearch,
) -> Result<FoundMods> {
    let fits = fits_of(played)?;
    let search = search_of(&wanted, fits.clone());
    let Found { projects, total } = source.search(&search).await?;
    let there = there(source.as_ref(), &search, total);
    let stages = stages(Arc::clone(&source), &projects, fits);
    let (stages, there) = tokio::try_join!(stages, there)?;

    let least = match wanted.unfinished {
        true => Stage::Alpha,
        false => Stage::Release,
    };
    let left_out = stages.iter().flatten().filter(|stage| **stage < least);
    let left_out = left_out.count() as u32;
    let mods = projects.into_iter().zip(stages);
    let mods = mods.filter_map(|(project, stage)| {
        let stage = stage.filter(|stage| *stage >= least)?;
        Some(found(project, Some(stage)))
    });
    Ok(FoundMods {
        mods: mods.collect(),
        total,
        left_out,
        there,
    })
}

/// How many of those that a search leaves out fit it otherwise, when the player has to know.
async fn there(source: &dyn Source, search: &Search, total: u32) -> Result<u32> {
    if search.without.is_empty() || (search.words.is_empty() && total > 0) {
        return Ok(0);
    }
    let them = Search {
        without: vec![],
        among: search.without.clone(),
        skip: 0,
        take: 1,
        ..search.clone()
    };
    Ok(source.search(&them).await?.total)
}

fn search_of(wanted: &ModSearch, fits: Fits) -> Search {
    Search {
        words: wanted.words.trim().chars().take(LONGEST_WORDS).collect(),
        fits,
        categories: wanted.categories.iter().map(name_of).collect(),
        without: wanted.without.clone(),
        among: vec![],
        order: wanted.order,
        skip: wanted.page.saturating_mul(MODS_ON_A_PAGE),
        take: MODS_ON_A_PAGE,
    }
}

/// What a mod for an instance has to be for. Without a loader there is none.
pub(crate) fn fits_of(played: &Played) -> Result<Fits> {
    let Some(loader) = &played.loader else {
        let message = say("mods.no-loader");
        return Err(Error::new(ErrorCode::InvalidInput, message, ""));
    };
    Ok(Fits {
        kind: Kind::Mod,
        game: Some(played.game.clone()),
        loader: Some(loader.kind),
    })
}

/// How finished the best build of each project is, or nothing when none fits.
async fn stages(
    source: Arc<dyn Source>,
    projects: &[Project],
    fits: Fits,
) -> Result<Vec<Option<Stage>>> {
    let ids = projects.iter().map(|project| project.id.clone()).collect();
    side_by_side(ids, |id: String| {
        let (source, fits) = (Arc::clone(&source), fits.clone());
        async move {
            let builds = source.builds(&id, &fits).await?.unwrap_or_default();
            Ok(builds.iter().map(|build| build.stage).max())
        }
    })
    .await
}

fn found(project: Project, stage: Option<Stage>) -> FoundMod {
    let known = |name: &String| serde_json::from_value(name.as_str().into()).ok();
    FoundMod {
        categories: project.categories.iter().filter_map(known).collect(),
        id: project.id,
        name: on_one_line(&project.name),
        summary: on_one_line(&project.summary),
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
