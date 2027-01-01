//! What a preset gives of its packs in an instance, and how they come there. A pack never stays out for its version:
//! when it has no build for that of the instance, it comes in its newest one, and the player reads which version that
//! is for.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::Preset;
use crate::content::lock::{Entry, Lock};
use crate::content::packs::add::{not_added, settle};
use crate::content::packs::find::{best, fits, is_for};
use crate::content::packs::online::{Packer, take_back};
use crate::content::packs::{PackKind, is_pack_name, on_later};
use crate::content::{Build, Source, side_by_side};
use crate::error::Result;
use crate::instance;
use crate::signs::on_one_line;
use crate::store::aside::{Aside, PACKS};
use crate::store::on_the_disk;
use crate::task::Step;
use crate::text::{Text, say};

pub(super) const KINDS: [PackKind; 2] = [PackKind::Resource, PackKind::Shader];

/// How many packs the source is asked about at once.
const AT_ONCE: usize = 8;

/// The packs of an instance. A new one has nothing yet.
#[derive(Debug, Default)]
pub(crate) struct PacksHere {
    /// The names of the files, by the kinds and the projects.
    pub files: HashMap<(PackKind, String), String>,
    /// The files that are on, or will be once the game has ended, beginning with the one that wins.
    pub on: Vec<(PackKind, String)>,
    /// The instance has the preset already.
    pub has_it: bool,
    /// The player chooses the resource pack in the game, and there is no list of those that are on.
    pub is_in_game: bool,
}

impl PacksHere {
    /// What is in an instance. `packers` has one for each kind that matters.
    pub async fn look(packers: &[Packer], id: &str, has_it: bool) -> Result<Self> {
        let mut here = Self {
            has_it,
            ..Self::default()
        };
        for packer in packers {
            let kind = packer.kind;
            let files = packer.files(id).await?;
            here.files.extend(
                files
                    .into_iter()
                    .map(|(project, file)| ((kind, project), file)),
            );
            let id = id.to_owned();
            let look = move |root: &Path| {
                Ok((
                    on_later(root, &id, kind)?,
                    instance::one(root, &id)?.pack_in_game,
                ))
            };
            let (on, is_in_game) = on_the_disk(&packer.root, look).await?;
            here.on.extend(on.into_iter().map(|file| (kind, file)));
            here.is_in_game = is_in_game;
        }
        Ok(here)
    }

    fn file_of(&self, kind: PackKind, project: &str) -> Option<&String> {
        self.files.get(&(kind, project.to_owned()))
    }
}

/// What becomes of the packs of a preset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackPlan {
    /// The resource packs in the order of the preset, and then the shader packs.
    pub packs: Vec<PlannedPack>,
    /// The resource packs are on in another order than that of the preset, and get that.
    pub sorts: bool,
    /// They go above a resource pack of the player that wins over them now, or will be on beside them.
    pub goes_above: bool,
    /// The project of the shader pack that is in use then, when another one was before.
    pub shader: Option<String>,
}

/// One pack of a preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedPack {
    pub project: String,
    /// What it is called.
    pub name: String,
    pub kind: PackKind,
    pub gives: PackGives,
    /// The player decides about it each time.
    pub is_optional: bool,
}

/// What becomes of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackGives {
    /// It comes in a build for the version of the game.
    Ready(Box<Build>),
    /// It comes in its newest build, which is for another version.
    ForAnother(Box<Build>),
    /// The instance has it, and it stays as it is.
    There,
    /// The instance has it turned off.
    TurnedOn,
    /// The player does without it. The build is the one that would come.
    Skipped {
        build: Option<Box<Build>>,
        is_for_another: bool,
    },
    /// It has no file that the game reads.
    Missing,
    /// The source does not have it any more.
    Gone,
}

impl PlannedPack {
    /// The build that is fetched.
    pub(crate) fn comes(&self) -> Option<&Build> {
        match &self.gives {
            PackGives::Ready(build) | PackGives::ForAnother(build) => Some(build),
            _ => None,
        }
    }

    /// Whether the instance has it afterwards.
    pub(crate) fn is_there(&self) -> bool {
        self.comes().is_some() || matches!(self.gives, PackGives::There | PackGives::TurnedOn)
    }

    /// Whether it comes or is turned on.
    fn is_new(&self) -> bool {
        self.comes().is_some() || self.gives == PackGives::TurnedOn
    }
}

impl PackPlan {
    fn of(&self, kind: PackKind) -> impl Iterator<Item = &PlannedPack> {
        self.packs
            .iter()
            .filter(move |one| one.kind == kind && one.is_there())
    }

    /// Whether the instance has shader packs of the preset then.
    pub fn has_shaders(&self) -> bool {
        self.of(PackKind::Shader).next().is_some()
    }

    /// The name of the shader pack that is in use then, when another one was before.
    pub fn shader_name(&self) -> Option<String> {
        let mut shaders = self.of(PackKind::Shader);
        let one = shaders.find(|one| Some(&one.project) == self.shader.as_ref());
        one.map(|one| one.name.clone())
    }

