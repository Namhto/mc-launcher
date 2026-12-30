//! What the core tells the UI without being asked.

use serde::Serialize;
use specta::Type;

use crate::auth::SignIn;
use crate::launch::{Launch, RunningGame, WindowForAGame};
use crate::task::Task;

/// One message from the core. On its way to the UI it is `{ "type": "task", "data": { ... } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Event {
    /// A task began, got further or ended. It carries the whole task as it is now.
    Task(Task),
    /// Tasks were taken out of the list. These are their numbers.
    TasksGone(Vec<u32>),
    /// The sign-in got further or ended. It carries how far it is now.
    SignIn(SignIn),
    /// A launch got a step further or ended. It carries all of it.
    Launch(Launch),
    /// A game started or ended, and the app does with its window what this says.
    Window(WindowForAGame),
    /// A game started, ended or is being stopped. These are all that run now.
    Games(Vec<RunningGame>),
    /// The game of the instance with this ID has written more into its log.
    GameLog(String),
    /// A line was added to the launcher log. The app keeps it from the page, so the bindings do not have it.
    #[specta(skip)]
    Log(LogLine),
    /// The instance for the first start was made.
    FirstInstance,
    /// The player wants to close the launcher while tasks run, so the UI asks what they want.
    CloseAsked,
    /// The player drags files over the window. The event has no paths, and the page needs none.
    Drag(Drag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Drag {
    /// They are over the window.
    Over,
    /// They have left it again.
    Gone,
    /// The player has let go of them.
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub level: LogLevel,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}
