//! Another version of a mod that is there: which ones there are, what may not work with one, and the change itself.
//! It is an update that the player directs, so they can go back from it in the same way. The mod stays on that version
//! until they let it be updated again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use specta::Type;

use super::about::shown;
use super::add::{Adder, changes_of};
use super::faults::{self, ModFinding};
use super::folder::{self, ModFile};
use super::lock::{Entry, Lock, is_mod_name};
use super::plan::{self, ModProblem, What};
use super::update::{Newer, Settled, copies_of, nothing_changed};
use super::{Build, Fits, Kind, Stage};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::net::{CancellationToken, Transfer};
use crate::store::aside::{Aside, MODS};
use crate::store::on_the_disk;
use crate::task::Step;
use crate::text::{Text, fill, say};

/// A build of a mod that fits the instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModVersion {
    /// The ID of the build.
    pub id: String,
    /// What the player reads for it.
    pub version: String,
    pub stage: Stage,
    /// In seconds since 1970.
    pub published: i64,
    /// It is the one in the instance.
    pub is_there: bool,
}

/// Why a version may not work here. Nothing in it when nobody knows a reason.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct VersionDoubts {
    /// What the source says.
    pub problems: Vec<ModProblem>,
    /// What the files say about themselves. It can be the same in other words.
    pub findings: Vec<ModFinding>,
}

impl Adder {
    /// The versions of a mod for the instance, the newest first.
    pub async fn versions(&self, id: &str, project: &str) -> Result<Vec<ModVersion>> {
        let fits = self.fits(id, None).await?;
        let (lock, _, files) = self.see(id).await?;
        let (_, there) = the_mod(&lock, &files, project)?;
        let builds = self.builds_for(project, &fits).await?;
        let versions = builds.into_iter().map(|build| ModVersion {
            is_there: build.file.sha512 == there.sha512,
            version: shown(&build.version),
            id: build.id,
            stage: build.stage,
            published: build.published,
        });
        Ok(versions.collect())
    }

    /// Finds out why a version may not work with the other mods. For this its files are fetched, because only they say
    /// which versions of others they need. Nothing about the instance changes. `cancel` ends it.
    pub async fn doubts(
        &self,
        id: &str,
        project: &str,
        build: &str,
        cancel: &CancellationToken,
    ) -> Result<VersionDoubts> {
        let Chosen { newer, is_there } = self.chosen(id, project, build).await?;
        if is_there {
            return Ok(VersionDoubts::default());
        }
        let (steps, problems) = self.comes_with(&newer, project).await?;
        let findings = self.what_stops_it(id, &newer, &steps, cancel).await?;
        Ok(VersionDoubts { problems, findings })
    }

    /// Puts a version in the place of the one that is there, with what it needs, as the work of a task. All of it
    /// comes, or nothing. `despite` says that the player knows what may not work.
    pub async fn choose(
        &self,
        id: &str,
        project: &str,
        build: &str,
        despite: bool,
        step: &Step,
    ) -> Result<Text> {
        let _turn = self.turn(id, step).await?;
        let chosen = step.unless_stopped(self.chosen(id, project, build)).await;
        let Chosen { newer, is_there } = chosen.map_err(nothing_changed)?;
        let (entry, _) = the_mod(&newer.lock, &newer.files, project)?;
        let name = entry.name.clone();
        let version = shown(&newer.builds[project].version);
        let stays = fill("mods.stays", &[("mod", &name), ("version", &version)]);
        if is_there {
            let mut lock = newer.lock;
            if let Some(entry) = lock.of_mut(Kind::Mod, project) {
                entry.pinned = true;
            }
            let written = on_the_disk(&newer.places.instance, move |instance| lock.write(instance));
            written.await.map_err(nothing_changed)?;
            return Ok(stays);
        }
        let with = step.unless_stopped(self.comes_with(&newer, project)).await;
        let (steps, problems) = with.map_err(nothing_changed)?;
        if !problems.is_empty() && !despite {
            let detail = format!("{problems:?}");
            let message = say("mods.version-changed");
            return Err(Error::new(ErrorCode::InvalidInput, message, detail));
        }
        let others: Vec<String> = steps.iter().map(|one| one.name.clone()).collect();
        let settled = Settled {
            builds: newer.builds.clone(),
            steps,
            stays: true,
            ..Settled::default()
        };
        self.replace((newer.lock, newer.places, newer.files), settled, step)
            .await
            .map_err(nothing_changed)?;
        let line = format!("{id:?} has version {version:?} of {name:?}; with it came {others:?}");
        self.out.log(LogLevel::Info, line);
        Ok(match others.is_empty() {
            true => stays,
            false => fill(
                "mods.stays-with",
                &[
                    ("mod", &name),
                    ("version", &version),
                    ("names", &others.join(", ")),
                ],
            ),
        })
    }

