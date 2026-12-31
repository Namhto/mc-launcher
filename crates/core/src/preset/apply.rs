//! Applies a preset to an instance that is there. The player sees the plan first, and what they have seen is what
//! happens: when something has changed meanwhile, nothing does. All of it comes, or nothing. What the player has put
//! into the instance stays as it is.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::packs::{self, PackGives, PackPlan, PacksHere, PlannedPack};
use super::plan::{Gives, Here, PlannedEntry, PresetPlan, Torn, plan};
use super::{Preset, find, java_of, one};
use crate::content::about::shown;
use crate::content::add::Adder;
use crate::content::folder::ModFile;
use crate::content::lock::{Entry, FromPreset, Reason};
use crate::content::mods::fits_of;
use crate::content::packs::PackKind;
use crate::content::packs::find::newest_game;
use crate::content::packs::online::Packer;
use crate::content::plan::{ModProblem, NamedMod, Present, What, plan as mod_plan};
use crate::content::resolve::{by_project, projects_needed};
use crate::content::update::{Applied, Seen, Settled, nothing_changed};
use crate::content::{Build, Fits, Kind, Source, Stage, iris};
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
    /// The resource packs in the order of the preset, and then the shader packs.
    pub packs: Vec<SeenPack>,
    /// Whether the resource packs that are there get the order of the preset.
    pub sorts_packs: bool,
    /// Whether they go above one of the player's own that wins now, or that nothing stood above.
    pub packs_go_above: bool,
    /// The name of the shader pack that is in use from then on, when another one is now.
    pub shader: Option<String>,
    /// What there is to say about Iris, when the shader packs need it.
    pub iris: Option<ForShaders>,
    /// The mods for another version of the game that are turned off, because Iris or a mod that it needs comes in a build
    /// that fits.
    pub turned_off: Vec<String>,
    /// Whether there is nothing to decide, and nothing that the player should read before.
    pub is_plain: bool,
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

/// One pack of a preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SeenPack {
    pub project: String,
    pub name: String,
    pub kind: PackKind,
    /// What the player reads for the version of the build that comes, or that would.
    pub version: Option<String>,
    /// How large its file is, when it is fetched.
    pub bytes: Option<u64>,
    pub result: PackResult,
    /// The player decides about it each time.
    pub is_optional: bool,
}

/// What becomes of a pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PackResult {
    Ready,
    /// It comes in its newest build, which is for this version of the game.
    ForAnother {
        game: Option<String>,
    },
    There,
    TurnedOn,
    /// The player does without it. `game` is the one that the build is for, when that is another one.
    Skipped {
        is_for_another: bool,
        game: Option<String>,
    },
    /// It has no file that the game reads.
    Missing,
    /// The source does not have it any more.
    Gone,
}

/// What the shader packs of a preset need, and the instance does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ForShaders {
    /// Iris comes, or is turned on when there is no version. It is a mod of the player's own then.
    Comes {
        project: String,
        version: Option<String>,
        stage: Option<Stage>,
        /// How large its file is, when it is fetched.
        bytes: Option<u64>,
    },
    /// The player does without it.
    Skipped { project: String },
    /// Iris, or something that it needs, has no build for this version of the game.
    NoBuild,
    /// No mod runs with this version of the game.
    NoFabric,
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
    /// The mod loader for an instance without one, when the preset has mods, or shader packs, which need a mod.
    pub loader: Option<Loader>,
}

/// Whoever applies presets: the parts that change the mods and each kind of packs.
#[derive(Clone)]
pub(crate) struct Applier {
    pub adder: Adder,
    pub packers: [Packer; 2],
}

/// All that a preset gives.
#[derive(Debug)]
pub(crate) struct Whole {
    pub mods: PresetPlan,
    pub packs: PackPlan,
    pub iris: Option<ForShaders>,
}

/// Whether the shader packs of a preset can have Iris.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IrisHere {
    /// It is there.
    There,
    Missing,
    /// There is no mod loader for it.
    NoLoader,
}

