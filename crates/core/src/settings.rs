//! The settings of the launcher as a whole, kept in `launcher.json` in the data folder. A story that
//! brings a setting adds a field to [`Settings`] and a kind of [`SettingChange`].

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;

use crate::error::{Error, ErrorCode, Result};
use crate::java::{JavaSettings, or_none};
use crate::store::{self, Document};
use crate::text::say;

/// The name of the file in the data folder.
pub(crate) const FILE: &str = "launcher.json";

/// How many backups of a world are kept when nobody has chosen a number.
pub const USUAL_BACKUPS: u8 = 5;

/// What the player can set for the whole launcher. A field that a file does not have yet has its
/// usual value, so a new one needs no new schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub when_game_starts: WhenGameStarts,
    /// The window of a game whose instance sets none of its own. The Settings screen changes it from
    /// E19-1 on.
    pub game_window: GameWindow,
    /// What holds for every game whose instance and presets do not say something else.
    #[serde(deserialize_with = "or_none")]
    #[specta(type = JavaSettings)]
    pub java: JavaSettings,
    /// How the Instances screen shows the instances. It is changed there.
    pub layout: Layout,
    /// Whether the search of the Instances screen finds an instance by its worlds too.
    pub search_world_names: bool,
    /// How many backups of one world are kept. Without a number it is all of them.
    pub kept_backups: Option<u8>,
    /// Whether the sidebar shows signs alone. Only the player changes it, with the arrow on its edge.
    pub collapsed_sidebar: bool,
    /// What came of the first sign-in. No screen changes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_sign_in: Option<FirstSignIn>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            when_game_starts: WhenGameStarts::default(),
            game_window: GameWindow::default(),
            java: JavaSettings::default(),
            layout: Layout::default(),
            search_world_names: true,
            kept_backups: Some(USUAL_BACKUPS),
            collapsed_sidebar: false,
            first_sign_in: None,
        }
    }
}

/// It is there once somebody has signed in, so that the launcher makes an instance once and not again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct FirstSignIn {
    /// The ID of the instance that was made then. Whoever had one already got none.
    pub instance: Option<String>,
}

/// How large the window of the game is when it starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum GameWindow {
    /// As large as the screen, with its title bar and beside the taskbar. No game can be asked for that, so the
    /// launcher does it once the window is there.
    #[default]
    Maximised,
    FullScreen,
    Size {
        width: u16,
        height: u16,
    },
}

impl GameWindow {
    /// The width and the height to ask the game for. A maximised one has them when the player makes it smaller.
    pub(crate) fn size(self) -> Option<(u16, u16)> {
        match self {
            Self::Maximised => Some((1280, 720)),
            Self::FullScreen => None,
            Self::Size { width, height } => Some((width, height)),
        }
    }
}

impl Document for Settings {
    const SCHEMA: u32 = 2;

    fn migrate(from: u32, content: &mut Map<String, Value>) -> std::result::Result<(), String> {
        // Until then every file got this size, and no screen could change it.
        let usual = json!({ "size": { "width": 1280, "height": 720 } });
        if from == 1 && content.get("gameWindow") == Some(&usual) {
            content.remove("gameWindow");
        }
        Ok(())
    }
}

/// What the window of the launcher does when a game starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WhenGameStarts {
    #[default]
    KeepOpen,
    Minimise,
    Close,
}

/// The two ways to see the same instances.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    #[default]
    Cards,
    List,
}

/// One setting and its new value. Unless it says something else, the name of each kind is
/// the name of its field in [`Settings`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum SettingChange {
    WhenGameStarts(WhenGameStarts),
    /// The memory for the game, in megabytes, which is a part of [`Settings::java`].
    Memory(u32),
    Layout(Layout),
    SearchWorldNames(bool),
    KeptBackups(Option<u8>),
    CollapsedSidebar(bool),
}

/// The settings that hold now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CurrentSettings {
    pub settings: Settings,
    /// Why these are the usual settings and not the ones of the player: their file cannot be used.
    pub problem: Option<Error>,
}

/// The file of the settings. It is read whenever someone asks, so what is on the disk is what holds.
pub(crate) struct SettingsFile {
    path: PathBuf,
    /// A change reads the file and writes it again, and nothing may come in between.
    changing: Mutex<()>,
}

impl SettingsFile {
    pub(crate) fn at(path: PathBuf) -> Self {
        Self {
            path,
            changing: Mutex::new(()),
        }
    }

    pub(crate) fn current(&self) -> CurrentSettings {
        match store::read(&self.path) {
            Ok(settings) => CurrentSettings {
                settings: settings.unwrap_or_default(),
                problem: None,
            },
            Err(error) => CurrentSettings {
                settings: Settings::default(),
                problem: Some(error.with_state(say("settings.usual"))),
            },
        }
    }

