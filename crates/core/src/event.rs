//! What the core tells the UI without being asked.

use serde::Serialize;
use specta::Type;

use crate::error::Error;

/// One message from the core. On its way to the UI it is `{ "type": "progress", "data": { ... } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Event {
    /// A task got further.
    Progress(Progress),
    /// A task began or ended.
    State(TaskChange),
    /// A line was added to the launcher log.
    Log(LogLine),
}

/// How far a task is. What is not known yet is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub task: u32,
    /// What the task is doing now, for the player.
    pub stage: String,
    pub percent: Option<u8>,
    pub done_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TaskChange {
    pub task: u32,
    pub state: TaskState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "error", rename_all = "camelCase")]
pub enum TaskState {
    Running,
    Finished,
    Cancelled,
    Failed(Error),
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