    /// Whether anything changes, apart from what the first time brings.
    pub fn changes(&self) -> bool {
        self.sorts || self.goes_above || self.packs.iter().any(PlannedPack::is_new)
    }
}

/// The build that comes: the one that the preset names, or the best for the version of the game.
pub(super) fn pack_for<'a>(
    builds: &'a [Build],
    named: Option<&str>,
    game: &str,
) -> Option<&'a Build> {
    let mut there = builds.iter().filter(|one| is_pack_name(&one.file.name));
    let named = there.find(|one| Some(one.id.as_str()) == named);
    named.or_else(|| best(builds, game))
}

/// Works out what becomes of the packs of a preset, in the order of the preset.
pub(crate) async fn plan(
    source: &Arc<dyn Source>,
    game: &str,
    preset: &Preset,
    here: &PacksHere,
    skipped: &BTreeSet<String>,
) -> Result<PackPlan> {
    let all = || {
        KINDS
            .into_iter()
            .flat_map(|kind| preset.packs(kind).map(move |one| (kind, one)))
    };
    let projects: BTreeSet<String> = all().map(|(_, one)| one.project.clone()).collect();
    let projects: Vec<String> = projects.into_iter().collect();
    if projects.is_empty() {
        return Ok(PackPlan::default());
    }
    let new = all().filter(|(kind, one)| here.file_of(*kind, &one.project).is_none());
    let new: Vec<(PackKind, String)> = new.map(|(kind, one)| (kind, one.project.clone())).collect();
    let mut builds = HashMap::new();
    for some in new.chunks(AT_ONCE) {
        let answers = side_by_side(some.to_vec(), |(kind, project): (PackKind, String)| {
            let source = Arc::clone(source);
            async move {
                let builds = source.builds(&project, &fits(kind, None)).await?;
                Ok(((kind, project), builds))
            }
        });
        builds.extend(answers.await?);
    }
    let names: BTreeMap<String, String> = source
        .projects_of(&projects)
        .await?
        .into_iter()
        .map(|(id, project)| (id, on_one_line(&project.name)))
        .collect();

    let is_on = |kind: PackKind, project: &str| {
        let file = here.file_of(kind, project);
        file.is_some_and(|file| here.on.iter().any(|(of, on)| *of == kind && on == file))
    };
    let packs = all().map(|(kind, entry)| {
        let project = &entry.project;
        let gives = if here.file_of(kind, project).is_some() {
            // Only one shader pack is on, and which one that is comes below.
            match kind.is_resource() && !here.is_in_game && !is_on(kind, project) {
                true => PackGives::TurnedOn,
                false => PackGives::There,
            }
        } else {
            let found = builds.get(&(kind, project.clone()));
            let build = match found {
                Some(Some(all)) => pack_for(all, entry.version.as_deref(), game).cloned(),
                _ => None,
            };
            match build.map(Box::new) {
                None if !matches!(found, Some(Some(_))) => PackGives::Gone,
                build if skipped.contains(project) => PackGives::Skipped {
                    is_for_another: build.as_ref().is_some_and(|build| !is_for(build, game)),
                    build,
                },
                None => PackGives::Missing,
                Some(build) if is_for(&build, game) => PackGives::Ready(build),
                Some(build) => PackGives::ForAnother(build),
            }
        };
        let unknown = || {
            let name = kind.pick(say("packs.unknown"), say("shaders.unknown"));
            entry.slug.clone().unwrap_or_else(|| name.to_string())
        };
        PlannedPack {
            name: names.get(project).cloned().unwrap_or_else(unknown),
            project: project.clone(),
            kind,
            gives,
            is_optional: entry.optional,
        }
    });
    let mut packs: Vec<PlannedPack> = packs.collect();
    // The first one that is there. Once the instance has the preset, the player has chosen, unless that one is new.
    let mut shaders = packs.iter_mut();
    let shader = shaders.find(|one| one.kind == PackKind::Shader && one.is_there());
    let shader = shader.filter(|one| !is_on(one.kind, &one.project));
    let shader = shader.filter(|one| !here.has_it || one.comes().is_some());
    let shader = shader.map(|one| {
        if one.gives == PackGives::There {
            one.gives = PackGives::TurnedOn;
        }
        one.project.clone()
    });
    let place = |one: &PlannedPack| {
        let file = here.file_of(one.kind, &one.project)?;
        here.on
            .iter()
            .position(|(kind, on)| *kind == one.kind && on == file)
    };
    let resources = packs.iter().filter(|one| one.kind.is_resource());
    let places: Vec<usize> = resources.clone().filter_map(place).collect();
    let sorts = !here.is_in_game && !places.is_sorted();
    let of_the_preset = |file: &String| {
        let mut files = resources
            .clone()
            .filter_map(|one| here.file_of(one.kind, &one.project));
        files.any(|one| one == file)
    };
    let own = here
        .on
        .iter()
        .position(|(kind, on)| kind.is_resource() && !of_the_preset(on));
    // One that is not on yet has no place, and goes to the top.
    let is_below = |one: &PlannedPack| own < place(one).or(Some(usize::MAX));
    let is_put = !here.has_it || sorts || resources.clone().any(PlannedPack::is_new);
    let mut there = resources.filter(|one| one.is_there());
    let goes_above = !here.is_in_game && own.is_some() && is_put && there.any(is_below);
    Ok(PackPlan {
        sorts,
        goes_above,
        packs,
        shader,
    })
}