    /// Saves one setting and leaves the others. A damaged file is put aside first, so that the player
    /// can set things again and nothing is lost. A file that a newer launcher wrote, or that cannot be
    /// read at the moment, may be in order, so it stays and nothing is saved.
    pub(crate) fn change(&self, change: SettingChange) -> Result<()> {
        self.write(|settings| match change {
            SettingChange::WhenGameStarts(value) => settings.when_game_starts = value,
            SettingChange::Memory(value) => settings.java.memory_mb = Some(value),
            SettingChange::Layout(value) => settings.layout = value,
            SettingChange::SearchWorldNames(value) => settings.search_world_names = value,
            SettingChange::KeptBackups(value) => settings.kept_backups = value,
            SettingChange::CollapsedSidebar(value) => settings.collapsed_sidebar = value,
        })
    }

    /// Keeps that somebody has signed in, and which instance was made for them.
    pub(crate) fn had_first_sign_in(&self, instance: Option<String>) -> Result<()> {
        self.write(|settings| settings.first_sign_in = Some(FirstSignIn { instance }))
    }

    fn write(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let _alone = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut settings: Settings = match store::read(&self.path) {
            Ok(settings) => settings.unwrap_or_default(),
            Err(error) if error.code == ErrorCode::DamagedFile => {
                store::set_aside(&self.path)?;
                Settings::default()
            }
            Err(error) => return Err(error.with_state(say("settings.not-saved"))),
        };
        change(&mut settings);
        store::write(&self.path, &settings)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    const CLOSE: SettingChange = SettingChange::WhenGameStarts(WhenGameStarts::Close);

    fn file(content: Option<&str>) -> (TempDir, SettingsFile) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        if let Some(content) = content {
            fs::write(&path, content).unwrap();
        }
        (folder, SettingsFile::at(path))
    }

