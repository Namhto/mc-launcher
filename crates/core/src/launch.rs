//! The command that starts a game: the program of its Java, with the options that the description of the
//! version names. What stands in `${...}` in them is filled in here.

mod checks;
mod crash_file;
mod game_log;
mod games;
mod launcher;
mod running;
#[cfg(test)]
mod tests;
mod try_java;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use specta::Type;

use crate::app_info;
use crate::auth::ForAGame;
use crate::meta::{Feature, Resolved};
use crate::secret::Secret;
use crate::settings::{GameWindow, WhenGameStarts};

pub(crate) use checks::Launches;
pub use checks::{Launch, LaunchPart, LaunchStep, LaunchStepState, LaunchWish};
pub(crate) use crash_file::{FILE as JAVA_CRASH, RAW as RAW_JAVA_CRASH};
pub(crate) use game_log::folder_of_the_logs;
pub use game_log::{GameLog, GameLogLine};
pub(crate) use games::Games;
pub use games::RunningGame;
pub(crate) use launcher::Launcher;
pub(crate) use running::FILE as RUNNING;

/// What the game puts into its crash reports as the launcher that started it.
const BRAND: &str = "mc-launcher";

/// What stands in the place of the token wherever somebody reads the command.
const HIDDEN: &str = "[removed]";

/// A game gets this in the place of a token when the session could not be renewed. Single-player works
/// with it, and a server refuses it.
const NO_TOKEN: &str = "0";

/// What the window of the launcher does when a game has started or ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WindowForAGame {
    Stays,
    GoesDown,
    Closes,
    /// The game that it went down for broke, and the launcher says why.
    ComesBack,
}

/// Closing would end the other tasks that still go on, and leave another game without its maximised window, so then
/// the window only goes down.
pub(crate) fn window_for_a_game(wish: WhenGameStarts, others_go_on: bool) -> WindowForAGame {
    match wish {
        WhenGameStarts::KeepOpen => WindowForAGame::Stays,
        WhenGameStarts::Close if !others_go_on => WindowForAGame::Closes,
        WhenGameStarts::Close | WhenGameStarts::Minimise => WindowForAGame::GoesDown,
    }
}

/// The places on the disk that the options name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Places {
    /// The program of the Java that the version runs on.
    pub java: PathBuf,
    /// The game itself, and the folder of all libraries.
    pub client: PathBuf,
    pub libraries: PathBuf,
    pub assets: PathBuf,
    /// Where a version up to 13w48b looks for its assets by their names.
    pub game_assets: PathBuf,
    /// The file that says how the game writes its log.
    pub logging: Option<PathBuf>,
    pub natives: PathBuf,
    /// Where Java writes what it has to say when it crashes itself.
    pub crash: PathBuf,
    /// The `.minecraft` folder of the instance. The game runs in it.
    pub game: PathBuf,
}

/// One option of a command. It can hold the token.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Argument {
    real: Secret,
    /// The same without the token.
    shown: String,
}

impl Argument {
    /// The option as Java gets it, and nobody else.
    pub fn expose(&self) -> &str {
        self.real.expose()
    }

    /// The option as it can be read in a log and on the screen.
    pub fn shown(&self) -> &str {
        &self.shown
    }
}

impl fmt::Debug for Argument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.shown.fmt(f)
    }
}

/// How a game is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    pub program: PathBuf,
    pub arguments: Vec<Argument>,
    /// The folder that the game runs in.
    pub folder: PathBuf,
    /// What stands in `${...}` in the options and is not known here. It stays as it is, as in Mojang's
    /// launcher, and the log names it.
    pub not_filled: BTreeSet<String>,
}

