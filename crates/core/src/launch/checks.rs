//! What a launch has done so far, step by step, for the Logs screen. The last launch of each instance is
//! kept as long as the launcher runs.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::task::Step;
use crate::text::{Text, say};

/// What the player wants in spite of what a check of an earlier launch has found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LaunchWish {
    /// To start the game although its mods do not fit.
    pub despite_mods: bool,
    /// To leave out the further options of Java, wherever they come from. What is set stays as it is.
    pub without_options: bool,
    /// To open the worlds without the backups that could not be made.
    pub without_backup: bool,
}

/// The last launch of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    /// The ID of the instance.
    pub instance: String,
    /// So that another try can be the same but for one thing.
    pub wish: LaunchWish,
    /// All steps, in the order they are taken.
    pub steps: Vec<LaunchStep>,
    /// The command that starts the game, without the token. There is one once the checks have passed.
    pub command: Option<String>,
    /// Whether every step is behind it and the game itself runs or ran.
    pub has_started: bool,
    /// What the game ended with, once it has ended and the launcher was told.
    pub exit_code: Option<i32>,
}

impl Launch {
    pub(super) fn step(&mut self, part: LaunchPart) -> Option<&mut LaunchStep> {
        self.steps.iter_mut().find(|step| step.part == part)
    }
}

/// One step of a launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LaunchStep {
    pub part: LaunchPart,
    pub state: LaunchStepState,
    /// For the player: what the step is for, and once it is done what came of it.
    #[specta(type = String)]
    pub text: Text,
}

/// What a step of a launch is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LaunchPart {
    /// The same instance does not run already.
    NotRunning,
    /// The session of the player is good.
    Session,
    /// The mods run together, and with the version of the game. Only an instance with a loader has this step.
    Mods,
    /// Every file of the game is there and right.
    Files,
    /// The Java of the version starts.
    Java,
    /// Worlds get a backup that the game can change for good. Only a launch that makes one has this step.
    Worlds,
    /// The game itself. The step goes on for as long as the game runs.
    Game,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "error", rename_all = "camelCase")]
pub enum LaunchStepState {
    /// Not begun. It stays so when an earlier step ends the launch.
    Waiting,
    Going,
    Done,
    /// Done, and the player has to know something about it.
    Noted,
    /// The player stopped the launch here.
    Stopped,
    /// This is why the game does not start.
    Failed(Error),
}

/// What a step gives to the next ones, and what it says to the player.
pub(super) struct Passed<T> {
    pub value: T,
    pub text: Text,
    /// Whether the text is something the player has to know.
    pub is_note: bool,
}

impl<T> Passed<T> {
    pub fn with(value: T, text: Text) -> Self {
        Self {
            value,
            text,
            is_note: false,
        }
    }
}

/// The last launch of each instance.
pub(crate) struct Launches {
    out: Arc<Outlet>,
    all: Mutex<HashMap<String, Launch>>,
    /// The Java of each instance and the options that it has started with last.
    good: Mutex<HashMap<String, (PathBuf, Vec<String>)>>,
    /// What the log said last of each instance, by what it is about.
    said: Mutex<HashMap<(String, &'static str), String>>,
}

impl Launches {
    pub fn new(out: Arc<Outlet>) -> Self {
        Self {
            out,
            all: Mutex::default(),
            good: Mutex::default(),
            said: Mutex::default(),
        }
    }

    pub fn of(&self, instance: &str) -> Option<Launch> {
        let all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(instance).cloned()
    }

    pub fn forget(&self, instance: &str) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(instance);
        let mut good = self.good.lock().unwrap_or_else(PoisonError::into_inner);
        good.remove(instance);
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        said.retain(|(one, _), _| one != instance);
    }

