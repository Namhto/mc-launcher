//! Applies a preset to an instance that is there. The player sees the plan first, and what they have seen is what
//! happens: when something has changed meanwhile, nothing does. All of it comes, or nothing. What the player has put
//! into the instance stays as it is.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::plan::{Gives, Here, PlannedEntry, PresetPlan, Torn, plan};
use super::{Preset, find, java_of, one};
use crate::content::about::shown;
use crate::content::add::Adder;
use crate::content::lock::{Entry, FromPreset, Reason};
use crate::content::mods::fits_of;
use crate::content::plan::{ModProblem, NamedMod, Present, What};
use crate::content::resolve::{by_project, projects_needed};
use crate::content::update::{Applied, Seen, Settled, nothing_changed};
use crate::content::{Build, Fits, Kind, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::java::Followed;
use crate::loader::{Loader, Played};
use crate::store::on_the_disk;
use crate::task::Step;
use crate::text::{Text, fill, say};

/// What the player decides about before a preset is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetPlanSeen {
    /// The version of the game that the builds are for.
    pub game: String,
    /// The entries in the order of the preset, and then what comes along.
    pub mods: Vec<PlannedMod>,
    /// The mods that go away: the preset had them before, or nothing needs them any more.
    pub removed: Vec<NamedMod>,
    pub problems: Vec<ModProblem>,
    pub torn: Vec<Torn>,
    /// How many files are fetched, and how large they are together.
    pub files: u32,
    pub bytes: u64,
    /// Whether applying it changes anything.
    pub changes: bool,
    /// Whether the instance gets Fabric, because it has no mod loader yet and mods need one.
    pub adds_fabric: bool,
    /// How many mods that are in its folder already load then too, and have nothing to do with the preset.
    pub wakes: u32,
    /// What the instance follows of the Java settings once it has the preset. Nothing when it has the preset already.
    pub links: Option<Followed>,
    /// Stands for all of this. Whoever applies the preset gives it back, and so agrees to this and to nothing else.
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMod {
    pub project: String,
    pub name: String,
    pub kind: Kind,
    /// What the player reads for the version of the build that comes, or that would.
    pub version: Option<String>,
    /// How large its file is, when it is fetched.
    pub bytes: Option<u64>,
    pub result: PlannedResult,
    /// The player decides about it each time.
    pub is_optional: bool,
}

/// What becomes of a mod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlannedResult {
    /// It comes. `is_another`: not in the build that the preset names, which does not fit.
    Ready { is_another: bool },
    /// It comes, and it is not finished.
    Unfinished { stage: Stage },
    /// It gets another build than it has.
    Changed { from: String },
    /// It is there and stays as it is.
    There,
    /// It is there and is turned on.
    TurnedOn,
    /// The player does without it, but it comes when this other mod needs it.
    Skipped {
        stage: Option<Stage>,
        needed_by: Option<String>,
    },
    /// It has no build that fits. This is the newest version of the game that it has one for.
    Missing { newest_game: Option<String> },
    /// The source does not have it any more.
    Gone,
    /// Data packs cannot be applied yet.
    NotAMod,
    /// It comes because this mod needs it, or is turned on for that.
    Added { needed_by: String, is_there: bool },
}

/// A preset for an instance, and what the player has decided about it.
#[derive(Debug, Clone)]
pub(crate) struct Wish {
    pub instance: String,
    pub preset: String,
    /// The projects of the entries that stay out.
    pub skipped: BTreeSet<String>,
    /// The versions of the game, the newest first.
    pub games: Arc<Vec<String>>,
    /// The mod loader for an instance without one, when the preset has mods.
    pub loader: Option<Loader>,
}

/// What was found out about an instance and a preset for it.
struct Look {
    preset: Preset,
    game: String,
    plan: PresetPlan,
    here: Here,
    seen: Seen,
    /// The presets that the instance has already.
    presets: Vec<String>,
    /// What it follows from now on, when this preset is none of them.
    links: Option<Followed>,
    /// The mod loader that it gets, when it has none and has mods of the preset afterwards.
    gets: Option<NewLoader>,
}

/// The mod loader for an instance that has none.
pub(crate) struct NewLoader {
    loader: Loader,
    /// How many other mods lie in its folder and load from then on.
    wakes: u32,
}

/// What a preset gives in an instance, for the player to see before it begins.
pub(crate) async fn plan_for(adder: &Adder, wish: &Wish) -> Result<PresetPlanSeen> {
    let Look {
        plan,
        game,
        links,
        gets,
        ..
    } = look(adder, wish).await?;
    Ok(PresetPlanSeen::of(plan, game, links, gets.as_ref()))
}