/// Works out all that a preset with this ID gives in an instance.
pub(crate) async fn whole(
    source: &Arc<dyn Source>,
    fits: &Fits,
    (id, preset): (&str, &Preset),
    (mut here, packs_here, iris_here): (Here, &PacksHere, IrisHere),
    games: &[String],
) -> Result<(Whole, Here)> {
    let game = fits.game.clone().unwrap_or_default();
    let packs = packs::plan(source, &game, preset, packs_here, &here.skipped).await?;
    let has_it = preset
        .entries
        .iter()
        .any(|one| one.kind == Kind::Mod && one.project == iris::PROJECT);
    let skipped = || ForShaders::Skipped {
        project: iris::PROJECT.to_owned(),
    };
    let is_skipped = here.skipped.contains(iris::PROJECT);
    let mut said = match iris_here {
        _ if !packs.has_shaders() => None,
        IrisHere::NoLoader => Some(ForShaders::NoFabric),
        IrisHere::There => {
            // Else it goes when it came with this preset, or as a library of one of its mods. A file that nobody knows
            // does not go, and another one must not come beside it.
            here.wants_iris = !has_it && here.there.contains_key(iris::PROJECT);
            None
        }
        IrisHere::Missing => {
            here.wants_iris = !has_it && !is_skipped;
            // One for another version is never turned on, and nobody takes it away either.
            here.set_aside(|project| project == iris::PROJECT);
            if !is_skipped {
                here.give_way_to_iris(source, fits).await?;
            }
            (!has_it && is_skipped).then(skipped)
        }
    };
    let mut mods = plan(Arc::clone(source), fits, (id, preset), &here, games).await?;
    if has_it && packs.has_shaders() && iris_here == IrisHere::Missing {
        let entry = mods.entries.iter().find(|one| one.project == iris::PROJECT);
        said = match entry.map(|one| &one.gives) {
            Some(Gives::Skipped {
                needed_by: None, ..
            }) => Some(skipped()),
            Some(Gives::Missing { .. } | Gives::Gone) => Some(ForShaders::NoBuild),
            _ => None,
        };
    }
    if here.wants_iris {
        // It does not start without what it needs.
        let lacks = mods.problems.iter().any(|one| match one {
            ModProblem::Missing { needed_by, .. } | ModProblem::Gone { needed_by, .. } => {
                needed_by.project == iris::PROJECT
            }
            _ => false,
        });
        let comes = |build: Option<&Build>| ForShaders::Comes {
            project: iris::PROJECT.to_owned(),
            version: build.map(|build| shown(&build.version)),
            stage: build.map(|build| build.stage),
            bytes: build.map(|build| build.file.size),
        };
        said = match &mods.iris {
            _ if lacks => Some(ForShaders::NoBuild),
            Some(Gives::Ready { build, .. } | Gives::Unfinished(build)) => Some(comes(Some(build))),
            Some(Gives::TurnedOn) => Some(comes(None)),
            Some(Gives::There) => None,
            _ => Some(ForShaders::NoBuild),
        };
        if said == Some(ForShaders::NoBuild) {
            here.wants_iris = false;
            here.nothing_gives_way();
            mods = plan(Arc::clone(source), fits, (id, preset), &here, games).await?;
        }
    }
    Ok((
        Whole {
            mods,
            packs,
            iris: said,
        },
        here,
    ))
}

impl Here {
    /// The files of these projects count only in a build for this version of the game.
    fn set_aside(&mut self, is_it: impl Fn(&str) -> bool) {
        let old = self.old.iter().map(|one| &one.build.project);
        for project in old.filter(|project| is_it(project)) {
            match self.fitting.get(project) {
                Some(one) => self.there.insert(project.clone(), one.clone()),
                None => self.there.remove(project),
            };
        }
    }

    /// Iris does not come, so all that it would have needed counts again. An old file of its own does not.
    fn nothing_gives_way(&mut self) {
        self.give_way.clear();
        for one in self
            .old
            .iter()
            .filter(|one| one.build.project != iris::PROJECT)
        {
            self.there
                .entry(one.build.project.clone())
                .or_insert_with(|| one.clone());
        }
    }

