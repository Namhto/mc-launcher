//! For which versions of the game a preset is ready: which build each of its mods has for each version of which the
//! player has an instance. What the source said is kept in the cache, so that there is an answer at once, and the
//! source is asked again when that is old. Nothing is worked out about the libraries that the mods need: that is the
//! plan (`plan.rs`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::packs::pack_for;
use super::{Entry, Preset};
use crate::Outlet;
use crate::content::about::shown;
use crate::content::packs::find::{fits, is_for, newest_game};
use crate::content::packs::pack_kind;
use crate::content::resolve::{Staged, best, is_mod};
use crate::content::{Build, Kind, Source, Stage, side_by_side};
use crate::error::{Error, ErrorCode};
use crate::event::LogLevel;
use crate::loader::LoaderKind;
use crate::meta::description::is_file_name;
use crate::meta::list::now;
use crate::store::{self, Document, on_the_disk};

/// Where the answers are kept, inside the data folder.
pub(crate) const FILE: &str = "cache/preset-builds.json";

/// How many seconds an answer holds before the source is asked again.
const FRESH: i64 = 60 * 60;
/// After how many seconds an answer goes that nobody has asked for again.
const FORGOTTEN: i64 = 60 * 60 * 24 * 30;
/// How many versions of the game the table has at most, and how long the name of one is, in bytes.
const MOST_GAMES: usize = 50;
const LONGEST_GAME: usize = 64;
/// How many mods the source is asked about at once.
const AT_ONCE: usize = 8;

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
    /// Whether the loader of the preset is there for it. Without it no mod can be, and nothing is counted.
    pub has_loader: bool,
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
    /// A pack without a build for this version. Its newest one comes, and this is the version that it is for.
    ForAnother {
        version: String,
        stage: Stage,
        game: Option<String>,
    },
    Missing,
    /// The source does not have the project any more.
    Gone,
    /// The source has not said it yet.
    NotKnown,
    /// The loader of the preset is not there for this version.
    NoLoader,
    /// It is a data pack, which cannot be applied yet.
    NotAMod,
}

/// What the source said about the mods of the presets, by their projects.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    projects: BTreeMap<String, Told>,
    /// The same for the packs.
    #[serde(default)]
    packs: BTreeMap<String, ToldPack>,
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

/// What is kept of a pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ToldPack {
    updated: i64,
    /// The build that the preset names.
    named: Option<String>,
    /// What comes for each version that it was asked for, or nothing when the source has the project no more.
    comes: Option<BTreeMap<String, Option<ComingPack>>>,
    games: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ComingPack {
    version: String,
    stage: Stage,
    is_for_it: bool,
    /// The newest version of the game that it is for.
    game: Option<String>,
}

impl ToldPack {
    /// The build for each version is chosen as the plan does it.
    fn new(named: Option<String>, games: &[String], builds: Option<&[Build]>) -> Self {
        let coming = |game: &String, builds: &[Build]| {
            let build = pack_for(builds, named.as_deref(), game)?;
            Some(ComingPack {
                version: shown(&build.version),
                stage: build.stage,
                is_for_it: is_for(build, game),
                game: newest_game(build),
            })
        };
        Self {
            updated: now(),
            comes: builds.map(|builds| {
                let games = games.iter();
                games
                    .map(|game| (game.clone(), coming(game, builds)))
                    .collect()
            }),
            games: games.to_vec(),
            named,
        }
    }

    fn is_enough(&self, named: Option<&String>, games: &[String]) -> bool {
        is_fresh(self.updated)
            && self.named.as_ref() == named
            && games.iter().all(|game| self.games.contains(game))
    }
}

fn is_fresh(updated: i64) -> bool {
    (0..FRESH).contains(&(now() - updated))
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
            builds: builds.map(|all| all.into_iter().filter(is_mod).map(kept).collect()),
        }
    }

    /// Whether the source need not be asked about these versions now.
    fn is_enough(&self, loader: LoaderKind, games: &[String]) -> bool {
        is_fresh(self.updated)
            && self.loader == loader
            && games.iter().all(|game| self.games.contains(game))
    }
}

