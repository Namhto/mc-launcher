//! For which versions of the game a preset is ready: which build each of its mods has for each version of which the
//! player has an instance. What the source said is kept in the cache, so that there is an answer at once, and the
//! source is asked again when that is old. Nothing is worked out about the libraries that the mods need: that is the
//! plan (`plan.rs`).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::{Entry, Preset};
use crate::Outlet;
use crate::content::about::shown;
use crate::content::resolve::{Staged, best};
use crate::content::{Build, Kind, Source, Stage, side_by_side};
use crate::error::Error;
use crate::event::LogLevel;
use crate::loader::LoaderKind;
use crate::meta::list::now;
use crate::store::{self, Document, on_the_disk};

/// Where the answers are kept, inside the data folder.
pub(crate) const FILE: &str = "cache/preset-builds.json";

/// How many seconds an answer holds before the source is asked again.
const FRESH: i64 = 60 * 60;
/// After how many seconds an answer goes that nobody has asked for again.
const FORGOTTEN: i64 = 60 * 60 * 24 * 30;

/// For which versions of the game a preset is ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetGames {
    /// The versions of the instances, the newest first.
    pub games: Vec<PresetGame>,
    /// How many mods the preset has. Data packs are not applied yet, so they do not count.
    pub mods: u32,
    /// In the order of the preset.
    pub entries: Vec<EntryGames>,
    /// Why the source did not say something that it was asked.
    pub problem: Option<Error>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetGame {
    pub id: String,
    /// How many of the mods are ready for it, or nothing as long as that is not known of all of them.
    pub ready: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EntryGames {
    pub project: String,
    pub kind: Kind,
    /// One for each of the versions, in their order.
    pub cells: Vec<Cell>,
}

/// What an entry has for a version of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase", tag = "type", content = "data")]
pub enum Cell {
    /// A build that comes without a question: as finished as the preset asks for, or the one that it names.
    Ready {
        version: String,
        stage: Stage,
    },
    /// Only less finished ones, of which this is the best.
    Unfinished {
        version: String,
        stage: Stage,
    },
    Missing,
    /// The source does not have the project any more.
    Gone,
    /// The source has not said it yet.
    NotKnown,
    /// It is not a mod, and nothing else can be applied yet.
    NotAMod,
}

/// What the source said about the mods of the presets, by their projects.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    projects: BTreeMap<String, Told>,
}

impl Document for Kept {
    const SCHEMA: u32 = 1;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Told {
    /// When the source said it, in seconds since 1970.
    updated: i64,
    /// What it was asked for.
    loader: LoaderKind,
    games: Vec<String>,
    /// The newest first, or nothing when the source has the project no more.
    builds: Option<Vec<ToldBuild>>,
}

/// What is kept of a build.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ToldBuild {
    id: String,
    version: String,
    stage: Stage,
    /// Those that were asked for.
    games: Vec<String>,
}

impl Staged for ToldBuild {
    fn stage(&self) -> Stage {
        self.stage
    }
}

impl Told {
    fn new(loader: LoaderKind, games: &[String], builds: Option<Vec<Build>>) -> Self {
        let kept = |build: Build| {
            let is_asked = |game: &String| games.contains(game);
            ToldBuild {
                id: build.id,
                version: shown(&build.version),
                stage: build.stage,
                games: build.games.into_iter().filter(is_asked).collect(),
            }
        };
        Self {
            updated: now(),
            loader,
            games: games.to_vec(),
            builds: builds.map(|all| all.into_iter().map(kept).collect()),
        }
    }

    /// Whether the source need not be asked about these versions now.
    fn is_enough(&self, loader: LoaderKind, games: &[String]) -> bool {
        let is_fresh = (0..FRESH).contains(&(now() - self.updated));
        is_fresh && self.loader == loader && games.iter().all(|game| self.games.contains(game))
    }
}

/// The part of the core that answers.
pub(crate) struct Look<'a> {
    /// The data folder.
    pub root: &'a Path,
    /// Whoever is asked about what is old or not known. Without one the answer is what is kept.
    pub source: Option<Arc<dyn Source>>,
    pub out: &'a Outlet,
}