/// As the player reads it: without the token, and without the long list of libraries. The program and the
/// options with a space in them stand in quotes, so that one sees where each ends.
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let program = self.program.file_stem().unwrap_or_default();
        write!(f, "{}", program.to_string_lossy())?;
        let mut is_class_path = false;
        for argument in &self.arguments {
            match argument.shown() {
                _ if is_class_path => write!(f, " ...")?,
                shown if shown.is_empty() || shown.contains(char::is_whitespace) => {
                    write!(f, " \"{shown}\"")?;
                }
                shown => write!(f, " {shown}")?,
            }
            is_class_path = matches!(argument.shown(), "-cp" | "-classpath" | "--class-path");
        }
        Ok(())
    }
}

/// What a launch asks of the description, for a window like this one.
pub(crate) fn features(window: GameWindow, is_demo: bool) -> Vec<Feature> {
    let size = window.size().map(|_| Feature::CustomResolution);
    size.into_iter()
        .chain(is_demo.then_some(Feature::DemoUser))
        .collect()
}

/// The command for a version that was resolved with the `features` of the window. `java_options` come
/// before those of the version, and Java takes the last one of two that say the same. The order does not
/// protect from everything: a word without a hyphen is the class to start, and `@file` brings more options.
/// So `java.rs` looks at the options of a player first.
pub(crate) fn command(
    resolved: &Resolved,
    places: &Places,
    player: &ForAGame,
    window: GameWindow,
    java_options: &[String],
) -> Command {
    let values = Values::of(resolved, places, player, window);
    let mut filling = Filling {
        values,
        arguments: Vec::new(),
        not_filled: BTreeSet::new(),
    };
    // The options of the player are taken as they are.
    for option in java_options {
        filling.plain(option);
    }
    filling.plain(&crash_file::option(&places.crash));
    for option in &resolved.jvm {
        filling.add(option);
    }
    if let Some(logging) = &resolved.logging
        && places.logging.is_some()
    {
        filling.add(&logging.argument);
    }
    filling.plain(&resolved.main_class);
    for option in &resolved.game {
        filling.add(option);
    }
    // No description names it.
    if window == GameWindow::FullScreen {
        filling.plain("--fullscreen");
    }
    Command {
        program: places.java.clone(),
        arguments: filling.arguments,
        folder: places.game.clone(),
        not_filled: filling.not_filled,
    }
}

/// The options that a version gives Java by itself.
pub(crate) fn owned(resolved: &Resolved) -> Vec<String> {
    let logging = resolved.logging.iter().map(|logging| &logging.argument);
    resolved.jvm.iter().chain(logging).cloned().collect()
}

/// What the names in `${...}` stand for: the value, and the same without the token.
struct Values(BTreeMap<&'static str, (String, String)>);

impl Values {
    fn of(resolved: &Resolved, places: &Places, player: &ForAGame, window: GameWindow) -> Self {
        let mut values = BTreeMap::new();
        let mut open = |name: &'static str, value: String| {
            values.insert(name, (value.clone(), value));
        };
        let spelled = |path: &Path| path.display().to_string();
        open("launcher_name", BRAND.to_owned());
        open("launcher_version", app_info().version.to_owned());

        open("natives_directory", spelled(&places.natives));
        open("library_directory", spelled(&places.libraries));
        open("classpath_separator", SEPARATOR.to_owned());
        let libraries = resolved.libraries.iter();
        let mut class_path: Vec<String> = libraries
            .map(|library| spelled(&below(&places.libraries, &library.path)))
            .collect();
        class_path.push(spelled(&places.client));
        open("classpath", class_path.join(SEPARATOR));
        if let Some(logging) = &places.logging {
            open("path", spelled(logging));
        }

        open("version_name", resolved.id.clone());
        let kind = resolved.kind.as_deref().unwrap_or("release");
        open("version_type", kind.to_owned());
        open("game_directory", spelled(&places.game));
        open("assets_root", spelled(&places.assets));
        open("assets_index_name", resolved.asset_index.id.clone());
        open("game_assets", spelled(&places.game_assets));
        if let Some((width, height)) = window.size() {
            open("resolution_width", width.to_string());
            open("resolution_height", height.to_string());
        }

        open("auth_player_name", player.name.clone());
        open("auth_uuid", player.id.clone());
        // An account of Microsoft.
        open("user_type", "msa".to_owned());
        open("user_properties", "{}".to_owned());
        // The game puts these two into what it reports to Mojang about its use, and takes an empty one as
        // none.
        open("clientid", String::new());
        open("auth_xuid", String::new());

        let token = player.token.as_ref().map_or(NO_TOKEN, Secret::expose);
        let id = &player.id;
        let mut secret = |name, text: &dyn Fn(&str) -> String| {
            let shown = match player.token {
                Some(_) => text(HIDDEN),
                None => text(NO_TOKEN),
            };
            values.insert(name, (text(token), shown));
        };
        secret("auth_access_token", &str::to_owned);
        // The versions before 1.7 take both as one.
        secret("auth_session", &|token| format!("token:{token}:{id}"));
        Self(values)
    }
}

