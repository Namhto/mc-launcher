//! Starts the game of an instance, as the work of a task: the checks first, each of which says what is wrong
//! before the window of the game fails to open, and then the command.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::time::sleep;

use super::checks::{Checks, LaunchPart, LaunchWish, Launches, Passed};
use super::games::Games;
use super::running::Running;
use super::try_java::Tried;
use super::{Command, Places, command, crash_file, features, owned, without_a_window};
use crate::Maximiser;
use crate::auth::{Auth, ForAGame};
use crate::busy::InstanceWork;
use crate::content::change::Changer;
use crate::content::faults;
use crate::content::in_worlds::InWorlds;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::install::{self, Installer};
use crate::instance::{self, Instance};
use crate::java::{self, JavaOptions, JavaSettings, Layers, Others, ResolvedJava};
use crate::meta::{Computer, Resolved, versions};
use crate::preset;
use crate::settings::{GameWindow, Settings, SettingsFile, WhenGameStarts};
use crate::store::{apart, on_the_disk};
use crate::task::Step;
use crate::text::{Text, fill, say};
use crate::world::Opener;
use crate::world::backup::{Places as WorldPlaces, Progress};

/// How often the window of a game is looked for that has to be maximised.
const LOOK_FOR_THE_WINDOW: Duration = Duration::from_millis(250);

/// How long. With many mods it can take a minute until it is there.
const LONGEST_LOOK: Duration = Duration::from_secs(180);

/// Says until it is dropped that the launcher looks for the window of a game.
struct Look(Arc<AtomicUsize>);

