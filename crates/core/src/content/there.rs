//! The mods that are in an instance, what the source says they are, and which of them give way to builds that fit.
//! Whoever adds a mod, brings Iris or applies a preset looks here, so that all of them see the same.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use super::add::Adder;
use super::folder::ModFile;
use super::lock::{Entry, Lock};
use super::plan::{Called, Names, Plan, Present, Step, plan};
use super::resolve::{by_project, with_answers};
use super::update::Seen;
use super::{Build, Fits, Kind, Source};
use crate::error::Result;

/// What was found out about the mods of an instance.
pub(crate) struct There {
    /// The lockfile says nothing in it any more that the source knows better.
    pub seen: Seen,
    /// What the source says of the files, by their hashes.
    pub known: HashMap<String, Build>,
    pub mods: Mods,
}

/// The files of which somebody can say what they are. Those for the version of the game come first, so of two files of
/// one mod that are both on, or both off, such a one counts.
#[derive(Debug, Clone, Default)]
pub(crate) struct Mods(Vec<Mod>);

#[derive(Debug, Clone)]
pub(crate) struct Mod {
    pub file: ModFile,
    pub present: Present,
    fit: Fit,
}

/// Whether a file is for the version of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Fits,
    ForAnother,
    /// The source does not know the file, and only the lockfile says what it is.
    Unsaid,
}

/// What comes with a mod, and what gives way to that.
pub(crate) struct Coming {
    pub plan: Plan,
    /// All files that a build that fits takes the place of, on or off.
    pub old: Vec<Mod>,
    /// What the mods are called of which a file that fits is on already beside the old one.
    beside: BTreeMap<String, String>,
}

/// Looks at the mods of an instance, and asks the source what they are.
pub(crate) async fn look(adder: &Adder, id: &str, fits: &Fits) -> Result<There> {
    let mut seen = adder.see(id).await?;
    let known = adder.known(&seen.2).await?;
    believe_the_source(&mut seen.0, &known);
    let mods = Mods::of(&seen, &known, fits);
    Ok(There { seen, known, mods })
}

/// The lockfile can come from somebody else. An entry that calls a file another mod than it is stands for nothing, and so
/// does one beside the true one of the same mod.
fn believe_the_source(lock: &mut Lock, known: &HashMap<String, Build>) {
    let is_true = |entry: &Entry| {
        let build = known.get(&entry.sha512);
        build.map(|build| build.project == entry.project)
    };
    let sure = lock.mods().filter(|entry| is_true(entry) == Some(true));
    let sure: HashSet<String> = sure.map(|entry| entry.project.clone()).collect();
    lock.content.retain(|entry| {
        let project = &entry.project;
        let may_be = || entry.source.has_id(project) && !sure.contains(project);
        entry.kind != Kind::Mod || is_true(entry).unwrap_or_else(may_be)
    });
}

impl There {
    /// How many files load once the instance has a mod loader, but for those that stay out of the count. The lockfile
    /// and the files are not asked what they are: an instance can come from anybody, and the player is to know of each
    /// that loads.
    pub fn wakes(&self, stays_out: impl Fn(&ModFile, Option<&Build>) -> bool) -> u32 {
        let (lock, _, files) = &self.seen;
        let others = files
            .iter()
            .filter(|file| lock.may_load(file) && !stays_out(file, self.known.get(&file.sha512)));
        u32::try_from(others.count()).unwrap_or(u32::MAX)
    }
}