/// The packs that have come, where they wait until everything else is ready as well.
pub(crate) struct Fetched {
    aside: Aside,
    packs: Vec<Waiting>,
}

struct Waiting {
    pack: PlannedPack,
    build: Build,
    path: PathBuf,
}

/// The packs that are in their places.
pub(crate) struct Placed {
    instance: PathBuf,
    /// Where each file is now, and where it was.
    moved: Vec<(PathBuf, PathBuf)>,
    /// The entries of the lockfile that are new, each with the one of the same project before it.
    entries: Vec<(Entry, Option<Entry>)>,
    files: HashMap<(PackKind, String), String>,
    /// It goes when nothing can be taken back any more.
    _aside: Aside,
}

/// Fetches the packs of a plan. They are not in the instance yet.
pub(crate) async fn fetch(packer: &Packer, plan: &PackPlan, step: &Step) -> Result<Fetched> {
    let aside = Aside::new(&packer.root, PACKS);
    let (mut packs, mut files) = (Vec::new(), Vec::new());
    for (at, pack) in plan.packs.iter().enumerate() {
        let Some(build) = pack.comes() else { continue };
        // Two packs can have the same name for their files.
        let file = build.file.into_folder(&aside.path().join(at.to_string()))?;
        packs.push(Waiting {
            build: build.clone(),
            pack: pack.clone(),
            path: file.target.clone(),
        });
        files.push(file);
    }
    if !files.is_empty() {
        packer.fetch(files, step).await?;
    }
    Ok(Fetched { aside, packs })
}

impl Fetched {
    /// Puts all of them into an instance, turned off, or none. It blocks.
    pub fn place(self, root: &Path, id: &str) -> Result<Placed> {
        // An instance that is gone does not come back.
        instance::game_of(root, id)?;
        let mut placed = Placed {
            instance: instance::folder_of(root, id)?,
            moved: Vec::new(),
            entries: Vec::new(),
            files: HashMap::new(),
            _aside: self.aside,
        };
        let put = placed.put(root, id, self.packs);
        put.inspect_err(|_| placed.take_back()).map(|()| placed)
    }
}

impl Placed {
    fn put(&mut self, root: &Path, id: &str, packs: Vec<Waiting>) -> Result<()> {
        for Waiting { pack, build, path } in packs {
            let folder = instance::packs_of(root, id, pack.kind)?;
            fs::create_dir_all(&folder).map_err(|error| not_added(&folder, &error))?;
            let (file, is_new) = settle(&path, &folder, &build.file.name)?;
            if is_new {
                self.moved.push((folder.join(&file), path));
            }
            let entry = Entry::of_pack(pack.kind, &build, &pack.name, &file);
            self.entries.push((entry, None));
            self.files.insert((pack.kind, pack.project), file);
        }
        if self.entries.is_empty() {
            return Ok(());
        }
        let entries = &mut self.entries;
        Lock::change_packs(&self.instance, |lock| {
            for (entry, before) in entries {
                *before = lock.of_mut(entry.kind, &entry.project).cloned();
                lock.put(entry.clone());
            }
        })
    }

    /// Takes them out again, as far as that can be done. It blocks.
    pub fn take_back(&self) {
        take_back(&self.moved);
        let _ = Lock::change_packs(&self.instance, |lock| {
            for (entry, before) in &self.entries {
                lock.content.retain(|one| one != entry);
                before.iter().cloned().for_each(|before| lock.put(before));
            }
        });
    }
}

/// Turns on what the plan says, and gives back what the player reads. It blocks.
pub(crate) fn turn_on(
    packer: &Packer,
    id: &str,
    plan: &PackPlan,
    here: &PacksHere,
    placed: &Placed,
    said: Text,
) -> Text {
    let file_of = |one: &PlannedPack| {
        let new = placed.files.get(&(one.kind, one.project.clone()));
        new.or_else(|| here.file_of(one.kind, &one.project))
            .cloned()
    };
    let turn_on = |kind: PackKind, files: Vec<String>, said: Text| match files.is_empty() {
        true => said,
        false => packer.changer.turn_on_new(id, kind, &files, said),
    };
    // All of them, so that they are in the order of the preset, above those of the player.
    let is_changed = plan.sorts || plan.of(PackKind::Resource).any(PlannedPack::is_new);
    let resources = plan
        .of(PackKind::Resource)
        .filter(|_| !here.has_it || is_changed);
    let said = turn_on(
        PackKind::Resource,
        resources.filter_map(file_of).collect(),
        said,
    );
    let shader = plan
        .of(PackKind::Shader)
        .filter(|one| Some(&one.project) == plan.shader.as_ref());
    turn_on(PackKind::Shader, shader.filter_map(file_of).collect(), said)
}

#[cfg(test)]
pub(crate) mod tests;