impl Look {
    fn begin(looks: &Arc<AtomicUsize>) -> Self {
        looks.fetch_add(1, Ordering::AcqRel);
        Self(Arc::clone(looks))
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Java is a program of the console, and none may appear.
#[cfg(windows)]
pub(super) const NO_WINDOW: u32 = 0x0800_0000;

/// What a launch works with. It goes on in the background, so everything in it can be shared.
pub(crate) struct Launcher {
    pub installer: Installer,
    pub auth: Arc<Auth>,
    pub settings: Arc<SettingsFile>,
    pub launches: Arc<Launches>,
    pub games: Arc<Games>,
    pub changer: Arc<Changer>,
    pub maximise: Maximiser,
    /// Starts the demo of the game, which needs no account. Only a test build can ask for it.
    pub is_demo: bool,
    pub computer_memory_mb: u32,
}

/// What was set when Play was pressed. Every step goes by it, so that no two of them disagree when the player
/// changes something meanwhile.
pub(super) struct AsSet {
    pub instance: Instance,
    /// What its presets say about Java, in the order in which they were applied.
    pub presets: Vec<(String, JavaSettings)>,
    pub settings: Settings,
    /// Whether this start does without the further options of Java.
    pub without_options: bool,
}

impl AsSet {
    /// How the window of the game opens.
    fn window(&self) -> GameWindow {
        match self.instance.window.unwrap_or(self.settings.game_window) {
            // No player chooses that. It comes from a file somebody wrote, and no game opens with it.
            GameWindow::Size { width: 0, .. } | GameWindow::Size { height: 0, .. } => {
                GameWindow::default()
            }
            window => window,
        }
    }
}

impl Launcher {
    /// Launches an instance. What was not there of its game is fetched on the way.
    pub async fn launch(&self, id: &str, wish: LaunchWish, task: &Step) -> Result<Text> {
        // An instance that cannot be read fails in the steps.
        let mut set = self.as_set(id).await;
        if let Ok(set) = &mut set {
            set.without_options = wish.without_options;
        }
        let has_mods = set.as_ref().is_ok_and(|set| set.instance.loader.is_some());
        let checks = self.launches.begin(id, has_mods, wish, task);
        let (changer, instance) = (Arc::clone(&self.changer), id.to_owned());
        // In a copy of an instance whose game ran, it has waited for this.
        let settle = move |_: &Path| {
            changer.settle(&instance);
            Ok(())
        };
        on_the_disk(&self.installer.root, settle).await?;
        let not_running = self.is_not_running(id);
        checks.take(LaunchPart::NotRunning, not_running).await?;
        let player = checks.take(LaunchPart::Session, self.session()).await?;
        if let (true, Ok(set)) = (has_mods, &set) {
            let mods = self.mods(id, set, wish.despite_mods);
            checks.take(LaunchPart::Mods, mods).await?;
        }
        let files = async {
            let set = set?;
            let passed = self.files(&set, task).await?;
            Ok(Passed::with(set, passed))
        };
        let set = checks.take_to_its_end(LaunchPart::Files, files).await?;
        let java = self.java(id, &set, task);
        checks.take_to_its_end(LaunchPart::Java, java).await?;
        let world_mods = self.worlds(id, &set, wish, &checks, task).await?;
        let start = self.start(id, &set, &player, world_mods, &checks);
        let game = checks.hand_over(start).await?;
        let is_maximised = set.window() == GameWindow::Maximised;
        let wish = set.settings.when_game_starts;
        let task = task.clone();
        let games = Arc::clone(&self.games);
        let tell = move || {
            // Decided before it is sent: whoever takes an event asks the core for nothing.
            let others_go_on = task.is_beside_others() || games.looks.load(Ordering::Acquire) > 0;
            games.make_way(wish, others_go_on);
        };
        match game {
            _ if !is_maximised => tell(),
            // It has ended already, and the launcher says why.
            None if wish == WhenGameStarts::Close => {}
            None => tell(),
            // The window of the game needs the launcher until it is maximised.
            Some(game) if wish == WhenGameStarts::Close => {
                let look = self.maximise_window_of(game);
                tokio::spawn(async move {
                    // Of a game that has ended before, the launcher says why.
                    if look.await {
                        tell();
                    }
                });
            }
            Some(game) => {
                tell();
                tokio::spawn(self.maximise_window_of(game));
            }
        }
        Ok(say("launch.started"))
    }

    /// Maximises the window of a game as soon as it has one. The answer is whether the game still runs.
    fn maximise_window_of(&self, game: Running) -> impl Future<Output = bool> + Send + use<> {
        let (games, maximise) = (Arc::clone(&self.games), Arc::clone(&self.maximise));
        let look = Look::begin(&games.looks);
        async move {
            let _look = look;
            let began = Instant::now();
            while began.elapsed() < LONGEST_LOOK {
                let maximise = Arc::clone(&maximise);
                let look = apart(move || maximise(game.process));
                // It fails only when the runtime ends.
                if look.await.unwrap_or(true) {
                    return true;
                }
                sleep(LOOK_FOR_THE_WINDOW).await;
                if !games.still_runs(game).await {
                    return false;
                }
            }
            true
        }
    }

    async fn is_not_running(&self, id: &str) -> Result<Passed<()>> {
        let id = id.to_owned();
        on_the_disk(&self.installer.root, move |root| {
            match Running::of(&instance::folder_of(root, &id)?) {
                None => Ok(Passed::with((), say("launch.running.done"))),
                Some(running) => Err(Error::new(
                    ErrorCode::GameRunning,
                    say("launch.running.already"),
                    format!("{id:?} runs already: {running:?}"),
                )),
            }
        })
        .await
    }

    async fn session(&self) -> Result<Passed<ForAGame>> {
        let player = self.auth.for_a_game(&self.installer.net).await?;
        Ok(match &player.notice {
            Some(notice) => Passed {
                text: notice.message.clone(),
                is_note: true,
                value: player,
            },
            None => {
                let text = fill("launch.session.done", &[("name", &player.name)]);
                Passed::with(player, text)
            }
        })
    }

    /// Comes before anything is fetched. What the mods say of themselves can be wrong, so the player can go on.
    async fn mods(&self, id: &str, set: &AsSet, despite: bool) -> Result<Passed<()>> {
        let instance = set.instance.clone();
        let mods = instance::mods_of(&self.installer.root, id)?;
        let look = move |mods: &Path| Ok(faults::look(mods, &instance, &[]));
        let found = on_the_disk(&mods, look).await?;
        if found.is_empty() {
            return Ok(Passed::with((), say("launch.mods.done")));
        }
        let first: Vec<_> = found.iter().take(5).collect();
        let detail = format!("{} about the mods of {id:?}, first {first:?}", found.len());
        let stops = found.iter().any(|one| one.stops_the_game);
        if stops && !despite {
            let message = say("launch.mods.do-not-fit");
            return Err(Error::new(ErrorCode::ModsDoNotFit, message, detail));
        }
        self.installer.out.log(LogLevel::Warning, detail);
        Ok(Passed {
            value: (),
            text: match stops {
                true => say("launch.mods.despite"),
                false => say("launch.mods.noted"),
            },
            is_note: true,
        })
    }

    async fn files(&self, set: &AsSet, task: &Step) -> Result<Text> {
        let was_missing = self.installer.bring(&set.instance.played(), task).await?;
        Ok(match was_missing {
            true => say("launch.files.fetched"),
            false => say("launch.files.done"),
        })
    }

    async fn java(&self, id: &str, set: &AsSet, task: &Step) -> Result<Passed<()>> {
        let looked = async {
            let resolved = self.resolved(set).await?;
            let java = self.installer.java_of(&resolved).await?;
            Ok((resolved, java))
        };
        let (resolved, java) = task.unless_stopped(looked).await?;
        let tried = self.try_options(id, set, &resolved, &java, true, task.stop());
        match tried.await? {
            Tried::Starts(_) => {}
            Tried::Refuses {
                why,
                detail,
                starts_without,
            } => {
                let code = match starts_without {
                    true => ErrorCode::JavaOptionsRefused,
                    false if why.is_memory => ErrorCode::JavaHasNoMemory,
                    false => ErrorCode::JavaDoesNotStart,
                };
                return Err(Error::new(code, why.text, detail));
            }
        }
        let version = resolved.java.major.to_string();
        Ok(match set.without_options {
            true => Passed {
                value: (),
                text: fill("launch.java.without-options", &[("version", &version)]),
                is_note: true,
            },
            false => Passed::with((), fill("launch.java.done", &[("version", &version)])),
        })
    }

    /// Gives the worlds a backup that the game can change for good. The answer are the IDs of the mods that are gone without
    /// one, because the player has said so. The next launch has to ask about them again.
    async fn worlds(
        &self,
        id: &str,
        set: &AsSet,
        wish: LaunchWish,
        checks: &Checks<'_>,
        task: &Step,
    ) -> Result<Vec<String>> {
        let root = &self.installer.root;
        let releases = versions::releases(root.join(versions::FILE), &self.installer.out).await;
        let (this, instance) = (id.to_owned(), set.instance.clone());
        let look = move |root: &Path| {
            let mods = match instance.loader {
                Some(_) => InWorlds::of(&instance::mods_of(root, &this)?),
                None => InWorlds::default(),
            };
            let before = instance::world_mods(root, &this)?;
            let opener = Opener::of(root, &instance, &releases);
            let places = WorldPlaces::of(root, &this)?;
            let worlds = places.at_risk(&opener, mods.lacks_one_of(&before));
            Ok((places, worlds, before))
        };
        let found = on_the_disk(root, look).await;
        if matches!(&found, Ok((_, Ok(worlds), _)) if worlds.is_empty()) {
            return Ok(Vec::new());
        }
        // Also when nobody can say which worlds these are, so that a step has the reason.
        checks.also(LaunchPart::Worlds, say("launch.worlds"));
        let (places, worlds, before) = match found {
            Ok(found) => found,
            Err(error) => {
                let why = async { Err(error) };
                return checks.take_to_its_end(LaunchPart::Worlds, why).await;
            }
        };
        if wish.without_backup {
            let without = Passed {
                value: before,
                text: say("launch.worlds.without-backup"),
                is_note: true,
            };
            let without = async { Ok(without) };
            return checks.take_to_its_end(LaunchPart::Worlds, without).await;
        }
        let most = set.settings.kept_backups;
        let step = task.clone();
        let back_up = async {
            let worlds = worlds?;
            task.part(Some(InstanceWork::BackUpWorld));
            let work = move |_: &Path| {
                let progress = Progress {
                    percent: &|percent| step.percent(percent),
                    stop: step.stop(),
                };
                places.back_up_all(&worlds, most, &progress)
            };
            let has_links = on_the_disk(root, work).await;
            task.part(None);
            Ok(match has_links? {
                true => Passed {
                    value: Vec::new(),
                    text: say("launch.worlds.without-links"),
                    is_note: true,
                },
                false => Passed::with(Vec::new(), say("launch.worlds.done")),
            })
        };
        checks.take_to_its_end(LaunchPart::Worlds, back_up).await
    }

    /// Gives the game, if it has not ended already.
    async fn start(
        &self,
        id: &str,
        set: &AsSet,
        player: &ForAGame,
        gone: Vec<String>,
        checks: &Checks<'_>,
    ) -> Result<Option<Running>> {
        // A launch that was cancelled too late can have started it meanwhile. The native code is made anew
        // for each launch, and a game that runs has it open.
        let held = self.games.hold(id)?;
        let command = self.command(id, set, player).await?;
        checks.show(&command.to_string());
        // Stopped meanwhile: from here on the player stops the game and not the launch.
        checks.go_on()?;
        let instance = set.instance.clone();
        let folder = instance::folder_of(&self.installer.root, id)?;
        let token = player.token.clone();
        let games = Arc::clone(&self.games);
        let (root, this) = (self.installer.root.clone(), id.to_owned());
        let (running, world_mods) = on_the_disk(&folder, move |folder| {
            // What the game loads. Mods can have come while the worlds were backed up.
            let mut mods = match instance.loader {
                Some(_) => InWorlds::of(&instance::mods_of(&root, &this)?).mods,
                None => Vec::new(),
            };
            let still_gone = gone.into_iter().filter(|id| !mods.contains(id));
            let still_gone: Vec<String> = still_gone.collect();
            mods.extend(still_gone);
            let running = games.start(&command, &instance, folder.to_owned(), held, token)?;
            Ok((running, mods))
        })
        .await?;
        let this = id.to_owned();
        let noted = on_the_disk(&self.installer.root, move |root| {
            instance::is_played(root, &this, world_mods)
        });
        // The game runs, and that counts.
        if let Err(error) = noted.await {
            let line = format!("launch: {error}");
            self.installer.out.log(LogLevel::Error, line);
        }
        Ok(running)
    }

    /// Reads what is set now. A launch does it once.
    pub(super) async fn as_set(&self, id: &str) -> Result<AsSet> {
        let (settings, this) = (Arc::clone(&self.settings), id.to_owned());
        let read = on_the_disk(&self.installer.root, move |root| {
            let instance = instance::one(root, &this)?;
            let (presets, faults) = preset::java_of(root, &instance.presets);
            let set = AsSet {
                presets,
                instance,
                settings: settings.current().settings,
                without_options: false,
            };
            Ok((set, faults))
        });
        let (set, faults) = read.await?;
        let faults: Vec<_> = faults.iter().map(ToString::to_string).collect();
        let problem = (!faults.is_empty()).then(|| faults.join("; "));
        self.launches
            .log_once(id, "the Java settings of the presets", problem);
        Ok(set)
    }

    /// The version of an instance with everything that this computer and the window of its game ask for.
    async fn resolved(&self, set: &AsSet) -> Result<Resolved> {
        let version = set.instance.played().id();
        let described = self.installer.describe(&version).await?;
        let features = features(set.window(), self.is_demo);
        described.description.resolve(&Computer::this(), &features)
    }

    /// The command that starts the game of an instance for a player. The game has to be installed. What a
    /// launch needs beside the shared store is made for it: the native code, and the assets by their names.
    pub(super) async fn command(
        &self,
        id: &str,
        set: &AsSet,
        player: &ForAGame,
    ) -> Result<Command> {
        let resolved = self.resolved(set).await?;
        let window = set.window();
        let installer = &self.installer;
        let root = &installer.root;
        let (java, this) = (installer.java_of(&resolved).await?, id.to_owned());
        let places =
            move |root: &Path| Ok((without_a_window(&java), instance::game_of(root, &this)?));
        let (java, game) = on_the_disk(root, places).await?;
        let game_assets = installer.lay_out_assets(&resolved, &game).await?;
        let natives = installer.unpack_natives(&resolved, id).await?;
        let store = install::in_the_store(&resolved, root);
        // With the separators of this system, whatever a part of the path was made from.
        let spelled = |path: &Path| path.components().collect();
        let places = Places {
            java: spelled(&java),
            client: spelled(&store.client),
            libraries: spelled(&store.libraries),
            assets: spelled(&store.assets),
            game_assets: spelled(&game_assets),
            logging: store.logging.map(|file| spelled(&file)),
            natives: spelled(&natives),
            crash: spelled(&crash_file::place(&instance::folder_of(root, id)?)),
            game: spelled(&game),
        };
        let java = self.java_settings(set, &owned(&resolved), Some(&resolved));
        let java_options = java.options(&resolved.default_user_jvm);
        let command = command(&resolved, &places, player, window, &java_options);
        for name in &command.not_filled {
            let line = format!(
                "the options of {} have ${{{name}}}, which is not known",
                resolved.id
            );
            installer.out.log(LogLevel::Warning, line);
        }
        Ok(command)
    }

    /// The places that say something. What `resolved` describes is known once the game is installed.
    fn layers<'a>(&self, set: &'a AsSet, resolved: Option<&Resolved>) -> Layers<'a> {
        Layers {
            instance: &set.instance.java,
            presets: &set.presets,
            launcher: &set.settings.java,
            usual_memory_mb: java::usual_memory(self.computer_memory_mb),
            java: resolved.map(|resolved| resolved.java.major),
        }
    }