impl Mods {
    fn of((lock, _, files): &Seen, known: &HashMap<String, Build>, fits: &Fits) -> Self {
        let mods = files.iter().filter_map(|file| {
            let entry = lock.mod_of(file);
            let build = known.get(&file.sha512);
            let fit = match build {
                Some(build) if fits.has_game(build) => Fit::Fits,
                Some(_) => Fit::ForAnother,
                None => Fit::Unsaid,
            };
            // The lockfile alone is not enough to turn a file on.
            let locked = entry.filter(|_| file.is_on).map(Entry::as_build);
            // One that nobody knows is a file of the player's own.
            let present = Present {
                build: build.cloned().or(locked)?,
                name: entry.map(|entry| Called::AtLeast(entry.name.clone())),
                is_on: lock.will_be_on(file),
                file: file.path.clone(),
                is_new: false,
            };
            let file = file.clone();
            Some(Mod { file, present, fit })
        });
        let mut mods: Vec<Mod> = mods.collect();
        mods.sort_by_key(|one| one.fit);
        Self(mods)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Mod> {
        self.0.iter()
    }

    /// Whether a mod is there, on or off, in a build for the version of the game.
    pub fn has_fitting(&self, project: &str) -> bool {
        let mut mods = self.iter();
        mods.any(|one| one.fit == Fit::Fits && one.project() == project)
    }

    /// The files of a mod that are not for the version of the game, as far as anybody says.
    pub fn old_of(&self, project: &str) -> Vec<Mod> {
        let mods = self.iter();
        let old = mods.filter(|one| one.fit != Fit::Fits && one.project() == project);
        old.cloned().collect()
    }

    /// All of them but these.
    pub fn without(&self, out: &[Mod]) -> Vec<Present> {
        let out: HashSet<&Path> = out.iter().map(|one| one.file.path.as_path()).collect();
        let mods = self.iter();
        let mods = mods.filter(|one| !out.contains(one.file.path.as_path()));
        mods.map(|one| one.present.clone()).collect()
    }

    /// The files of the libraries that are for another version of the game, but for these files. What is wanted itself is
    /// no library.
    pub fn old_libraries(&self, wanted: &HashSet<&str>, out: &[Mod]) -> Vec<Mod> {
        let is_out = |one: &Mod| out.iter().any(|other| other.file.path == one.file.path);
        let is_old = |one: &&Mod| {
            one.fit == Fit::ForAnother && !wanted.contains(one.project()) && !is_out(one)
        };
        self.iter().filter(is_old).cloned().collect()
    }

    /// Whether the old files of a mod are not needed any more: another build of it comes, or one that fits is on already
    /// and is what the others need.
    pub fn has_another(&self, project: &str, steps: &[Step], uses: &BTreeSet<String>) -> bool {
        steps.iter().any(|one| one.project == project)
            || uses.contains(project) && self.has_fitting(project)
    }

    /// What these projects are called. Nobody is asked when there are none.
    pub async fn names_of(
        &self,
        source: &Arc<dyn Source>,
        fits: &Fits,
        projects: BTreeSet<String>,
    ) -> Result<BTreeMap<String, String>> {
        let there = by_project(self.without(&[]));
        with_answers(source, fits, |told| {
            let mut names = Names::new(&there, told);
            let all = projects.iter().map(|one| (one.clone(), names.of(one)));
            let all = all.collect();
            Ok(names.unless_unknown(all))
        })
        .await
    }

    /// Works out what comes with a mod, and which files give way to that because they are for another version of the game.
    /// With `only_fitting` a file counts only when the source has it as a build for the version, also when it is the mod
    /// itself, or when no build fits that could take its place.
    pub async fn coming(
        &self,
        source: &Arc<dyn Source>,
        fits: &Fits,
        project: &str,
        only_fitting: bool,
    ) -> Result<Coming> {
        let is_old = |one: &&Mod| match one.fit {
            Fit::Fits => false,
            Fit::ForAnother => only_fitting || one.project() != project,
            Fit::Unsaid => only_fitting,
        };
        let mut old: Vec<Mod> = self.iter().filter(is_old).cloned().collect();
        loop {
            let plan = plan(Arc::clone(source), fits, project, self.without(&old)).await?;
            // Those that nothing comes for stay. They may not go with the mod, and can need other builds, so that the
            // next plan brings less.
            let all = old.len();
            let has_another = |one: &Mod| self.has_another(one.project(), &plan.steps, &plan.uses);
            old.retain(|one| {
                let is_lacking = || one.project() == project || plan.is_about(one.project());
                has_another(one) || only_fitting && is_lacking()
            });
            if old.len() == all {
                let beside = old.iter().filter(|one| one.file.is_on && has_another(one));
                let beside = beside.map(|one| one.project().to_owned());
                let beside = beside.filter(|one| one != project && !plan.comes_with(one));
                let beside = self.names_of(source, fits, beside.collect()).await?;
                return Ok(Coming { plan, old, beside });
            }
        }
    }
}

impl Mod {
    pub fn project(&self) -> &str {
        &self.present.build.project
    }
}

impl Coming {
    /// The files that have to be turned off. The others are off already.
    pub fn give_way(&self) -> impl Iterator<Item = &Mod> {
        self.old.iter().filter(|one| one.file.is_on)
    }

    /// The project and the name of each mod that these files are of, in the order of the plan.
    pub fn replaced(&self) -> Vec<(&str, &str)> {
        let projects: BTreeSet<&str> = self.give_way().map(Mod::project).collect();
        let steps = self.plan.steps.iter();
        let steps = steps.map(|one| (one.project.as_str(), one.name.as_str()));
        // Nothing comes for the chosen mod when one that fits is on beside the old one.
        let (wanted, name) = (self.plan.wanted.as_str(), self.plan.name.as_str());
        let itself = (!self.plan.comes_with(wanted)).then_some((wanted, name));
        let beside = self.beside.iter();
        let beside = beside.map(|(project, name)| (project.as_str(), name.as_str()));
        let all = steps.chain(itself).chain(beside);
        all.filter(|(project, _)| projects.contains(project))
            .collect()
    }
}

#[cfg(test)]
mod tests;