/// What stands between two entries of the class path.
const SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };

/// A path with `/` between its parts below a folder, as the system writes it.
fn below(folder: &Path, path: &str) -> PathBuf {
    folder.join(path).components().collect()
}

struct Filling {
    values: Values,
    arguments: Vec<Argument>,
    not_filled: BTreeSet<String>,
}

impl Filling {
    fn plain(&mut self, option: &str) {
        self.arguments.push(Argument {
            real: Secret::new(option),
            shown: option.to_owned(),
        });
    }

    fn add(&mut self, option: &str) {
        let (mut real, mut shown) = (String::new(), String::new());
        let mut rest = option;
        // A value is not searched again, so a `${...}` inside of it stays as it is.
        while let Some((before, name, after)) = next_name(rest) {
            real.push_str(before);
            shown.push_str(before);
            if let Some((value, without)) = self.values.0.get(name) {
                real.push_str(value);
                shown.push_str(without);
            } else {
                self.not_filled.insert(name.to_owned());
                let as_it_is = &rest[before.len()..rest.len() - after.len()];
                real.push_str(as_it_is);
                shown.push_str(as_it_is);
            }
            rest = after;
        }
        real.push_str(rest);
        shown.push_str(rest);
        self.arguments.push(Argument {
            real: Secret::new(real),
            shown,
        });
    }
}

/// The first `${name}` of a text, with what is before and after it.
fn next_name(text: &str) -> Option<(&str, &str, &str)> {
    let (before, begun) = text.split_once("${")?;
    let (name, after) = begun.split_once('}')?;
    Some((before, name, after))
}

