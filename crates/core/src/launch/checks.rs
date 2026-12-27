//! What a launch has done so far, step by step, for the Logs screen. The last launch of each instance is
//! kept as long as the launcher runs.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use specta::Type;

use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::Event;
use crate::task::Step;
use crate::text::{Text, say};

/// The last launch of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Launch {
    /// The ID of the instance.
    pub instance: String,
    /// All steps, in the order they are taken.
    pub steps: Vec<LaunchStep>,
    /// The command that starts the game, without the token. There is one once the checks have passed.
    pub command: Option<String>,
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
    /// Every file of the game is there and right.
    Files,
    /// The Java of the version starts.
    Java,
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
}

impl Launches {
    pub fn new(out: Arc<Outlet>) -> Self {
        Self {
            out,
            all: Mutex::default(),
        }
    }

    pub fn of(&self, instance: &str) -> Option<Launch> {
        let all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(instance).cloned()
    }

    pub fn forget(&self, instance: &str) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(instance);
    }

    /// Begins a launch, with all its steps ahead.
    pub(super) fn begin<'a>(&'a self, instance: &str, task: &'a Step) -> Checks<'a> {
        let ahead = |(part, text)| LaunchStep {
            part,
            state: LaunchStepState::Waiting,
            text,
        };
        let launch = Launch {
            instance: instance.to_owned(),
            steps: ahead_of_a_launch().map(ahead).into(),
            command: None,
        };
        self.keep(launch);
        Checks {
            launches: self,
            instance: instance.to_owned(),
            task,
        }
    }

    /// The event is sent while the launches are held, so that the events come in the order of the changes.
    fn keep(&self, launch: Launch) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        self.out.send(Event::Launch(launch.clone()));
        all.insert(launch.instance.clone(), launch);
    }

    fn change(&self, instance: &str, change: impl FnOnce(&mut Launch)) {
        // The instance may be deleted meanwhile.
        if let Some(mut launch) = self.of(instance) {
            change(&mut launch);
            self.keep(launch);
        }
    }
}

fn ahead_of_a_launch() -> [(LaunchPart, Text); 4] {
    [
        (LaunchPart::NotRunning, say("launch.running")),
        (LaunchPart::Session, say("launch.session")),
        (LaunchPart::Files, say("launch.files")),
        (LaunchPart::Java, say("launch.java")),
    ]
}

/// The steps of one launch while they are taken.
pub(super) struct Checks<'a> {
    launches: &'a Launches,
    instance: String,
    task: &'a Step,
}

impl Checks<'_> {
    /// Takes a step, and gives what the next ones need of it. The tray says the same as the Logs screen.
    pub async fn take<T>(
        &self,
        part: LaunchPart,
        work: impl Future<Output = Result<Passed<T>>>,
    ) -> Result<T> {
        self.change(part, |step| {
            step.state = LaunchStepState::Going;
            self.task.stage(step.text.clone());
        });
        let done = self.task.unless_stopped(work).await;
        let out = &self.launches.out;
        self.change(part, |step| match &done {
            Ok(passed) => {
                step.text = out.clean_text(&passed.text);
                step.state = match passed.is_note {
                    true => LaunchStepState::Noted,
                    false => LaunchStepState::Done,
                };
            }
            Err(error) if error.code == ErrorCode::Cancelled => {
                step.state = LaunchStepState::Stopped;
            }
            Err(error) => step.state = LaunchStepState::Failed(out.clean_error(error.clone())),
        });
        done.map(|passed| passed.value)
    }

    /// Shows the command, which has to come without the token.
    pub fn show(&self, command: &str) {
        let command = self.launches.out.clean(command);
        self.launches.change(&self.instance, |launch| {
            launch.command = Some(command);
        });
    }

    fn change(&self, part: LaunchPart, change: impl FnOnce(&mut LaunchStep)) {
        self.launches.change(&self.instance, |launch| {
            if let Some(step) = launch.steps.iter_mut().find(|step| step.part == part) {
                change(step);
            }
        });
    }
}

/// Work that breaks off leaves nothing on the screen that seems to go on.
impl Drop for Checks<'_> {
    fn drop(&mut self) {
        let is_going = |launch: &Launch| {
            let mut steps = launch.steps.iter();
            steps.any(|step| step.state == LaunchStepState::Going)
        };
        if self
            .launches
            .of(&self.instance)
            .as_ref()
            .is_some_and(is_going)
        {
            self.launches.change(&self.instance, |launch| {
                for step in &mut launch.steps {
                    if step.state == LaunchStepState::Going {
                        step.state = LaunchStepState::Stopped;
                    }
                }
            });
        }
    }
}