    /// What holds for the Java of an instance. `owned` are the options that its version gives Java by itself.
    pub(super) fn java_settings(
        &self,
        set: &AsSet,
        owned: &[String],
        resolved: Option<&Resolved>,
    ) -> ResolvedJava {
        let java = java::resolve(&self.layers(set, resolved), owned);
        match set.without_options {
            true => java.without_the_further_ones(),
            false => java,
        }
    }

    /// The options of Java for an instance as they are set now, for a look at them. No service is asked: before the game
    /// is installed, nobody knows what its version adds.
    pub async fn java_options(&self, id: &str) -> Result<JavaOptions> {
        let set = self.as_set(id).await?;
        let resolved = match set.instance.installed {
            true => Some(self.resolved_in_the_store(&set).await),
            false => None,
        };
        let (owned, suggested) = match &resolved {
            Some(Ok(resolved)) => (owned(resolved), &resolved.default_user_jvm[..]),
            _ => (Vec::new(), &[][..]),
        };
        let known = resolved
            .as_ref()
            .and_then(|resolved| resolved.as_ref().ok());
        let java = self.java_settings(&set, &owned, known);
        let gc = self.layers(&set, known).gc();
        let others = match &resolved {
            Some(Ok(_)) => {
                // A value in a word of its own is none, and the launcher adds where a crash is written down.
                let options = owned.iter().filter(|one| one.starts_with('-')).count() + 1;
                Others::Known(options.try_into().unwrap_or(u32::MAX))
            }
            Some(Err(_)) => Others::Unreadable,
            None => Others::NotInstalled,
        };
        let problem = match &resolved {
            Some(Err(error)) => Some(error.to_string()),
            _ => None,
        };
        self.launches.log_once(id, "the Java options", problem);
        let runs = java.runs(suggested);
        let resolved = resolved.and_then(Result::ok);
        Ok(JavaOptions {
            gc,
            version: resolved.map(|resolved| resolved.java.major),
            runs,
            others,
            extra: java.extra,
        })
    }

    pub(super) async fn resolved_in_the_store(&self, set: &AsSet) -> Result<Resolved> {
        let version = set.instance.played().id();
        let description = self.installer.described_in_the_store(&version).await?;
        description.resolve(&Computer::this(), &features(set.window(), self.is_demo))
    }
}

pub(super) fn does_not_start(java: &Path, said: &str) -> Error {
    let detail = format!("{} {said}", java.display());
    // The Java of the game reads the names of its folders in the letters of one language only.
    let message = match java.to_string_lossy().is_ascii() {
        true => say("launch.java.does-not-start"),
        false => say("launch.java.letters"),
    };
    Error::new(ErrorCode::JavaDoesNotStart, message, detail)
}