    /// A file of Iris, or of a mod that it needs, for another version of the game would stop the game at its start. Where
    /// a build that fits can take its place, that one comes. Without such a build Iris lacks it.
    async fn give_way_to_iris(&mut self, source: &Arc<dyn Source>, fits: &Fits) -> Result<()> {
        let has_fitting = self.fitting.contains_key(iris::PROJECT);
        let builds = source.builds(iris::PROJECT, fits).await?;
        if !has_fitting && builds.is_none_or(|builds| builds.is_empty()) {
            return Ok(());
        }
        let fitting = self.fitting.values().cloned().collect();
        let alone = mod_plan(Arc::clone(source), fits, iris::PROJECT, fitting).await?;
        self.set_aside(|project| alone.is_about(project));
        // Iris does not come then.
        let lacks =
            |one: &ModProblem| matches!(one, ModProblem::Missing { .. } | ModProblem::Gone { .. });
        if alone.problems.iter().any(lacks) {
            return Ok(());
        }
        self.give_way = self.old.clone();
        self.give_way.retain(|one| {
            let project = &one.build.project;
            project == iris::PROJECT || alone.comes_with(project)
        });
        // The player reads their names in this order, and the token stands for it.
        self.give_way.sort_by_key(|one| {
            let project = one.build.project.clone();
            (project != iris::PROJECT, project, one.file.clone())
        });
        Ok(())
    }
}

/// What was found out about an instance and a preset for it.
struct Look {
    preset: Preset,
    game: String,
    plan: Whole,
    packs: PacksHere,
    here: Here,
    seen: Seen,
    /// The presets that the instance has already.
    presets: Vec<String>,
    /// What it follows from now on, when this preset is none of them.
    links: Option<Followed>,
    /// The mod loader that it gets, when it has none and has mods of the preset afterwards.
    gets: Option<NewLoader>,
    /// The files that are on and are turned off, with the names that the player reads for them.
    give_way: Vec<GivesWay>,
}

/// A mod for another version of the game that is turned off, because a build that fits takes its place.
pub(crate) struct GivesWay {
    project: String,
    name: String,
    file: ModFile,
}

/// The mod loader for an instance that has none.
pub(crate) struct NewLoader {
    loader: Loader,
    /// How many other mods lie in its folder and load from then on.
    wakes: u32,
}

/// What a preset gives in an instance, for the player to see before it begins.
pub(crate) async fn plan_for(applier: &Applier, wish: &Wish) -> Result<PresetPlanSeen> {
    let Look {
        plan,
        game,
        links,
        gets,
        give_way,
        ..
    } = look(applier, wish).await?;
    Ok(PresetPlanSeen::of(
        plan,
        game,
        links,
        gets.as_ref(),
        &give_way,
    ))
}