/// A version of the game, and whether the loader of the presets is there for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Column {
    pub id: String,
    pub has_loader: bool,
}

/// The versions of the game that the table has, of all those that the instances name. `order` is the list of Mojang, the
/// newest first, and one that it does not have comes last. An instance can come from somebody else, so what cannot be
/// the name of a version is left out: all of them stand in one question.
pub(crate) fn columns(of: impl Iterator<Item = String>, order: &[String]) -> Vec<String> {
    let is_name =
        |game: &String| game.len() <= LONGEST_GAME && is_file_name(game) && shown(game) == *game;
    let games: BTreeSet<String> = of.filter(is_name).collect();
    let mut games: Vec<String> = games.into_iter().rev().collect();
    let place = |game: &String| order.iter().position(|one| one == game);
    games.sort_by_key(|game| place(game).unwrap_or(usize::MAX));
    games.truncate(MOST_GAMES);
    games
}

/// The part of the core that answers.
pub(crate) struct Look<'a> {
    /// The data folder.
    pub root: &'a Path,
    /// Whoever is asked about what is old or not known. Without one the answer is what is kept.
    pub source: Option<Arc<dyn Source>>,
    /// Whether somebody still waits for the answer. Without that no more is asked, and the answer has gaps that no
    /// `problem` explains: nobody shows it.
    pub is_wanted: &'a (dyn Fn() -> bool + Sync),
    pub out: &'a Outlet,
}