    #[test]
    fn without_a_file_the_usual_settings_hold_and_none_is_made() {
        let (folder, file) = file(None);

        let now = file.current();

        assert_eq!(now.settings.when_game_starts, WhenGameStarts::KeepOpen);
        assert_eq!(now.problem, None);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_change_is_in_the_file_and_there_after_a_restart() {
        let (_folder, file) = file(None);

        file.change(CLOSE).unwrap();

        assert_eq!(
            fs::read_to_string(&file.path).unwrap(),
            "{\n  \"schema\": 2,\n  \"whenGameStarts\": \"close\",\n  \"gameWindow\": \"maximised\",\n  \"java\": {},\n  \
             \"layout\": \"cards\",\n  \"searchWorldNames\": true,\n  \"keptBackups\": 5,\n  \"collapsedSidebar\": false\n}\n"
        );
        let after = SettingsFile::at(file.path.clone()).current();
        assert_eq!(after.settings.when_game_starts, WhenGameStarts::Close);
        assert_eq!(after.problem, None);
    }

    #[test]
    fn a_window_that_nobody_chose_is_maximised_and_any_other_stays() {
        let window = |schema: u32, window: &str| {
            let content = format!(
                r#"{{ "schema": {schema}, "whenGameStarts": "close", "gameWindow": {window} }}"#
            );
            let (_folder, file) = file(Some(&content));
            let now = file.current();
            assert_eq!(now.problem, None);
            assert_eq!(now.settings.when_game_starts, WhenGameStarts::Close);
            now.settings.game_window
        };
        let of = |width, height| GameWindow::Size { width, height };
        let usual = r#"{ "size": { "width": 1280, "height": 720 } }"#;

        assert_eq!(window(1, usual), GameWindow::Maximised);
        // From now on somebody has chosen it.
        assert_eq!(window(2, usual), of(1280, 720));
        assert_eq!(window(1, r#""fullScreen""#), GameWindow::FullScreen);
        let other = r#"{ "size": { "width": 1280, "height": 800 } }"#;
        assert_eq!(window(1, other), of(1280, 800));
    }

    #[test]
    fn a_new_memory_leaves_the_other_settings_of_java() {
        let content =
            r#"{ "schema": 1, "java": { "memoryMb": 2048, "gc": "zgc", "extraArgs": ["-Da=1"] } }"#;
        let (_folder, file) = file(Some(content));

        file.change(SettingChange::Memory(4096)).unwrap();

        let expected = JavaSettings {
            memory_mb: Some(4096),
            gc: Some(crate::java::Collector::Zgc),
            extra_args: vec!["-Da=1".to_owned()],
            ..JavaSettings::default()
        };
        assert_eq!(file.current().settings.java, expected);
    }

    #[test]
    fn the_layout_of_the_instances_is_kept() {
        let (_folder, file) = file(None);

        file.change(SettingChange::Layout(Layout::List)).unwrap();

        let after = SettingsFile::at(file.path.clone()).current();
        assert_eq!(after.settings.layout, Layout::List);
    }

    #[test]
    fn two_changes_at_the_same_time_are_both_kept() {
        let (_folder, file) = file(None);
        for memory in 1001..=1020 {
            let when = if memory % 2 == 0 {
                WhenGameStarts::Close
            } else {
                WhenGameStarts::Minimise
            };
            std::thread::scope(|scope| {
                scope.spawn(|| file.change(SettingChange::WhenGameStarts(when)).unwrap());
                scope.spawn(|| file.change(SettingChange::Memory(memory)).unwrap());
            });

            let now = file.current().settings;
            assert_eq!(
                (now.when_game_starts, now.java.memory_mb),
                (when, Some(memory))
            );
        }
    }

    #[test]
    fn the_search_finds_worlds_until_it_is_switched_off() {
        let (_folder, file) = file(None);
        assert!(file.current().settings.search_world_names);

        file.change(SettingChange::SearchWorldNames(false)).unwrap();

        assert!(!file.current().settings.search_world_names);
    }

    #[test]
    fn all_backups_are_kept_after_a_restart_too() {
        let (_folder, file) = file(None);
        assert_eq!(file.current().settings.kept_backups, Some(USUAL_BACKUPS));

        for chosen in [None, Some(3)] {
            file.change(SettingChange::KeptBackups(chosen)).unwrap();

            let again = SettingsFile::at(file.path.clone());
            assert_eq!(again.current().settings.kept_backups, chosen);
        }
    }

    #[test]
    fn the_sidebar_is_open_until_it_is_collapsed() {
        let (_folder, file) = file(None);
        assert!(!file.current().settings.collapsed_sidebar);

        file.change(SettingChange::CollapsedSidebar(true)).unwrap();

        let after = SettingsFile::at(file.path.clone()).current();
        assert!(after.settings.collapsed_sidebar);
    }

    #[test]
    fn a_setting_that_the_file_does_not_have_yet_has_its_usual_value() {
        let (_folder, file) = file(Some(r#"{ "schema": 1 }"#));

        let now = file.current();

        assert_eq!((now.settings, now.problem), (Settings::default(), None));
    }

    #[test]
    fn java_settings_that_are_null_are_none() {
        let (_folder, file) = file(Some(r#"{ "schema": 1, "java": null }"#));

        let now = file.current();

        assert!(now.problem.is_none());
        assert_eq!(now.settings.java, JavaSettings::default());
    }

    #[test]
    fn a_damaged_file_is_said_and_is_put_aside_with_the_next_change() {
        let damaged = r#"{ "schema": 1, "whenGameStarts": "explode" }"#;
        let (folder, file) = file(Some(damaged));

        let now = file.current();

        assert_eq!(now.settings, Settings::default());
        let problem = now.problem.unwrap();
        assert_eq!(problem.code, ErrorCode::DamagedFile);
        assert_eq!(
            problem.message,
            "The file launcher.json is damaged. The usual settings are used for now."
        );
        assert_eq!(fs::read_to_string(&file.path).unwrap(), damaged);

        file.change(CLOSE).unwrap();

        let now = file.current();
        assert_eq!(now.settings.when_game_starts, WhenGameStarts::Close);
        assert_eq!(now.problem, None);
        let aside = folder.path().join("launcher.json.damaged");
        assert_eq!(fs::read_to_string(aside).unwrap(), damaged);
    }

    #[test]
    fn a_file_of_a_newer_launcher_is_said_and_stays() {
        let newer = r#"{ "schema": 3, "whenGameStarts": "close" }"#;
        let (_folder, file) = file(Some(newer));

        assert_eq!(file.current().problem.unwrap().code, ErrorCode::NewerFile);
        let refusal = file.change(CLOSE).unwrap_err();
        assert_eq!(refusal.code, ErrorCode::NewerFile);
        assert!(
            refusal
                .message
                .ends_with("The usual settings are used for now, and your change was not saved."),
            "{}",
            refusal.message
        );
        assert_eq!(fs::read_to_string(&file.path).unwrap(), newer);
    }

    #[test]
    fn a_file_that_cannot_be_read_stays_too() {
        let (folder, file) = file(None);
        // Reading a folder fails, as reading a file does that another program holds.
        fs::create_dir(&file.path).unwrap();

        assert_eq!(file.current().problem.unwrap().code, ErrorCode::Storage);
        assert_eq!(file.change(CLOSE).unwrap_err().code, ErrorCode::Storage);
        assert!(file.path.is_dir());
        assert!(!folder.path().join("launcher.json.damaged").exists());
    }
}