/// Applies a preset, as the work of a task. `token` stands for the plan that the player has seen.
pub(crate) async fn apply(
    applier: &Applier,
    wish: &Wish,
    token: &str,
    step: &Step,
) -> Result<Text> {
    let Applier { adder, packers } = applier;
    let _turn = adder.turn(&wish.instance, step).await?;
    let id = wish.preset.clone();
    let has_packs = move |root: &Path| {
        let preset = one(root, &id)?;
        Ok(packs::KINDS
            .into_iter()
            .any(|kind| preset.packs(kind).next().is_some()))
    };
    let has_packs = on_the_disk(&adder.root, has_packs).await;
    // Nobody else changes packs meanwhile, of either kind. When the preset gets one after this look, its plan is another
    // one than the player has seen.
    let _packs_turn = match has_packs.map_err(nothing_changed)? {
        true => Some(packers[0].turn(step).await?),
        false => None,
    };
    let look = step.unless_stopped(look(applier, wish)).await;
    let Look {
        preset,
        plan,
        packs: packs_here,
        here,
        seen,
        presets,
        links,
        gets,
        give_way,
        ..
    } = look.map_err(nothing_changed)?;
    if token_of(&plan, links.as_ref(), gets.as_ref(), &give_way) != token {
        let detail = format!("{:?} for {:?}", wish.preset, wish.instance);
        let error = Error::new(ErrorCode::InvalidInput, say("preset.changed"), detail);
        return Err(nothing_changed(error));
    }
    let Whole {
        mods: plan, packs, ..
    } = plan;
    let names = |all: Vec<&str>| all.join(", ");
    let line = format!(
        "{:?} gets the preset {:?}: {} come, {} go away, and the packs {} come",
        wish.instance,
        wish.preset,
        names(plan.steps.iter().map(|one| one.name.as_str()).collect()),
        names(plan.removed.iter().map(|one| one.name.as_str()).collect()),
        names(
            packs
                .packs
                .iter()
                .filter(|one| one.comes().is_some())
                .map(|one| one.name.as_str())
                .collect()
        ),
    );
    // Nothing is in its place before all of the packs are there.
    let fetched = packs::fetch(&packers[0], &packs, step)
        .await
        .map_err(nothing_changed)?;
    // With packs alone there is nothing to go back to, and what came before can still be taken back.
    let has_mods =
        links.is_some() || gets.is_some() || !plan.steps.is_empty() || !plan.removed.is_empty();
    let about = FromPreset {
        id: wish.preset.clone(),
        name: preset.name.clone(),
        before: presets,
        adopted: adopted(&preset, &here),
        held: held(&preset, &here),
        added_loader: gets.as_ref().map(|one| one.loader.version.clone()),
    };
    let own = here
        .wants_iris
        .then(|| iris::PROJECT.to_owned())
        .into_iter()
        .collect();
    let mut settled = settled(plan, about, (own, gets.map(|one| one.loader)));
    let off: Vec<String> = give_way.iter().map(|one| one.file.name.clone()).collect();
    let give_way = give_way.into_iter().map(|one| (one.project, one.file));
    settled.give_way = give_way.collect();
    let id = wish.instance.clone();
    let place = move |root: &Path| fetched.place(root, &id);
    let placed = on_the_disk(&adder.root, place)
        .await
        .map_err(nothing_changed)?;
    let placed = Arc::new(placed);
    if has_mods && let Err(error) = adder.replace(seen, settled, step).await {
        let placed = Arc::clone(&placed);
        let take_back = move |_: &Path| {
            placed.take_back();
            Ok(())
        };
        on_the_disk(&adder.root, take_back).await?;
        return Err(nothing_changed(error));
    }
    adder.out.log(LogLevel::Info, line);
    for file in off {
        let id = &wish.instance;
        let line = format!("{file:?} of {id:?} was for another version and is off now");
        adder.out.log(LogLevel::Info, line);
    }
    let said = fill("preset.applied", &[("preset", &preset.name)]);
    let (packer, id) = (packers[0].clone(), wish.instance.clone());
    let turn_on = move |_: &Path| {
        Ok(packs::turn_on(
            &packer,
            &id,
            &packs,
            &packs_here,
            &placed,
            said,
        ))
    };
    on_the_disk(&adder.root, turn_on).await
}

/// The mods that are there, that the player did not choose, and of which the preset names the build that they have.
fn held(preset: &Preset, here: &Here) -> BTreeSet<String> {
    let mods = preset.entries.iter().filter(|one| one.kind == Kind::Mod);
    let held = mods.filter(|one| {
        let there = here.there.get(&one.project).map(|there| &there.build.id);
        let is_theirs = matches!(here.why.get(&one.project), None | Some(Reason::User));
        !is_theirs && there.is_some() && there == one.version.as_ref()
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

/// `own` are the projects that come beside the preset.
fn settled(
    plan: PresetPlan,
    about: FromPreset,
    (own, loader): (BTreeSet<String>, Option<Loader>),
) -> Settled {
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
            own,
            loader,
        }),
        ..Settled::default()
    }
}