impl Look<'_> {
    /// For which of these versions the preset is ready.
    pub async fn at(&self, preset: &Preset, games: Vec<Column>) -> PresetGames {
        let for_mods = games.iter().filter(|game| game.has_loader);
        let for_mods: Vec<String> = for_mods.map(|game| game.id.clone()).collect();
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
            let all: Vec<String> = games.iter().map(|game| game.id.clone()).collect();
            let both = (for_mods.as_slice(), all.as_slice());
            (answers, problem) = asked(source, preset, both, kept, self.is_wanted).await;
            if let Some(error) = &problem {
                self.warn(error);
            }
            if !answers.is_empty() {
                for answer in answers {
                    match answer {
                        Answered::Mod(project, told) => {
                            kept.projects.insert(project, told);
                        }
                        Answered::Pack(project, told) => {
                            kept.packs.insert(project, told);
                        }
                    }
                }
                let here: HashSet<&str> = preset
                    .entries
                    .iter()
                    .map(|one| one.project.as_str())
                    .collect();
                kept.projects.retain(|project, told| {
                    here.contains(project.as_str()) || now() - told.updated < FORGOTTEN
                });
                kept.packs.retain(|project, told| {
                    here.contains(project.as_str()) || now() - told.updated < FORGOTTEN
                });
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

/// What the source said about one project.
enum Answered {
    Mod(String, Told),
    Pack(String, ToldPack),
}

/// What the source says about the entries of which too little is kept, and why it did not say all. Mods are asked for the
/// versions that the loader is there for, and packs for `all`.
async fn asked(
    source: &Arc<dyn Source>,
    preset: &Preset,
    (games, all): (&[String], &[String]),
    kept: &Kept,
    is_wanted: &(dyn Fn() -> bool + Sync),
) -> (Vec<Answered>, Option<Error>) {
    let loader = preset.loader;
    let is_enough = |project: &str| {
        let told = kept.projects.get(project);
        told.is_some_and(|told| told.is_enough(loader, games))
    };
    let mut wanted: Vec<Entry> = preset.entries.clone();
    wanted.retain(|one| match (one.kind, pack_kind(one.kind)) {
        (Kind::Mod, _) => !games.is_empty() && !is_enough(&one.project),
        (_, Some(_)) => {
            let told = kept.packs.get(&one.project);
            !all.is_empty() && !told.is_some_and(|told| told.is_enough(one.version.as_ref(), all))
        }
        _ => false,
    });
    let mut told = Vec::new();
    let mut problem = None;
    let mut is_away = false;
    for some in wanted.chunks(AT_ONCE) {
        if !is_wanted() {
            break;
        }
        let answers = side_by_side(some.to_vec(), |one: Entry| {
            let (source, games, all) = (Arc::clone(source), games.to_vec(), all.to_vec());
            async move {
                let project = one.project;
                // One without an answer does not take the answers of the others away.
                Ok(match pack_kind(one.kind) {
                    None => {
                        let builds = source.builds_for(&project, loader, &games).await;
                        builds
                            .map(|builds| Answered::Mod(project, Told::new(loader, &games, builds)))
                    }
                    Some(kind) => {
                        let builds = source.builds(&project, &fits(kind, None)).await;
                        builds.map(|builds| {
                            let told = ToldPack::new(one.version, &all, builds.as_deref());
                            Answered::Pack(project, told)
                        })
                    }
                })
            }
        });
        let answers = match answers.await {
            Ok(answers) => answers,
            Err(error) => return (told, Some(error)),
        };
        for answer in answers {
            match answer {
                Ok(answer) => told.push(answer),
                Err(error) => {
                    is_away |= matches!(error.code, ErrorCode::Network | ErrorCode::Unavailable);
                    problem = problem.or(Some(error));
                }
            }
        }
        // Each of the others would wait as long for a source that is not there.
        if is_away {
            break;
        }
    }
    (told, problem)
}

fn table(preset: &Preset, games: Vec<Column>, kept: &Kept, problem: Option<Error>) -> PresetGames {
    let entries = preset.entries.iter().map(|entry| {
        let told = kept.projects.get(&entry.project);
        let told = told.filter(|told| told.loader == preset.loader);
        let told_pack = kept.packs.get(&entry.project);
        let told_pack = told_pack.filter(|told| told.named == entry.version);
        let cells = games.iter().map(|game| match pack_kind(entry.kind) {
            Some(_) => cell_of_pack(&game.id, told_pack),
            None => cell(entry, preset, game, told),
        });
        EntryGames {
            project: entry.project.clone(),
            kind: entry.kind,
            cells: cells.collect(),
        }
    });
    let entries: Vec<EntryGames> = entries.collect();
    let count = |mods: usize| u32::try_from(mods).unwrap_or(u32::MAX);
    let mods = || entries.iter().filter(|one| one.kind == Kind::Mod);
    let games = games
        .into_iter()
        .enumerate()
        .map(|(at, Column { id, has_loader })| {
            let cells = || mods().map(|one| &one.cells[at]);
            let is_known = cells().all(|cell| *cell != Cell::NotKnown);
            let ready = cells().filter(|cell| matches!(cell, Cell::Ready { .. }));
            PresetGame {
                id,
                has_loader,
                ready: (has_loader && is_known).then(|| count(ready.count())),
            }
        });
    PresetGames {
        games: games.collect(),
        mods: count(mods().count()),
        entries,
        problem,
    }
}

fn cell_of_pack(game: &str, told: Option<&ToldPack>) -> Cell {
    let Some(told) = told else {
        return Cell::NotKnown;
    };
    let Some(comes) = &told.comes else {
        return Cell::Gone;
    };
    match comes.get(game).cloned() {
        None => Cell::NotKnown,
        Some(None) => Cell::Missing,
        Some(Some(ComingPack {
            version,
            stage,
            is_for_it: true,
            ..
        })) => Cell::Ready { version, stage },
        Some(Some(ComingPack {
            version,
            stage,
            game,
            ..
        })) => Cell::ForAnother {
            version,
            stage,
            game,
        },
    }
}

/// The build is chosen as the plan does it.
fn cell(entry: &Entry, preset: &Preset, game: &Column, told: Option<&Told>) -> Cell {
    if entry.kind != Kind::Mod {
        return Cell::NotAMod;
    }
    if !game.has_loader {
        return Cell::NoLoader;
    }
    let game = &game.id;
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