/// Applies a preset, as the work of a task. `token` stands for the plan that the player has seen.
pub(crate) async fn apply(adder: &Adder, wish: &Wish, token: &str, step: &Step) -> Result<Text> {
    let _turn = adder.turn(&wish.instance, step).await?;
    let look = step.unless_stopped(look(adder, wish)).await;
    let Look {
        preset,
        plan,
        here,
        seen,
        presets,
        links,
        gets,
        ..
    } = look.map_err(nothing_changed)?;
    if token_of(&plan, links.as_ref(), gets.as_ref()) != token {
        let detail = format!("{:?} for {:?}", wish.preset, wish.instance);
        let error = Error::new(ErrorCode::InvalidInput, say("preset.changed"), detail);
        return Err(nothing_changed(error));
    }
    let names = |all: Vec<&str>| all.join(", ");
    let line = format!(
        "{:?} gets the preset {:?}: {} come, {} go away",
        wish.instance,
        wish.preset,
        names(plan.steps.iter().map(|one| one.name.as_str()).collect()),
        names(plan.removed.iter().map(|one| one.name.as_str()).collect()),
    );
    let about = FromPreset {
        id: wish.preset.clone(),
        name: preset.name.clone(),
        before: presets,
        adopted: adopted(&preset, &here),
        held: held(&preset, &here),
        added_loader: gets.as_ref().map(|one| one.loader.version.clone()),
    };
    let settled = settled(plan, about, gets.map(|one| one.loader));
    adder
        .replace(seen, settled, step)
        .await
        .map_err(nothing_changed)?;
    adder.out.log(LogLevel::Info, line);
    Ok(fill("preset.applied", &[("preset", &preset.name)]))
}

/// The mods that are there, that the player did not choose, and of which the preset names the build that they have.
fn held(preset: &Preset, here: &Here) -> BTreeSet<String> {
    let mods = preset.entries.iter().filter(|one| one.kind == Kind::Mod);
    let held = mods.filter(|one| {
        let there = here.there.get(&one.project);
        let is_theirs = matches!(here.why.get(&one.project), None | Some(Reason::User));
        !is_theirs && there.map(|there| &there.build.id) == one.version.as_ref()
    });
    held.map(|one| one.project.clone()).collect()
}

/// The libraries that the preset names itself, each with the project that needed it.
fn adopted(preset: &Preset, here: &Here) -> BTreeMap<String, String> {
    let mods = preset.entries.iter().filter(|one| one.kind == Kind::Mod);
    let adopted = mods.filter_map(|one| match here.why.get(&one.project)? {
        Reason::Dependency { id } => Some((one.project.clone(), id.clone())),
        _ => None,
    });
    adopted.collect()
}

fn settled(plan: PresetPlan, about: FromPreset, loader: Option<Loader>) -> Settled {
    let mut builds = BTreeMap::new();
    let (mut pinned, mut mods) = (BTreeSet::new(), BTreeSet::new());
    for one in plan.entries {
        if !matches!(one.gives, Gives::Skipped { .. }) {
            mods.insert(one.project.clone());
        }
        match one.gives {
            Gives::Changed { build, .. } => {
                pinned.insert(one.project.clone());
                builds.insert(one.project, *build);
            }
            Gives::Ready {
                is_another: false, ..
            } if one.is_pinned => {
                pinned.insert(one.project);
            }
            _ => {}
        }
    }
    Settled {
        builds,
        steps: plan.steps,
        removed: plan.removed.into_iter().map(|one| one.project).collect(),
        preset: Some(Applied {
            about,
            pinned,
            mods,
            loader,
        }),
        ..Settled::default()
    }
}

