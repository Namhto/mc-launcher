//! The packs that the player can choose from for an instance: a page of a search. A pack made for another
//! version of the game often works all the same, so those can be asked for as well.

use std::cmp::Reverse;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::made_for::is_far_behind;
use super::{PackKind, is_pack_name};
use crate::content::about::shown;
use crate::content::version::Version;
use crate::content::{
    Build, FOUND_ON_A_PAGE, Fits, Found, LONGEST_WORDS, Order, Project, Search, Source, Stage,
    side_by_side,
};
use crate::error::Result;
use crate::meta::versions::Releases;
use crate::signs::on_one_line;

/// What a pack looks like, how many pixels a side of its blocks has, and for a shader pack how much the graphics card has
/// to do. The names are those of Modrinth, which has more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum PackCategory {
    VanillaLike,
    Realistic,
    Simplistic,
    Themed,
    #[serde(rename = "8x-")]
    UpTo8,
    #[serde(rename = "16x")]
    Of16,
    #[serde(rename = "32x")]
    Of32,
    #[serde(rename = "48x")]
    Of48,
    #[serde(rename = "64x")]
    Of64,
    #[serde(rename = "128x")]
    Of128,
    #[serde(rename = "256x")]
    Of256,
    #[serde(rename = "512x+")]
    From512,
    SemiRealistic,
    Fantasy,
    Cartoon,
    Potato,
    Low,
    Medium,
    High,
    /// It is made for pictures and not for playing.
    Screenshot,
}

/// What the player wants to see.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PackSearch {
    pub words: String,
    /// A pack has to be in one of each group that has any.
    pub categories: Vec<Vec<PackCategory>>,
    pub order: Order,
    /// The first one is 0.
    pub page: u32,
    /// Whether packs are wanted as well that have no build for this version of the game.
    pub older: bool,
    /// The projects that are not wanted, because the player has them already.
    pub without: Vec<String>,
}

/// One page of packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FoundPacks {
    pub packs: Vec<FoundPack>,
    /// How many Modrinth has on all pages. A few of them may turn out to have no file that the game reads.
    pub total: u32,
    /// How many of those that are not wanted fit as well, when that explains what is missing: the player looks for
    /// certain words, or nothing else is found.
    pub there: u32,
    /// How many more there would be with those for other versions of the game, when that explains it.
    pub older: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FoundPack {
    /// The ID of the project.
    pub id: String,
    pub name: String,
    /// One line about it, in the words of its authors.
    pub summary: String,
    /// Those that the launcher knows.
    pub categories: Vec<PackCategory>,
    /// How finished the build is that would be installed.
    pub stage: Stage,
    /// How many bytes its file has.
    pub size: u64,
    /// The version of the game that its newest build is for, when none is for that of the instance.
    pub newest_for: Option<String>,
    /// That version is so much older that little of the pack may fit.
    pub is_too_old: bool,
}

/// The packs for a version of the game, or for every one, as a preset wants them.
/// A search of Modrinth says neither how large the file of a pack is nor for which
/// version its newest build is, so the builds of each pack of the page are looked at.
pub(crate) async fn find(
    source: Arc<dyn Source>,
    game: Option<&str>,
    kind: PackKind,
    wanted: PackSearch,
    all: &Releases,
) -> Result<FoundPacks> {
    let search = search_of(&wanted, kind, game);
    let Found { projects, total } = source.search(&search).await?;
    // Nobody misses anything in a list that has something and that nobody searches.
    let explains = !search.words.is_empty() || total == 0;
    let there = async {
        match explains && !search.without.is_empty() {
            true => count(source.as_ref(), only_those_there(&search)).await,
            false => Ok(0),
        }
    };
    let of_all = async {
        match explains && search.fits.game.is_some() {
            true => count(source.as_ref(), for_any_game(&search)).await,
            false => Ok(total),
        }
    };
    let builds = builds(Arc::clone(&source), &projects, search.fits.clone());
    let (builds, there, of_all) = tokio::try_join!(builds, there, of_all)?;
    let packs = projects.into_iter().zip(builds);
    let packs = packs.filter_map(|(project, builds)| found(project, &builds, game, all));
    Ok(FoundPacks {
        packs: packs.collect(),
        total,
        there,
        older: of_all.saturating_sub(total),
    })
}

