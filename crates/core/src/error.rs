//! The one error type of the core.

use serde::Serialize;
use specta::Type;

use crate::text::{Text, say};

/// What kind of failure it is. The UI decides by this what to offer, never by the wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The caller asked for something that makes no sense, such as an empty name.
    InvalidInput,
    /// Another launcher uses the data folder.
    AlreadyRunning,
    /// The game of this instance runs already.
    GameRunning,
    /// Something else goes on for this instance. It works once that is over.
    InstanceBusy,
    /// The Java that a game needs is there and does not start.
    JavaDoesNotStart,
    /// That Java starts, but not with the further options that are set for it.
    JavaOptionsRefused,
    /// The computer cannot give Java as much memory as is set.
    JavaHasNoMemory,
    /// The game would stop at its start because of its mods. The core says which on request.
    ModsDoNotFit,
    /// The game ended with an error.
    GameFailed,
    /// The disk or the folder does not let the launcher read or write.
    Storage,
    /// A file is there, but its content makes no sense.
    DamagedFile,
    /// A file was written by a newer version of the launcher.
    NewerFile,
    /// A server could not be reached, kept failing, or asks to wait. Trying again later can help.
    Network,
    /// A server answered that it will not give the file, for example because it is gone. A second
    /// try helps only when the file has come back there. Also: Windows did not open the browser.
    Unavailable,
    /// What a server sent is not the file its service described, so it was not kept.
    WrongContent,
    /// The player is not signed in after a sign-in that began. Another one can work.
    SignIn,
    /// Something about the player's own account stands in the way, such as a missing Xbox profile. The
    /// message says what the player can do about it. It never asks for the same
    /// sign-in again: they read it also when they are still signed in and only the renewal did not come
    /// about. A missing licence ends a renewal with `SignInOver` instead.
    Account,
    /// The session of a player who is signed in was not renewed. Nobody has to do anything: the launcher
    /// tries again by itself.
    NotRenewed,
    /// The player was signed in and is so no longer, although nobody signed out: the session could not be
    /// renewed without them. They sign in again.
    SignInOver,
    /// Whoever asked for the work stopped it.
    Cancelled,
    /// The launcher itself made a mistake. The log says which.
    Internal,
}

/// Why something did not work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename = "CoreError")] // JavaScript has an `Error` of its own.
pub struct Error {
    pub code: ErrorCode,
    /// For the player: what is wrong in one sentence, and what to do about it if there is something.
    #[specta(type = String)]
    pub message: Text,
    /// What a developer needs to know. It is for the log, and not part of the answer to the UI.
    #[serde(skip)]
    pub detail: String,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<Text>, detail: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: detail.into(),
        }
    }

    /// How work ends that was asked to stop.
    pub(crate) fn cancelled() -> Self {
        let detail = "cancelled by whoever asked for it";
        Self::new(ErrorCode::Cancelled, say("cancelled"), detail)
    }

    /// The same error with one more sentence for the player. Long work says with it what state
    /// things are in after the failure: "Nothing was changed, the old Jade is still in place."
    pub fn with_state(mut self, sentence: impl Into<Text>) -> Self {
        self.message = self.message.and(sentence.into());
        self
    }
}

/// The text for the log: all three parts.
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {} ({})", self.code, self.message, self.detail)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    fn error() -> Error {
        Error::new(ErrorCode::InvalidInput, "Type a name.", "name was \"\"")
    }

    #[test]
    fn the_ui_gets_the_code_and_the_sentence_but_not_the_detail() {
        assert_eq!(
            serde_json::to_value(error()).unwrap(),
            serde_json::json!({ "code": "invalidInput", "message": "Type a name." })
        );
    }

    #[test]
    fn a_sentence_on_the_state_of_things_follows_the_message() {
        let error = error().with_state("Nothing was changed.");

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message, "Type a name. Nothing was changed.");
        assert_eq!(error.detail, "name was \"\"");
    }

    #[test]
    fn the_log_gets_all_three_parts() {
        assert_eq!(
            error().to_string(),
            "InvalidInput: Type a name. (name was \"\")"
        );
    }
}
