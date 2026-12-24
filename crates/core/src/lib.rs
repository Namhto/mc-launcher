//! The core of MC Launcher.
//!
//! This library is the only part of the launcher that touches the network, the disk and sign-in
//! tokens. It has no UI code and does not depend on Tauri, so everything in it can be called and
//! tested without a window: the command-line test binary in `crates/cli` does that. The app in
//! `src-tauri` connects it to the UI: it passes on the commands of the UI and the events of the
//! core. The TypeScript types of both are generated from the types here.

pub mod auth;
pub mod error;
pub mod event;

use serde::Serialize;
use specta::Type;

use error::{Error, ErrorCode, Result};
use event::{Event, LogLevel, LogLine};

/// What the launcher says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
}

/// The launcher's name and version.
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "MC Launcher",
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// The longest problem report the log takes, in characters. The rest is cut off.
const LONGEST_REPORT: usize = 4000;

/// The running core. Whoever creates it says where its events go.
pub struct Core {
    events: Box<dyn Fn(Event) + Send + Sync>,
}

impl Core {
    pub fn new(events: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self {
            events: Box::new(events),
        }
    }

    /// Tells the listener what happened. It must not take long: it runs in the caller's thread.
    pub fn send(&self, event: Event) {
        (self.events)(event);
    }

    /// Adds a line to the launcher log. The log file comes with story E1-7; until then a line is
    /// only sent as an event.
    pub fn log(&self, level: LogLevel, text: impl Into<String>) {
        let text = text.into();
        self.send(Event::Log(LogLine { level, text }));
    }

    /// Takes a script error of the UI into the launcher log, which the UI cannot write itself.
    pub fn report_problem(&self, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "There is nothing to report.",
                "the UI reported a problem without a text",
            ));
        }
        let text: String = text.chars().take(LONGEST_REPORT).collect();
        self.log(LogLevel::Error, format!("UI: {text}"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn core() -> (Core, mpsc::Receiver<Event>) {
        let (sender, events) = mpsc::channel();
        (Core::new(move |event| sender.send(event).unwrap()), events)
    }

    fn error_line(text: impl Into<String>) -> Event {
        Event::Log(LogLine {
            level: LogLevel::Error,
            text: text.into(),
        })
    }

    #[test]
    fn app_info_gives_the_name_and_the_version_of_the_workspace() {
        let info = app_info();

        assert_eq!(info.name, "MC Launcher");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_reported_problem_becomes_an_error_line_of_the_log() {
        let (core, events) = core();

        core.report_problem(" it broke\n").unwrap();

        let sent: Vec<_> = events.try_iter().collect();
        assert_eq!(sent, [error_line("UI: it broke")]);
    }

    #[test]
    fn a_long_report_is_cut_between_characters() {
        let (core, events) = core();

        core.report_problem(&"é".repeat(LONGEST_REPORT + 1))
            .unwrap();

        let cut = "é".repeat(LONGEST_REPORT);
        assert_eq!(events.try_recv().unwrap(), error_line(format!("UI: {cut}")));
    }

    #[test]
    fn a_report_without_text_is_refused_and_not_logged() {
        let (core, events) = core();

        let error = core.report_problem(" \n").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(events.try_recv().is_err());
    }
}
