//! Starts the game of an instance, as the work of a task: the checks first, each of which says what is wrong
//! before the window of the game fails to open, and then the command.

use std::io;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::process::Command as Program;
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};

use super::checks::{Checks, LaunchPart, Launches, Passed};
use super::games::Games;
use super::running::Running;
use super::{
    Command, Places, command, crash_file, features, owned, window_for_a_game, without_a_window,
};
use crate::Maximiser;
use crate::auth::{Auth, ForAGame};
use crate::content::change::Changer;
use crate::content::faults;
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::install::{self, Installer};
use crate::instance::{self, Instance};
use crate::java::{self, Layers};
use crate::meta::{Computer, Resolved};
use crate::settings::{GameWindow, Settings, SettingsFile, WhenGameStarts};
use crate::store::on_the_disk;
use crate::task::Step;
use crate::text::{Text, fill, say};

/// How long Java may take to say its version. The first time a virus scanner reads all of it.
const PATIENCE_WITH_JAVA: Duration = Duration::from_secs(60);

/// How much of what Java says goes into the log.
const MOST_OF_JAVA: usize = 1000;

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

impl Launcher {
    /// Launches an instance. What was not there of its game is fetched on the way. `despite` says that the
    /// player wants to start it although its mods do not fit.
    pub async fn launch(&self, id: &str, despite: bool, task: &Step) -> Result<Text> {
        // An instance that cannot be read fails in the steps.
        let has_mods = self
            .instance(id)
            .await
            .is_ok_and(|one| one.loader.is_some());
        let checks = self.launches.begin(id, has_mods, task);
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
        if has_mods {
            let mods = self.mods(id, despite);
            checks.take(LaunchPart::Mods, mods).await?;
        }
        let files = self.files(id, task);
        checks.take(LaunchPart::Files, files).await?;
        checks.take(LaunchPart::Java, self.java(id)).await?;
        let (game, is_maximised) = checks.hand_over(self.start(id, &player, &checks)).await?;
        let wish = self.settings().await?.when_game_starts;
        let (out, task) = (Arc::clone(&self.installer.out), task.clone());
        let (instance, looks) = (id.to_owned(), Arc::clone(&self.games.looks));
        let tell = move || {
            // Decided before it is sent: whoever takes an event asks the core for nothing.
            let others_go_on = task.is_beside_others() || looks.load(Ordering::Acquire) > 0;
            let window = window_for_a_game(wish, others_go_on);
            out.send(Event::GameStarted { instance, window });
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
                let look = spawn_blocking(move || maximise(game.process));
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
    async fn mods(&self, id: &str, despite: bool) -> Result<Passed<()>> {
        let instance = self.instance(id).await?;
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

    async fn files(&self, id: &str, task: &Step) -> Result<Passed<()>> {
        let played = self.instance(id).await?.played();
        let was_missing = self.installer.bring(&played, task).await?;
        let text = match was_missing {
            true => say("launch.files.fetched"),
            false => say("launch.files.done"),
        };
        Ok(Passed::with((), text))
    }

    /// Lets Java say its version. That finds what no look at its files can: a program that something keeps
    /// from running, and a folder that Java cannot find its own files in.
    async fn java(&self, id: &str) -> Result<Passed<()>> {
        let resolved = self.resolved(id).await?;
        let java = self.installer.java_of(&resolved).await?;
        self.try_java(&java).await?;
        let version = resolved.java.major.to_string();
        let text = fill("launch.java.done", &[("version", &version)]);
        Ok(Passed::with((), text))
    }

    async fn try_java(&self, java: &Path) -> Result<()> {
        let mut program = Program::new(java);
        program
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        program.creation_flags(NO_WINDOW);
        let answer = async {
            // The start itself blocks, and only what comes after it can be waited for.
            let started = spawn_blocking(move || program.spawn()).await;
            started.map_err(io::Error::other)??.wait_with_output().await
        };
        let said = match timeout(PATIENCE_WITH_JAVA, answer).await {
            Err(_) => "it did not answer in time".to_owned(),
            Ok(Err(error)) => error.to_string(),
            Ok(Ok(answer)) if answer.status.success() => return Ok(()),
            Ok(Ok(answer)) => {
                let said = String::from_utf8_lossy(&answer.stderr);
                let said: String = said.trim().chars().take(MOST_OF_JAVA).collect();
                format!("{}: {said}", answer.status)
            }
        };
        Err(does_not_start(java, &format!("-version: {said}")))
    }

    /// Gives the game, if it has not ended already, and whether the launcher has to maximise its window.
    async fn start(
        &self,
        id: &str,
        player: &ForAGame,
        checks: &Checks<'_>,
    ) -> Result<(Option<Running>, bool)> {
        // A launch that was cancelled too late can have started it meanwhile. The native code is made anew
        // for each launch, and a game that runs has it open.
        let held = self.games.hold(id)?;
        let command = self.command(id, player).await?;
        checks.show(&command.to_string());
        let is_maximised = self.window_of(id).await? == GameWindow::Maximised;
        // Stopped meanwhile: from here on the player stops the game and not the launch.
        checks.go_on()?;
        let instance = self.instance(id).await?;
        let folder = instance::folder_of(&self.installer.root, id)?;
        let token = player.token.clone();
        let games = Arc::clone(&self.games);
        let running = on_the_disk(&folder, move |folder| {
            games.start(&command, &instance, folder.to_owned(), held, token)
        })
        .await?;
        let this = id.to_owned();
        let noted = on_the_disk(&self.installer.root, move |root| {
            instance::is_played(root, &this)
        });
        // The game runs, and that counts.
        if let Err(error) = noted.await {
            let line = format!("launch: {error}");
            self.installer.out.log(LogLevel::Error, line);
        }
        Ok((running, is_maximised))
    }

    async fn window_of(&self, id: &str) -> Result<GameWindow> {
        let window = match self.instance(id).await?.window {
            Some(own) => own,
            None => self.settings().await?.game_window,
        };
        Ok(match window {
            // No player chooses that. It comes from a file somebody wrote, and no game opens with it.
            GameWindow::Size { width: 0, .. } | GameWindow::Size { height: 0, .. } => {
                GameWindow::default()
            }
            window => window,
        })
    }

    async fn settings(&self) -> Result<Settings> {
        let settings = Arc::clone(&self.settings);
        on_the_disk(&self.installer.root, move |_| {
            Ok(settings.current().settings)
        })
        .await
    }

    async fn instance(&self, id: &str) -> Result<Instance> {
        let id = id.to_owned();
        on_the_disk(&self.installer.root, move |root| instance::one(root, &id)).await
    }

    /// The version of an instance with everything that this computer and the window of its game ask for.
    async fn resolved(&self, id: &str) -> Result<Resolved> {
        let version = self.instance(id).await?.played().id();
        let described = self.installer.describe(&version).await?;
        let features = features(self.window_of(id).await?, self.is_demo);
        described.description.resolve(&Computer::this(), &features)
    }

    /// The command that starts the game of an instance for a player. The game has to be installed. What a
    /// launch needs beside the shared store is made for it: the native code, and the assets by their names.
    pub async fn command(&self, id: &str, player: &ForAGame) -> Result<Command> {
        let resolved = self.resolved(id).await?;
        let window = self.window_of(id).await?;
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
        let own = self.instance(id).await?.java;
        let everywhere = self.settings().await?.java;
        let layers = Layers {
            instance: &own,
            // They come with story E9-1.
            presets: &[],
            launcher: &everywhere,
            usual_memory_mb: java::usual_memory(self.computer_memory_mb),
        };
        let java = java::resolve(&layers, &owned(&resolved));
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
