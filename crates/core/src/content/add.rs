//! Adds a mod to an instance, with all that it needs. The files wait aside until every one of them has come
//! and is the right one, so an instance never has a half of them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Mutex;

use super::folder::{self, Change, ModFile};
use super::mods::fits_of;
use super::plan::{ModPlan, Plan, Present, What, plan};
use super::{Kind, Source};
use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::net::{Download, Net};
use crate::signs::on_one_line;
use crate::store::aside::{Aside, MODS};
use crate::store::on_the_disk;
use crate::task::Step;
use crate::text::{Text, fill, say};

/// What adding mods works with. It is a copy of its own, because the work goes on in the background.
#[derive(Clone)]
pub(crate) struct Adder {
    pub source: Arc<dyn Source>,
    pub net: Net,
    /// The data folder.
    pub root: PathBuf,
    pub out: Arc<Outlet>,
    /// Whoever has it changes mods. Two at a time would both bring the library that both need.
    pub turn: Arc<Mutex<()>>,
}

impl Adder {
    /// The name of a mod, for the title of the task.
    pub async fn name_of(&self, project: &str) -> Result<String> {
        let details = self.source.project(project).await?;
        let details =
            details.ok_or_else(|| Error::new(ErrorCode::Unavailable, say("mods.gone"), project))?;
        Ok(on_one_line(&details.project.name))
    }

    /// What comes with a mod, for the player to see before it begins.
    pub async fn plan(&self, id: &str, project: &str) -> Result<ModPlan> {
        Ok(self.look(id, project).await?.0.for_the_player())
    }

    /// Adds the mod, as the work of a task. What it needs is looked up once more, because the instance may
    /// have changed since the player saw the plan. `despite` says that they know what may not work.
    pub async fn add(&self, id: &str, project: &str, despite: bool, step: &Step) -> Result<Text> {
        step.stage(say("mods.waiting"));
        let turn = async { Ok(self.turn.lock().await) };
        let _turn = step.unless_stopped(turn).await?;
        step.stage(say("mods.looking"));
        let (plan, folder) = step.unless_stopped(self.look(id, project)).await?;
        if plan.is_nothing() {
            return Ok(say("mods.there"));
        }
        if !plan.problems.is_empty() && !despite {
            let detail = format!("{:?}", plan.problems);
            return Err(Error::new(
                ErrorCode::InvalidInput,
                say("mods.changed"),
                detail,
            ));
        }
        self.bring(&plan, folder, step)
            .await
            .map_err(|error| match error.code {
                ErrorCode::Cancelled => error,
                _ => error.with_state(say("mods.nothing-added")),
            })?;
        self.note(id, &plan);
        let others = plan.others(|_| true);
        Ok(match others.is_empty() {
            true => say("mods.added"),
            false => fill("mods.added-with", &[("names", &others.join(", "))]),
        })
    }

    async fn bring(&self, plan: &Plan, folder: PathBuf, step: &Step) -> Result<()> {
        let aside = Aside::new(&self.root, MODS);
        let steps = plan.steps.iter();
        let changes = steps.map(|one| match &one.what {
            What::Fetch(build) => Change::New(build.file.name.clone()),
            What::TurnOn(file) => Change::On(file.clone()),
        });
        let (changes, place): (Vec<Change>, _) = (changes.collect(), aside.path().to_owned());
        // Before the download, so that nobody waits for what cannot come in.
        let moves = on_the_disk(&folder, move |folder| {
            folder::moves(&changes, &place, folder)
        })
        .await?;
        let files = plan.steps.iter().filter_map(|one| match &one.what {
            What::Fetch(build) => Some(build.file.into_folder(aside.path())),
            What::TurnOn(_) => None,
        });
        let files: Result<Vec<Download>> = files.collect();
        step.stage(say("mods.downloading"));
        self.net
            .download_all(files?, step.transfer(), step.stop())
            .await?;
        if step.stop().is_cancelled() {
            return Err(Error::cancelled());
        }
        on_the_disk(&folder, move |folder| {
            let _aside = aside;
            folder::put(&moves, folder)
        })
        .await
    }

    /// Works out what to do, and says in which folder.
    async fn look(&self, id: &str, project: &str) -> Result<(Plan, PathBuf)> {
        let id = id.to_owned();
        let (played, folder, (mods, unread)) = on_the_disk(&self.root, move |root| {
            let played = instance::one(root, &id)?.played();
            let folder = instance::mods_of(root, &id)?;
            let mods = folder::mods_in(&folder);
            Ok((played, folder, mods))
        })
        .await?;
        let fits = fits_of(&played)?;
        debug_assert_eq!(fits.kind, Kind::Mod);
        for file in unread {
            let line = format!("the mod {} cannot be read", file.display());
            self.out.log(LogLevel::Warning, line);
        }
        let present = self.known(mods).await?;
        let plan = plan(Arc::clone(&self.source), &fits, project, present).await?;
        Ok((plan, folder))
    }

    /// The mods that the source knows. One that it does not know is a file of the player's own.
    async fn known(&self, mods: Vec<ModFile>) -> Result<Vec<Present>> {
        let hashes: Vec<String> = mods.iter().map(|file| file.sha512.clone()).collect();
        let builds = self.source.builds_of(&hashes).await?;
        let present = mods.into_iter().filter_map(|file| {
            Some(Present {
                build: builds.get(&file.sha512)?.clone(),
                file: file.path,
                is_on: file.is_on,
            })
        });
        Ok(present.collect())
    }

    fn note(&self, id: &str, plan: &Plan) {
        let name_of = |path: &Path| path.file_name().unwrap_or_default().display().to_string();
        let files = plan.steps.iter().map(|one| match &one.what {
            What::Fetch(build) => build.file.name.clone(),
            What::TurnOn(file) => format!("{} (turned on)", name_of(file)),
        });
        let files: Vec<String> = files.collect();
        let line = format!("{id:?} has these mods now: {}", files.join(", "));
        self.out.log(LogLevel::Info, line);
    }
}

#[cfg(test)]
mod tests;