/// Works out what to do.
async fn look(Applier { adder, packers }: &Applier, wish: &Wish) -> Result<Look> {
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
    // Java settings and resource packs need none, and shader packs come also where there is none.
    let has_shaders = preset.packs(PackKind::Shader).next().is_some();
    let can_have_iris = has_shaders && (has_loader || wish.loader.is_some());
    let fits = match preset.has_mods() || can_have_iris {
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
    let mut packers = packers.to_vec();
    packers.retain(|packer| preset.packs(packer.kind).next().is_some());
    let packs_here = PacksHere::look(&packers, &wish.instance, links.is_none()).await?;
    let mut seen = adder.see(&wish.instance).await?;
    let iris_here = match has_shaders {
        true if !can_have_iris => IrisHere::NoLoader,
        // Without a loader nothing reads it yet.
        true if has_loader && iris::is_in(&seen).await? => IrisHere::There,
        _ => IrisHere::Missing,
    };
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
    let is_old = |one: &&Present| {
        let is_known = seen.2.iter().any(|file| {
            file.path == one.file
                && known
                    .get(&file.sha512)
                    .is_some_and(|build| fits.has_game(build))
        });
        !is_known
    };
    let (old, fitting): (Vec<Present>, Vec<Present>) =
        present.iter().cloned().partition(|one| is_old(&one));
    let here = Here {
        old,
        fitting: by_project(fitting),
        there: by_project(present),
        why,
        others,
        skipped: wish.skipped.clone(),
        is_unsure: files.iter().any(|file| !known.contains_key(&file.sha512)),
        wants_iris: false,
        give_way: Vec::new(),
    };
    let about = (wish.preset.as_str(), &preset);
    let here = (here, &packs_here, iris_here);
    let (plan, here) = whole(&adder.source, &fits, about, here, &wish.games).await?;
    let mods = &plan.mods;
    // Those that are there already need it as much as those that come.
    let has_mods = !mods.steps.is_empty()
        || mods.entries.iter().any(|one| one.gives == Gives::There)
        || mods.iris == Some(Gives::There);
    let loader = wish.loader.clone().filter(|_| !has_loader && has_mods);
    let gets = loader.map(|loader| NewLoader {
        loader,
        wakes: others_on(mods, &seen, &known),
    });
    let give_way = here.give_way.iter().filter_map(|one| {
        let project = one.build.project.clone();
        let mut files = seen.2.iter();
        let file = files.find(|file| file.is_on && file.path == one.file)?;
        let mut steps = plan.mods.steps.iter();
        let step = steps.find(|step| step.project == project);
        let name = match step {
            _ if project == iris::PROJECT => iris::NAME.to_owned(),
            Some(step) => step.name.clone(),
            // Nothing takes its place: the preset names a build of Iris that needs other mods than the newest one.
            None => return None,
        };
        Some(GivesWay {
            name,
            file: file.clone(),
            project,
        })
    });
    let give_way = give_way.collect();
    Ok(Look {
        give_way,
        gets,
        links,
        game: fits.game.unwrap_or_default(),
        preset,
        plan,
        packs: packs_here,
        here,
        seen,
        presets,
    })
}

/// How many mods are on in the folder that the preset neither has nor takes away, and that none of its mods needs.
fn others_on(plan: &PresetPlan, (lock, _, files): &Seen, known: &HashMap<String, Build>) -> u32 {
    let iris = plan.iris.as_ref().map(|_| iris::PROJECT.to_owned());
    let entries = plan.entries.iter().map(|one| &one.project).chain(&iris);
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
        lock.may_load(file) && !build.is_some_and(is_of_it)
    });
    u32::try_from(others.count()).unwrap_or(u32::MAX)
}