fn search_of(wanted: &PackSearch, kind: PackKind, game: Option<&str>) -> Search {
    let names = |categories: &Vec<PackCategory>| categories.iter().map(name_of).collect();
    Search {
        words: wanted.words.trim().chars().take(LONGEST_WORDS).collect(),
        fits: fits(kind, game.filter(|_| !wanted.older)),
        categories: wanted.categories.iter().map(names).collect(),
        without: wanted.without.clone(),
        among: vec![],
        order: wanted.order,
        skip: wanted.page.saturating_mul(FOUND_ON_A_PAGE),
        take: FOUND_ON_A_PAGE,
    }
}

/// What a pack has to be for. It names no loader: the kind alone says that a shader pack has to run with Iris.
pub(crate) fn fits(kind: PackKind, game: Option<&str>) -> Fits {
    Fits {
        kind: kind.content(),
        game: game.map(String::from),
        loader: None,
    }
}

fn only_those_there(search: &Search) -> Search {
    Search {
        without: vec![],
        among: search.without.clone(),
        ..search.clone()
    }
}

fn for_any_game(search: &Search) -> Search {
    let fits = Fits {
        game: None,
        ..search.fits.clone()
    };
    Search {
        fits,
        ..search.clone()
    }
}

async fn count(source: &dyn Source, search: Search) -> Result<u32> {
    let search = Search {
        skip: 0,
        take: 1,
        ..search
    };
    Ok(source.search(&search).await?.total)
}

/// The builds of each project that fit.
async fn builds(
    source: Arc<dyn Source>,
    projects: &[Project],
    fits: Fits,
) -> Result<Vec<Vec<Build>>> {
    let ids = projects.iter().map(|project| project.id.clone()).collect();
    side_by_side(ids, |id: String| {
        let (source, fits) = (Arc::clone(&source), fits.clone());
        async move { Ok(source.builds(&id, &fits).await?.unwrap_or_default()) }
    })
    .await
}

/// The build that is installed for a version of the game: one that is made for it, before all others, and the newest of
/// the most finished ones. Nothing when the game reads none of the files.
pub(crate) fn best<'a>(builds: &'a [Build], game: &str) -> Option<&'a Build> {
    let packs = builds.iter().filter(|build| is_pack_name(&build.file.name));
    // Of several that came at once it is the first.
    packs.min_by_key(|build| {
        (
            !is_for(build, game),
            Reverse((build.stage, build.published)),
        )
    })
}

pub(crate) fn is_for(build: &Build, game: &str) -> bool {
    build.games.iter().any(|one| one == game)
}

/// The newest version of the game that a build is for. Modrinth has them in the order in which its authors ticked them.
pub(crate) fn newest_game(build: &Build) -> Option<String> {
    let games = build.games.iter();
    // Without a snapshot a version is only numbers. One that is written in another way is older than all.
    let newest = games.max_by_key(|game| Version::read(game))?;
    Some(shown(newest))
}

fn found(
    project: Project,
    builds: &[Build],
    game: Option<&str>,
    all: &Releases,
) -> Option<FoundPack> {
    let build = best(builds, game.unwrap_or_default())?;
    let is_for_another = game.is_some_and(|game| !is_for(build, game));
    let newest_for = is_for_another.then(|| newest_game(build)).flatten();
    let is_far = |old: &String| game.is_some_and(|game| is_far_behind(old, game, all));
    let known = |name: &String| serde_json::from_value(name.as_str().into()).ok();
    Some(FoundPack {
        categories: project.categories.iter().filter_map(known).collect(),
        id: project.id,
        name: on_one_line(&project.name),
        summary: on_one_line(&project.summary),
        stage: build.stage,
        size: build.file.size,
        is_too_old: newest_for.as_ref().is_some_and(is_far),
        newest_for,
    })
}

/// The name that Modrinth has for it.
fn name_of(category: &PackCategory) -> String {
    let name = serde_json::to_value(category).ok();
    let name = name.as_ref().and_then(|name| name.as_str());
    name.unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests;