impl Look<'_> {
    /// For which of these versions the preset is ready.
    pub async fn at(&self, preset: &Preset, games: Vec<String>) -> PresetGames {
        let file = self.root.join(FILE);
        let kept = on_the_disk(&file, store::read::<Kept>).await;
        let mut kept = kept.unwrap_or_else(|error| {
            self.warn(&error);
            None
        });
        let kept = kept.get_or_insert_default();
        let mut problem = None;
        if let Some(source) = &self.source {
            let answers;
            (answers, problem) = asked(source, preset, &games, kept).await;
            if let Some(error) = &problem {
                self.warn(error);
            }
            if !answers.is_empty() {
                kept.projects.extend(answers);
                kept.projects
                    .retain(|_, told| now() - told.updated < FORGOTTEN);
                let written = kept.clone();
                let saved = on_the_disk(&file, move |file| store::write(file, &written)).await;
                if let Err(error) = saved {
                    self.warn(&error);
                }
            }
        }
        table(preset, games, kept, problem)
    }

    fn warn(&self, error: &Error) {
        let line = format!("the builds of the presets: {error}");
        self.out.log(LogLevel::Warning, line);
    }
}

/// What the source says about the mods of which too little is kept, and why it did not say all.
async fn asked(
    source: &Arc<dyn Source>,
    preset: &Preset,
    games: &[String],
    kept: &Kept,
) -> (Vec<(String, Told)>, Option<Error>) {
    let loader = preset.loader;
    if games.is_empty() {
        return (Vec::new(), None);
    }
    let is_enough = |project: &str| {
        let told = kept.projects.get(project);
        told.is_some_and(|told| told.is_enough(loader, games))
    };
    let mods = preset.entries.iter().filter(|one| one.kind == Kind::Mod);
    let mut wanted: Vec<String> = mods.map(|one| one.project.clone()).collect();
    wanted.retain(|project| !is_enough(project));
    let answers = side_by_side(wanted, |project: String| {
        let (source, games) = (Arc::clone(source), games.to_vec());
        async move {
            let builds = source.builds_for(&project, loader, &games).await;
            // One without an answer does not take the answers of the others away.
            Ok(builds.map(|builds| (project, Told::new(loader, &games, builds))))
        }
    });
    let mut problem = None;
    let answers = match answers.await {
        Ok(answers) => answers,
        Err(error) => return (Vec::new(), Some(error)),
    };
    let answers = answers.into_iter().filter_map(|answer| {
        let answer = answer.map_err(|error| problem.get_or_insert(error).code);
        answer.ok()
    });
    (answers.collect(), problem)
}

fn table(preset: &Preset, games: Vec<String>, kept: &Kept, problem: Option<Error>) -> PresetGames {
    let entries = preset.entries.iter().map(|entry| {
        let told = kept.projects.get(&entry.project);
        let told = told.filter(|told| told.loader == preset.loader);
        let cells = games.iter().map(|game| cell(entry, preset, game, told));
        EntryGames {
            project: entry.project.clone(),
            kind: entry.kind,
            cells: cells.collect(),
        }
    });
    let entries: Vec<EntryGames> = entries.collect();
    let count = |mods: usize| u32::try_from(mods).unwrap_or(u32::MAX);
    let mods = || entries.iter().filter(|one| one.kind == Kind::Mod);
    let games = games.into_iter().enumerate().map(|(at, id)| {
        let cells = || mods().map(|one| &one.cells[at]);
        let is_known = cells().all(|cell| *cell != Cell::NotKnown);
        let ready = cells().filter(|cell| matches!(cell, Cell::Ready { .. }));
        PresetGame {
            id,
            ready: is_known.then(|| count(ready.count())),
        }
    });
    PresetGames {
        games: games.collect(),
        mods: count(mods().count()),
        entries,
        problem,
    }
}

/// The build is chosen as the plan does it.
fn cell(entry: &Entry, preset: &Preset, game: &String, told: Option<&Told>) -> Cell {
    if entry.kind != Kind::Mod {
        return Cell::NotAMod;
    }
    let Some(told) = told else {
        return Cell::NotKnown;
    };
    let Some(builds) = &told.builds else {
        return Cell::Gone;
    };
    if !told.games.contains(game) {
        return Cell::NotKnown;
    }
    let fits = builds.iter().filter(|build| build.games.contains(game));
    let is_named = |build: &&ToldBuild| Some(&build.id) == entry.version.as_ref();
    let named = fits.clone().find(is_named);
    let Some(build) = named.or_else(|| best(fits, preset.builds)) else {
        return Cell::Missing;
    };
    let (version, stage) = (build.version.clone(), build.stage);
    match named.is_some() || stage >= preset.builds {
        true => Cell::Ready { version, stage },
        false => Cell::Unfinished { version, stage },
    }
}

#[cfg(test)]
mod tests;