    async fn chosen(&self, id: &str, project: &str, build: &str) -> Result<Chosen> {
        let fits = self.fits(id, None).await?;
        let (lock, places, files) = self.see(id).await?;
        let (_, there) = the_mod(&lock, &files, project)?;
        let builds = self.builds_for(project, &fits).await?;
        let build = builds.into_iter().find(|one| one.id == build);
        let build = build
            .ok_or_else(|| Error::new(ErrorCode::Unavailable, say("mods.version-gone"), project))?;
        let is_there = build.file.sha512 == there.sha512;
        let known = self.known(&files).await?;
        let newer = Newer {
            lock,
            places,
            fits,
            files,
            known,
            builds: BTreeMap::from([(project.to_owned(), build)]),
        };
        Ok(Chosen { newer, is_there })
    }

    /// The builds of a mod that fit, the newest first.
    async fn builds_for(&self, project: &str, fits: &Fits) -> Result<Vec<Build>> {
        let builds = self.source.builds(project, fits).await?;
        let gone = || Error::new(ErrorCode::Unavailable, say("mods.gone"), project);
        let mut builds = builds.ok_or_else(gone)?;
        builds.retain(|build| build.project == project && is_mod_name(&build.file.name));
        builds.sort_by_key(|build| std::cmp::Reverse(build.published));
        Ok(builds)
    }

    /// What comes with the chosen build, and the problems that it has.
    async fn comes_with(
        &self,
        newer: &Newer,
        project: &str,
    ) -> Result<(Vec<plan::Step>, Vec<ModProblem>)> {
        let present = newer.present(&newer.builds);
        let plan = self.plan_for(newer, project, present).await?;
        Ok(plan
            .map(|plan| (plan.steps, plan.problems))
            .unwrap_or_default())
    }

    /// What would stop the game with the chosen build and what comes along. What has nothing to do with the chosen mod and
    /// stops the game now as well is left out.
    async fn what_stops_it(
        &self,
        id: &str,
        newer: &Newer,
        steps: &[plan::Step],
        cancel: &CancellationToken,
    ) -> Result<Vec<ModFinding>> {
        let aside = Aside::new(&self.root, MODS);
        let (_, mut downloads) = changes_of(steps, aside.path())?;
        let mut comes: Vec<(PathBuf, bool)> = Vec::new();
        comes.extend(downloads.iter().map(|one| (one.target.clone(), true)));
        let (mut goes, mut chosen) = (Vec::new(), Vec::new());
        for (project, build) in &newer.builds {
            let (entry, there) = the_mod(&newer.lock, &newer.files, project)?;
            let copies = copies_of(&newer.files, &entry.sha512);
            goes.extend(copies.into_iter().map(|file| file.path.clone()));
            chosen.push(build.file.name.clone());
            let download = build.file.into_folder(aside.path())?;
            comes.push((download.target.clone(), there.is_on));
            downloads.push(download);
        }
        let turned_on = steps.iter().filter_map(|one| match &one.what {
            What::TurnOn(file, _) => Some(file.clone()),
            What::Fetch(_) => None,
        });
        let turned_on: Vec<PathBuf> = turned_on.collect();
        let transfer = Arc::new(Transfer::new());
        let come = self.net.download_all(downloads, &transfer, cancel).await;
        let (id, waiting) = (id.to_owned(), newer.lock.waiting.clone());
        let mods = newer.places.mods.clone();
        on_the_disk(&self.root, move |root: &Path| {
            // It is removed here, also when nothing came.
            let _aside = aside;
            come?;
            let instance = instance::one(root, &id)?;
            let files = faults::files_in(&mods, &waiting);
            let before = faults::judged(files.clone(), &instance);
            let stay = files.into_iter().filter(|(file, _)| !goes.contains(file));
            let stay = stay.map(|(file, is_on)| {
                let is_on = is_on || turned_on.contains(&file);
                (file, is_on)
            });
            let mut after = faults::judged(stay.chain(comes).collect(), &instance);
            after.retain(|one| {
                let is_known = before.iter().any(|old| old.covers(one));
                let is_about_it = chosen.iter().any(|file| one.is_about(file));
                one.stops_the_game && (is_about_it || !is_known)
            });
            Ok(after)
        })
        .await
    }
}

struct Chosen {
    /// The chosen build is the only one of the newer ones.
    newer: Newer,
    is_there: bool,
}

/// The entry of a mod and its file, which is on when any copy of it is.
fn the_mod<'a>(
    lock: &'a Lock,
    files: &'a [ModFile],
    project: &str,
) -> Result<(&'a Entry, &'a folder::ModFile)> {
    let entry = lock.mods().find(|entry| entry.project == project);
    let both = entry.and_then(|entry| {
        let file = copies_of(files, &entry.sha512).into_iter().next()?;
        Some((entry, file))
    });
    both.ok_or_else(|| Error::new(ErrorCode::Unavailable, say("mods.not-here"), project))
}

#[cfg(test)]
mod tests;