    /// Tells the log what is wrong with an instance, or nothing. A screen looks at it again and again, and the log
    /// needs a problem once.
    pub(super) fn log_once(&self, instance: &str, about: &'static str, problem: Option<String>) {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let of = (instance.to_owned(), about);
        let Some(problem) = problem else {
            said.remove(&of);
            return;
        };
        let line = format!("{about} of {instance:?}: {problem}");
        let last = said.insert(of, problem.clone());
        drop(said);
        if last != Some(problem) {
            self.out.log(LogLevel::Warning, line);
        }
    }

    pub(super) fn starts_with(&self, instance: &str, java: &Path, options: &[String]) {
        let mut good = self.good.lock().unwrap_or_else(PoisonError::into_inner);
        good.insert(instance.to_owned(), (java.to_owned(), options.to_owned()));
    }

    pub(super) fn has_started_with(&self, id: &str, java: &Path, options: &[String]) -> bool {
        let good = self.good.lock().unwrap_or_else(PoisonError::into_inner);
        good.get(id)
            .is_some_and(|(of, with)| of == java && with == options)
    }

    /// Begins a launch, with all its steps ahead.
    pub(super) fn begin<'a>(
        &'a self,
        instance: &str,
        has_mods: bool,
        wish: LaunchWish,
        task: &'a Step,
    ) -> Checks<'a> {
        let is_taken = |(part, _): &(LaunchPart, Text)| has_mods || *part != LaunchPart::Mods;
        let ahead = |(part, text)| LaunchStep {
            part,
            state: LaunchStepState::Waiting,
            text,
        };
        let launch = Launch {
            instance: instance.to_owned(),
            wish,
            steps: ahead_of_a_launch()
                .into_iter()
                .filter(is_taken)
                .map(ahead)
                .collect(),
            command: None,
            has_started: false,
            exit_code: None,
        };
        self.keep(launch);
        Checks {
            launches: self,
            instance: instance.to_owned(),
            task,
            is_handed_over: AtomicBool::new(false),
        }
    }

    /// A launch as the player may see it. Every change of one comes by here, for the event and for `of`.
    fn cleaned(&self, launch: &Launch) -> Launch {
        let step = |step: &LaunchStep| LaunchStep {
            part: step.part,
            state: match &step.state {
                LaunchStepState::Failed(error) => {
                    LaunchStepState::Failed(self.out.clean_error(error.clone()))
                }
                state => state.clone(),
            },
            text: self.out.clean_text(&step.text),
        };
        Launch {
            instance: launch.instance.clone(),
            wish: launch.wish,
            steps: launch.steps.iter().map(step).collect(),
            command: launch.command.as_deref().map(|text| self.out.clean(text)),
            has_started: launch.has_started,
            exit_code: launch.exit_code,
        }
    }

    fn keep(&self, launch: Launch) {
        let launch = self.cleaned(&launch);
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        self.out.send(Event::Launch(launch.clone()));
        all.insert(launch.instance.clone(), launch);
    }

    /// The event is sent while the launches are held, so that the events come in the order of the changes.
    pub(super) fn change(&self, instance: &str, change: impl FnOnce(&mut Launch)) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        // The instance may be deleted meanwhile, and a game that an earlier launcher started has no launch.
        if let Some(launch) = all.get_mut(instance) {
            let before = launch.clone();
            change(launch);
            if *launch != before {
                *launch = self.cleaned(launch);
                self.out.send(Event::Launch(launch.clone()));
            }
        }
    }
}

fn ahead_of_a_launch() -> [(LaunchPart, Text); 6] {
    [
        (LaunchPart::NotRunning, say("launch.running")),
        (LaunchPart::Session, say("launch.session")),
        (LaunchPart::Mods, say("launch.mods")),
        (LaunchPart::Files, say("launch.files")),
        (LaunchPart::Java, say("launch.java")),
        (LaunchPart::Game, say("launch.game")),
    ]
}

/// The steps of one launch while they are taken.
pub(super) struct Checks<'a> {
    launches: &'a Launches,
    instance: String,
    task: &'a Step,
    /// Whether the game has started, so that its step goes on without these.
    is_handed_over: AtomicBool,
}