/// Another one as soon as anything else would happen. It is good for as long as the launcher runs.
fn token_of(
    whole: &Whole,
    links: Option<&Followed>,
    gets: Option<&NewLoader>,
    give_way: &[GivesWay],
) -> String {
    let Whole {
        mods: plan,
        packs,
        iris,
    } = whole;
    let mut all = DefaultHasher::new();
    links.hash(&mut all);
    for one in give_way {
        (&one.project, &one.file.sha512).hash(&mut all);
    }
    gets.map(|one| (&one.loader.version, one.wakes))
        .hash(&mut all);
    for one in &plan.steps {
        let (is_fetched, build) = match &one.what {
            What::Fetch(build) => (true, build),
            What::TurnOn(_, build) => (false, build),
        };
        (&one.project, is_fetched, &build.file.sha512).hash(&mut all);
    }
    let said = (
        &plan.entries,
        &plan.removed,
        &plan.problems,
        &plan.torn,
        packs,
        iris,
    );
    format!("{said:?}").hash(&mut all);
    format!("{:016x}", all.finish())
}

impl PresetPlanSeen {
    pub(crate) fn of(
        whole: Whole,
        game: String,
        links: Option<Followed>,
        gets: Option<&NewLoader>,
        give_way: &[GivesWay],
    ) -> Self {
        let token = token_of(&whole, links.as_ref(), gets, give_way);
        // Two files of one mod have one name.
        let mut turned_off: Vec<String> = give_way.iter().map(|one| one.name.clone()).collect();
        turned_off.dedup();
        let is_plain = whole.is_plain() && links.as_ref().is_none_or(|links| links.off == 0);
        let Whole {
            mods: plan,
            packs,
            iris,
        } = whole;
        let fetched = plan.steps.iter().filter_map(|one| match &one.what {
            What::Fetch(build) => Some(build.file.size),
            What::TurnOn(..) => None,
        });
        let packs_fetched = packs.packs.iter().filter_map(PlannedPack::comes);
        let fetched = fetched.chain(packs_fetched.map(|build| build.file.size));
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
                || !plan.removed.is_empty()
                || packs.changes(),
            is_plain,
            iris,
            turned_off,
            sorts_packs: packs.sorts,
            packs_go_above: packs.goes_above,
            shader: packs.shader_name(),
            packs: packs.packs.into_iter().map(SeenPack::of).collect(),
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

impl Whole {
    /// Whether it all comes as the preset says.
    fn is_plain(&self) -> bool {
        let is_ready = |one: &PlannedEntry| {
            matches!(
                one.gives,
                Gives::Ready {
                    is_another: false,
                    ..
                }
            )
        };
        let mut mods = self.mods.entries.iter();
        let mut packs = self.packs.packs.iter();
        mods.all(|one| is_ready(one) && !one.is_optional)
            && packs.all(|one| matches!(one.gives, PackGives::Ready(_)) && !one.is_optional)
            && self.iris.is_none()
            && self.mods.problems.is_empty()
            && self.mods.torn.is_empty()
    }
}

impl SeenPack {
    fn of(one: PlannedPack) -> Self {
        let about = |build: &Build| (Some(shown(&build.version)), Some(build.file.size));
        let ((version, bytes), result) = match &one.gives {
            PackGives::Ready(build) => (about(build), PackResult::Ready),
            PackGives::ForAnother(build) => {
                let game = newest_game(build);
                (about(build), PackResult::ForAnother { game })
            }
            PackGives::There => ((None, None), PackResult::There),
            PackGives::TurnedOn => ((None, None), PackResult::TurnedOn),
            PackGives::Skipped {
                build,
                is_for_another,
            } => {
                let is_for_another = *is_for_another;
                let game = build
                    .as_deref()
                    .filter(|_| is_for_another)
                    .and_then(newest_game);
                let version = build.as_ref().map(|build| shown(&build.version));
                (
                    (version, None),
                    PackResult::Skipped {
                        is_for_another,
                        game,
                    },
                )
            }
            PackGives::Missing => ((None, None), PackResult::Missing),
            PackGives::Gone => ((None, None), PackResult::Gone),
        };
        Self {
            project: one.project,
            name: one.name,
            kind: one.kind,
            version,
            bytes,
            result,
            is_optional: one.is_optional,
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