/// Works out what to do.
async fn look(adder: &Adder, wish: &Wish) -> Result<Look> {
    let (id, preset_id) = (wish.instance.clone(), wish.preset.clone());
    let read = on_the_disk(&adder.root, move |root: &Path| {
        let instance = instance::one(root, &id)?;
        let presets = instance.presets;
        let preset = one(root, &preset_id)?;
        let is_new = !presets.contains(&preset_id);
        let followed = |others| preset.followed(&preset_id, &instance.java, others);
        let links = is_new.then(|| followed(java_of(root, &presets).0));
        // One that cannot be read says nothing about what it has.
        let mut others = find(root).map(|found| found.all).unwrap_or_default();
        others.retain(|one| one.id != preset_id && presets.contains(&one.id));
        let others = others.into_iter().flat_map(|one| one.preset.entries);
        let others = others.filter(|one| one.kind == Kind::Mod);
        Ok((
            Played {
                game: instance.game.version,
                loader: instance.loader,
            },
            preset,
            links,
            others.map(|one| one.project).collect(),
            presets,
        ))
    });
    let (played, preset, links, others, presets) = read.await?;
    let has_loader = played.loader.is_some();
    // Java settings alone need none.
    let fits = match preset.has_mods() {
        true => fits_of(&Played {
            loader: played.loader.or_else(|| wish.loader.clone()),
            ..played
        })?,
        false => Fits {
            kind: Kind::Mod,
            game: Some(played.game),
            loader: Some(preset.loader),
        },
    };
    let mut seen = adder.see(&wish.instance).await?;
    let known = adder.known(&seen.2).await?;
    // The lockfile can come from somebody else. An entry that calls a file another mod than it is stands for nothing,
    // and so does one beside the true one of the same mod.
    let is_true = |entry: &Entry| {
        let build = known.get(&entry.sha512);
        build.map(|build| build.project == entry.project)
    };
    let mods = seen.0.mods().filter(|entry| is_true(entry) == Some(true));
    let sure: HashSet<String> = mods.map(|entry| entry.project.clone()).collect();
    seen.0.content.retain(|entry| {
        let project = &entry.project;
        let may_be = || entry.source.has_id(project) && !sure.contains(project);
        entry.kind != Kind::Mod || is_true(entry).unwrap_or_else(may_be)
    });
    let (lock, _, files) = &seen;
    let mut why = HashMap::new();
    let mut present = Vec::new();
    for file in files {
        let entry = lock.mod_of(file);
        let locked = entry.filter(|_| file.is_on).map(Entry::as_build);
        // One that nobody knows is a file of the player's own.
        let Some(build) = known.get(&file.sha512).cloned().or(locked) else {
            continue;
        };
        if let Some(entry) = entry {
            why.insert(build.project.clone(), entry.reason.clone());
        }
        present.push(Present {
            build,
            // The lockfile can come from somebody else, so the source says what it is called.
            name: None,
            is_on: lock.will_be_on(file),
            file: file.path.clone(),
            is_new: false,
        });
    }
    let here = Here {
        there: by_project(present),
        why,
        others,
        skipped: wish.skipped.clone(),
        is_unsure: files.iter().any(|file| !known.contains_key(&file.sha512)),
    };
    let source = Arc::clone(&adder.source);
    let about = (wish.preset.as_str(), &preset);
    let plan = plan(source, &fits, about, &here, &wish.games).await?;
    // Those that are there already need it as much as those that come.
    let has_mods =
        !plan.steps.is_empty() || plan.entries.iter().any(|one| one.gives == Gives::There);
    let loader = wish.loader.clone().filter(|_| !has_loader && has_mods);
    let gets = loader.map(|loader| NewLoader {
        loader,
        wakes: others_on(&plan, &seen, &known),
    });
    Ok(Look {
        gets,
        links,
        game: fits.game.unwrap_or_default(),
        preset,
        plan,
        here,
        seen,
        presets,
    })
}

/// How many mods are on in the folder that the preset neither has nor takes away, and that none of its mods needs.
fn others_on(plan: &PresetPlan, (lock, _, files): &Seen, known: &HashMap<String, Build>) -> u32 {
    let entries = plan.entries.iter().map(|one| &one.project);
    let added = plan.added.iter().map(|one| &one.project);
    let removed = plan.removed.iter().map(|one| &one.project);
    let removed: HashSet<&String> = removed.collect();
    let there = files.iter().filter_map(|file| known.get(&file.sha512));
    let coming = plan.steps.iter().map(|one| match &one.what {
        What::Fetch(build) | What::TurnOn(_, build) => build.as_ref(),
    });
    // A folder can have the same file many times.
    let by_file: HashMap<&String, &Build> = there
        .chain(coming)
        .map(|build| (&build.file.sha512, build))
        .collect();
    let builds: Vec<&Build> = by_file.into_values().collect();
    let mut by_project: HashMap<&String, Vec<&Build>> = HashMap::new();
    for build in &builds {
        by_project.entry(&build.project).or_default().push(build);
    }
    // What its mods need is there already or comes along, and can need something as well. The builds say so, because the
    // lockfile can come from somebody else.
    let mut of_it: HashSet<String> = HashSet::new();
    let mut next: Vec<String> = entries.chain(added).cloned().collect();
    while let Some(project) = next.pop() {
        if !of_it.insert(project.clone()) {
            continue;
        }
        for build in by_project.get(&project).into_iter().flatten() {
            let needed = projects_needed(build, builds.iter().copied()).flatten();
            next.extend(needed);
        }
    }
    let others = files.iter().filter(|file| {
        let build = known.get(&file.sha512);
        let is_of_it =
            |build: &Build| of_it.contains(&build.project) || removed.contains(&build.project);
        lock.will_be_on(file) && !build.is_some_and(is_of_it)
    });
    u32::try_from(others.count()).unwrap_or(u32::MAX)
}