/// The program beside `java` that opens no window for its output, where there is one.
pub(crate) fn without_a_window(java: &Path) -> PathBuf {
    let other = java.with_file_name("javaw.exe");
    if cfg!(windows) && other.is_file() {
        other
    } else {
        java.to_owned()
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;
    use crate::java::{JavaSettings, Layers, resolve};
    use crate::meta::{Arch, Computer, Os, Services, description};

    const TOKEN: &str = "eyJhbGciOiJSUzI1NiJ9.a-token";

    fn player(token: Option<&str>) -> ForAGame {
        ForAGame {
            id: "069a79f444e94726a5befca90e38aaf5".to_owned(),
            name: "Notch".to_owned(),
            token: token.map(Secret::new),
            notice: None,
        }
    }

    fn places(root: &Path) -> Places {
        let game = root.join("instances").join("survival").join(".minecraft");
        let shared = root.join("shared");
        Places {
            java: shared.join("java").join("javaw.exe"),
            client: shared.join("client.jar"),
            libraries: shared.join("libraries"),
            assets: shared.join("assets"),
            game_assets: shared.join("assets"),
            logging: Some(shared.join("assets").join("log.xml")),
            natives: root.join("instances").join("survival").join("natives"),
            crash: root
                .join("instances")
                .join("survival")
                .join("java-crash.raw"),
            game,
        }
    }

    const USUAL: GameWindow = GameWindow::Size {
        width: 1280,
        height: 720,
    };

    /// A recorded version of Mojang for a computer of today with Windows.
    fn version(id: &str, window: GameWindow) -> Resolved {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mojang/versions");
        let file = std::fs::read(folder.join(format!("{id}.json"))).unwrap();
        let (description, _) = description::read(&file, &Services::default().hosts).unwrap();
        let computer = Computer {
            os: Os::Windows,
            arch: Arch::X64,
            os_version: "10.0.26300".to_owned(),
        };
        description
            .resolve(&computer, &features(window, false))
            .unwrap()
    }

    fn shown(command: &Command) -> Vec<&str> {
        command.arguments.iter().map(Argument::shown).collect()
    }

    fn real(command: &Command) -> Vec<&str> {
        command.arguments.iter().map(Argument::expose).collect()
    }

    /// The files say how each version starts, one option on a line and one library too. They were compared
    /// with the description of the version, and games were started with these commands (E6-1).
    #[cfg(windows)]
    #[test]
    fn the_commands_are_the_known_good_ones() {
        let root = Path::new(r"C:\data");
        for id in ["26.4.1", "1.20.1", "1.8.9"] {
            let resolved = version(id, USUAL);
            let store = crate::install::in_the_store(&resolved, root);
            let places = Places {
                client: store.client.components().collect(),
                logging: store.logging.map(|file| file.components().collect()),
                ..places(root)
            };
            let java_options = &resolved.default_user_jvm;

            let command = command(
                &resolved,
                &places,
                &player(Some(TOKEN)),
                USUAL,
                java_options,
            );

            let mut lines = vec![command.program.display().to_string()];
            for option in real(&command) {
                lines.push(option.replace(';', ";\n    "));
            }
            let own = concat!("launcher.version=", env!("CARGO_PKG_VERSION"));
            let is = lines.join("\n").replace(own, "launcher.version=<own>") + "\n";
            let file = format!("tests/fixtures/launch/{id}.txt");
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
            let good = std::fs::read_to_string(&file).unwrap_or_default();
            assert!(
                is == good.replace("\r\n", "\n"),
                "{id} is started with:\n{is}"
            );
            assert_eq!(command.folder, places.game);
            assert!(command.not_filled.is_empty(), "{:?}", command.not_filled);
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_program_that_opens_no_window_is_taken_where_there_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let java = folder.path().join("java.exe");
        assert_eq!(without_a_window(&java), java);

        let other = folder.path().join("javaw.exe");
        std::fs::write(&other, "").unwrap();
        assert_eq!(without_a_window(&java), other);
    }

    #[test]
    fn the_token_is_in_the_command_and_nowhere_to_be_read() {
        // This one has it twice, once in a longer text.
        let mut resolved = version("1.8.9", USUAL);
        resolved.game.push("${auth_session}".to_owned());
        let places = places(Path::new("data"));

        let one = command(&resolved, &places, &player(Some(TOKEN)), USUAL, &[]);

        let with_it = real(&one).into_iter().filter(|text| text.contains(TOKEN));
        assert_eq!(with_it.count(), 2);
        assert!(!format!("{one:?}").contains(TOKEN));
        let shown = shown(&one);
        let at = shown.iter().position(|text| *text == "--accessToken");
        assert_eq!(shown[at.unwrap() + 1], "[removed]");
        let session = "token:[removed]:069a79f444e94726a5befca90e38aaf5";
        assert_eq!(*shown.last().unwrap(), session);

        // Without a session there is nothing to hide, and the log can say so.
        let one = command(&resolved, &places, &player(None), USUAL, &[]);
        assert_eq!(real(&one)[at.unwrap() + 1], "0");
        assert_eq!(real(&one), self::shown(&one));
    }

    #[test]
    fn the_window_is_a_size_or_the_whole_screen() {
        for id in ["26.4.1", "1.8.9"] {
            let start = |window| {
                let resolved = version(id, window);
                let one = command(
                    &resolved,
                    &places(Path::new("data")),
                    &player(None),
                    window,
                    &[],
                );
                shown(&one).join(" ")
            };
            let size = GameWindow::Size {
                width: 1600,
                height: 900,
            };

            assert!(start(size).ends_with(" --width 1600 --height 900"), "{id}");
            assert!(!start(size).contains("--fullscreen"), "{id}");
            assert!(
                start(GameWindow::FullScreen).ends_with(" --fullscreen"),
                "{id}"
            );
            assert!(!start(GameWindow::FullScreen).contains("--width"), "{id}");
            // Nothing can ask the game itself for this one.
            assert!(
                start(GameWindow::Maximised).ends_with(" --width 1280 --height 720"),
                "{id}"
            );
            assert!(
                !start(GameWindow::Maximised).contains("--fullscreen"),
                "{id}"
            );
        }
    }

    #[test]
    fn the_options_of_the_player_come_before_those_of_the_launcher() {
        let resolved = version("1.20.1", USUAL);
        let theirs = ["-Xmx4G", "-Djava.library.path=elsewhere", "${classpath}"];
        let theirs = theirs.map(str::to_owned);

        let one = command(
            &resolved,
            &places(Path::new("data")),
            &player(None),
            USUAL,
            &theirs,
        );

        let options = shown(&one);
        // Nothing is filled in what the player wrote.
        assert_eq!(options[..3], theirs);
        let begins = |text: &str| options.iter().rposition(|option| option.starts_with(text));
        let main = begins("net.minecraft.client.main.Main").unwrap();
        assert!(begins("-Djava.library.path=").unwrap() > 2);
        assert!(begins("-Dlog4j.configurationFile=").unwrap() < main);
        assert!(begins("--username").unwrap() > main);
    }

    #[test]
    fn a_value_is_not_filled_again_and_what_is_not_known_stays() {
        let mut resolved = version("1.8.9", USUAL);
        resolved.game = ["${auth_player_name}", "a${new}b${version_name}${", "${new}"]
            .map(str::to_owned)
            .to_vec();
        let mut player = player(Some(TOKEN));
        player.name = "${auth_access_token}".to_owned();

        let one = command(&resolved, &places(Path::new("data")), &player, USUAL, &[]);

        let options = real(&one);
        let last = &options[options.len() - 3..];
        assert_eq!(last, ["${auth_access_token}", "a${new}b1.8.9${", "${new}"]);
        assert_eq!(one.not_filled, BTreeSet::from(["new".to_owned()]));
    }

    #[test]
    fn what_a_version_gives_java_is_owned_and_what_it_suggests_is_not() {
        let resolved = version("26.4.1", USUAL);

        let owned = owned(&resolved);

        let has = |start: &str| owned.iter().any(|option| option.starts_with(start));
        assert!(has("-Djna.tmpdir=") && has("-Dlog4j.configurationFile="));
        assert!(!has("-XX:+UseZGC") && !has("-XX:MaxRAMPercentage"));

        // The version has options of the first two names too, and Java takes all of them.
        let mine = [
            "--add-exports=java.base/sun.nio.ch=ALL-UNNAMED",
            "--enable-native-access=mine",
            "-Djna.tmpdir=C:/mine",
        ];
        assert!(has("--add-exports") && has("--enable-native-access"));
        let own = JavaSettings {
            extra_args: mine.map(str::to_owned).to_vec(),
            ..JavaSettings::default()
        };
        let layers = Layers {
            instance: &own,
            presets: &[],
            launcher: &JavaSettings::default(),
            usual_memory_mb: 2048,
            java: None,
        };
        assert_eq!(resolve(&layers, &owned).options(&[])[1..], mine[..2]);
    }

    #[test]
    fn a_version_that_says_nothing_of_its_log_has_no_option_for_it() {
        let mut resolved = version("1.8.9", USUAL);
        resolved.logging = None;
        let places = Places {
            logging: None,
            ..places(Path::new("data"))
        };

        let one = command(&resolved, &places, &player(None), USUAL, &[]);

        assert!(
            shown(&one)
                .iter()
                .all(|option| !option.contains("log4j.conf"))
        );
    }
}