impl Checks<'_> {
    /// Puts one more step before the game itself.
    pub fn also(&self, part: LaunchPart, text: Text) {
        self.launches.change(&self.instance, |launch| {
            let mut steps = launch.steps.iter();
            let at = steps.position(|step| step.part == LaunchPart::Game);
            let state = LaunchStepState::Waiting;
            let at = at.unwrap_or(launch.steps.len());
            launch.steps.insert(at, LaunchStep { part, state, text });
        });
    }

    /// Takes a step that begins nothing it would have to tidy up. It is given up where it is when the player stops
    /// the launch. It gives what the next ones need of it.
    pub async fn take<T>(
        &self,
        part: LaunchPart,
        work: impl Future<Output = Result<Passed<T>>>,
    ) -> Result<T> {
        self.take_to_its_end(part, self.task.unless_stopped(work))
            .await
    }

    /// Takes a step that ends by itself when the player stops the launch. A download removes what it has begun, and
    /// the trial of Java ends the Java that it started; either would leave that behind if it were given up. The tray
    /// says the same as the Logs screen.
    pub async fn take_to_its_end<T>(
        &self,
        part: LaunchPart,
        work: impl Future<Output = Result<Passed<T>>>,
    ) -> Result<T> {
        self.begins(part);
        let done = work.await;
        let done = done.inspect_err(|error| self.fails(part, error))?;
        self.change(part, |step| {
            step.text = done.text;
            step.state = match done.is_note {
                true => LaunchStepState::Noted,
                false => LaunchStepState::Done,
            };
        });
        Ok(done.value)
    }

    /// Takes the last step, which goes on when the work is done: from then on it is the game that runs.
    pub async fn hand_over<T>(&self, work: impl Future<Output = Result<T>>) -> Result<T> {
        self.begins(LaunchPart::Game);
        let done = work.await;
        let done = done.inspect_err(|error| self.fails(LaunchPart::Game, error))?;
        self.is_handed_over.store(true, Ordering::Release);
        self.launches.change(&self.instance, |launch| {
            launch.has_started = true;
            // It may have ended already.
            let step = launch.step(LaunchPart::Game);
            if let Some(step) = step.filter(|step| step.state == LaunchStepState::Going) {
                step.text = say("launch.game.running");
            }
        });
        Ok(done)
    }

    fn begins(&self, part: LaunchPart) {
        self.change(part, |step| {
            step.state = LaunchStepState::Going;
            self.task.stage(step.text.clone());
        });
    }

    /// The player who stopped the launch has no use for what went wrong with it a moment before.
    fn fails(&self, part: LaunchPart, error: &Error) {
        let is_stopped = self.task.stop().is_cancelled();
        self.change(part, |step| {
            step.state = match error.code {
                _ if is_stopped => LaunchStepState::Stopped,
                ErrorCode::Cancelled => LaunchStepState::Stopped,
                _ => LaunchStepState::Failed(error.clone()),
            };
        });
    }

    /// An error once the player has stopped the launch.
    pub fn go_on(&self) -> Result<()> {
        match self.task.stop().is_cancelled() {
            true => Err(Error::cancelled()),
            false => Ok(()),
        }
    }

    /// Shows the command, which has to come without the token.
    pub fn show(&self, command: &str) {
        self.launches.change(&self.instance, |launch| {
            launch.command = Some(command.to_owned());
        });
    }

    fn change(&self, part: LaunchPart, change: impl FnOnce(&mut LaunchStep)) {
        self.launches.change(&self.instance, |launch| {
            if let Some(step) = launch.step(part) {
                change(step);
            }
        });
    }
}

/// Work that breaks off leaves nothing on the screen that seems to go on.
impl Drop for Checks<'_> {
    fn drop(&mut self) {
        if self.is_handed_over.load(Ordering::Acquire) {
            return;
        }
        self.launches.change(&self.instance, |launch| {
            for step in &mut launch.steps {
                if step.state == LaunchStepState::Going {
                    step.state = LaunchStepState::Stopped;
                }
            }
        });
    }
}