/// Another one as soon as anything else would happen. It is good for as long as the launcher runs.
fn token_of(plan: &PresetPlan, links: Option<&Followed>, gets: Option<&NewLoader>) -> String {
    let mut all = DefaultHasher::new();
    links.hash(&mut all);
    gets.map(|one| (&one.loader.version, one.wakes))
        .hash(&mut all);
    for one in &plan.steps {
        let (is_fetched, build) = match &one.what {
            What::Fetch(build) => (true, build),
            What::TurnOn(_, build) => (false, build),
        };
        (&one.project, is_fetched, &build.file.sha512).hash(&mut all);
    }
    let said = (&plan.entries, &plan.removed, &plan.problems, &plan.torn);
    format!("{said:?}").hash(&mut all);
    format!("{:016x}", all.finish())
}

impl PresetPlanSeen {
    pub(crate) fn of(
        plan: PresetPlan,
        game: String,
        links: Option<Followed>,
        gets: Option<&NewLoader>,
    ) -> Self {
        let token = token_of(&plan, links.as_ref(), gets);
        let fetched = plan.steps.iter().filter_map(|one| match &one.what {
            What::Fetch(build) => Some(build.file.size),
            What::TurnOn(..) => None,
        });
        let fetched: Vec<u64> = fetched.collect();
        let added = plan.added.into_iter().map(|one| PlannedMod {
            result: PlannedResult::Added {
                needed_by: one.needed_by.name,
                is_there: one.build.is_none(),
            },
            version: one.build.as_ref().map(|build| shown(&build.version)),
            bytes: one.build.as_ref().map(|build| build.file.size),
            project: one.project,
            name: one.name,
            kind: Kind::Mod,
            is_optional: false,
        });
        let entries = plan.entries.into_iter().map(PlannedMod::of);
        Self {
            game,
            mods: entries.chain(added).collect(),
            changes: links.is_some()
                || gets.is_some()
                || !plan.steps.is_empty()
                || !plan.removed.is_empty(),
            adds_fabric: gets.is_some(),
            wakes: gets.map_or(0, |one| one.wakes),
            links,
            removed: plan.removed,
            problems: plan.problems,
            torn: plan.torn,
            files: u32::try_from(fetched.len()).unwrap_or(u32::MAX),
            bytes: fetched.iter().fold(0, |all, one| all.saturating_add(*one)),
            token,
        }
    }
}

impl PlannedMod {
    fn of(one: PlannedEntry) -> Self {
        let kind = match one.gives {
            Gives::NotAMod => Kind::DataPack,
            _ => Kind::Mod,
        };
        let about = |build: &Build| (Some(shown(&build.version)), Some(build.file.size));
        let ((version, bytes), result) = match one.gives {
            Gives::Ready { build, is_another } => {
                (about(&build), PlannedResult::Ready { is_another })
            }
            Gives::Unfinished(build) => {
                let stage = build.stage;
                (about(&build), PlannedResult::Unfinished { stage })
            }
            Gives::Changed { build, from } => {
                let from = shown(&from);
                (about(&build), PlannedResult::Changed { from })
            }
            Gives::There => ((None, None), PlannedResult::There),
            Gives::TurnedOn => ((None, None), PlannedResult::TurnedOn),
            Gives::Skipped { build, needed_by } => {
                let stage = build.as_ref().map(|build| build.stage);
                let needed_by = needed_by.map(|one| one.name);
                let (version, bytes) = build.as_deref().map_or((None, None), about);
                let bytes = bytes.filter(|_| needed_by.is_some());
                (
                    (version, bytes),
                    PlannedResult::Skipped { stage, needed_by },
                )
            }
            Gives::Missing { newest_game } => {
                ((None, None), PlannedResult::Missing { newest_game })
            }
            Gives::Gone => ((None, None), PlannedResult::Gone),
            Gives::NotAMod => ((None, None), PlannedResult::NotAMod),
        };
        Self {
            project: one.project,
            name: one.name,
            kind,
            version,
            bytes,
            result,
            is_optional: one.is_optional,
        }
    }
}

#[cfg(test)]
mod tests;
