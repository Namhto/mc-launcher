//! The games that run: started from here, or by a launcher that was closed meanwhile. A game does not need
//! the launcher, so it goes on when the launcher ends.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use specta::Type;
use tokio::process::{Child, Command as Program};
use tokio::runtime::Runtime;
use tokio::time::{sleep, timeout};

use super::checks::{LaunchPart, LaunchStepState, Launches};
use super::game_log::GameLogs;
use super::running::{FILE, Running};
use super::{Command, WindowForAGame, crash_file, launcher, window_for_a_game};
use crate::Outlet;
use crate::busy::{Busy, Held, InstanceWork};
use crate::content::change::Changer;
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::instance::{Colour, Instance};
use crate::secret::Secret;
use crate::settings::WhenGameStarts;
use crate::store::{apart, patiently};
use crate::text::{fill, say};

/// How often a game that another launcher started is looked at. This launcher does not hear when it ends.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// How long the log of a game is read after its end.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// The game of an instance, while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RunningGame {
    /// The ID of the instance.
    pub instance: String,
    /// What the instance was called when its game started.
    pub name: String,
    /// The colour of its picture then.
    pub colour: Colour,
    /// When it started, in seconds since 1970.
    pub since: u64,
    /// Whether the player is stopping it.
    pub stopping: bool,
}

struct Entry {
    game: RunningGame,
    running: Running,
    /// The folder of the instance.
    folder: PathBuf,
    held: Option<Held>,
}

pub(crate) struct Games {
    out: Arc<Outlet>,
    launches: Arc<Launches>,
    busy: Busy,
    changer: Arc<Changer>,
    pub logs: Arc<GameLogs>,
    /// How many windows of games are looked for.
    pub looks: Arc<AtomicUsize>,
    all: Mutex<BTreeMap<String, Entry>>,
    /// Whether the window of the launcher went down for the game that started last.
    is_down: AtomicBool,
}

impl Games {
    pub fn new(
        out: Arc<Outlet>,
        launches: Arc<Launches>,
        busy: Busy,
        changer: Arc<Changer>,
    ) -> Self {
        Self {
            logs: Arc::new(GameLogs::new(Arc::clone(&out))),
            out,
            launches,
            busy,
            changer,
            looks: Arc::default(),
            all: Mutex::default(),
            is_down: AtomicBool::new(false),
        }
    }

    pub fn list(&self) -> Vec<RunningGame> {
        games_of(&self.all())
    }

    /// Whoever gets an answer may start the game of the instance. Nobody else can meanwhile.
    pub fn hold(&self, instance: &str) -> Result<Held> {
        let held = self.busy.begin(instance, InstanceWork::Game);
        held.map_err(|in_the_way| in_the_way.is_in_the_way(instance))
    }

    /// Starts the game of an instance and follows it until it ends. There is no answer when it has ended already.
    /// It blocks, and runs inside a tokio runtime.
    pub fn start(
        self: &Arc<Self>,
        command: &Command,
        instance: &Instance,
        folder: PathBuf,
        held: Held,
        token: Option<Secret>,
    ) -> Result<Option<Running>> {
        let mut program = Program::new(&command.program);
        program
            .args(command.arguments.iter().map(|one| one.expose()))
            .current_dir(&command.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        program.creation_flags(launcher::NO_WINDOW);
        let child = program.spawn().map_err(|error| {
            launcher::does_not_start(&command.program, &format!("the game: {error}"))
        })?;
        self.logs.begin(&instance.id, token);
        let mut held = Some(held);
        // It can have ended already.
        let running = child.id().and_then(Running::look);
        if let Some(running) = running {
            // Without the record a launcher that is started later does not know of the game. That is no
            // reason to end it.
            if let Err(error) = running.keep(&folder) {
                self.out.log(LogLevel::Error, format!("launch: {error}"));
            }
            self.enter(instance, running, folder.clone(), held.take());
        }
        let (games, id) = (Arc::clone(self), instance.id.clone());
        tokio::spawn(async move {
            games.follow(&id, &folder, running, child).await;
            // Only of a game that was not entered.
            drop(held);
        });
        Ok(running)
    }

    /// Says what the window of the launcher does now that a game has started. The games are held
    /// meanwhile, so that none can break before the window is down, which would then stay there.
    pub fn make_way(&self, wish: WhenGameStarts, others_go_on: bool) {
        let all = self.all();
        let window = match window_for_a_game(wish, others_go_on) {
            // It has ended already.
            WindowForAGame::GoesDown if all.is_empty() => WindowForAGame::Stays,
            window => window,
        };
        let is_down = window == WindowForAGame::GoesDown;
        self.is_down.store(is_down, Ordering::Release);
        self.out.send(Event::Window(window));
    }

    /// Takes in the games that an earlier launcher started and that still run.
    pub fn find(self: &Arc<Self>, instances: &[(Instance, PathBuf)], runtime: &Runtime) {
        for (instance, folder) in instances {
            let Some(running) = Running::of(folder) else {
                self.tidy_after(folder);
                self.changer.settle(&instance.id);
                continue;
            };
            let Ok(held) = self.hold(&instance.id) else {
                continue;
            };
            self.enter(instance, running, folder.clone(), Some(held));
            let (games, id, folder) = (Arc::clone(self), instance.id.clone(), folder.clone());
            runtime.spawn(async move {
                while games.still_runs(running).await {
                    sleep(LOOK_AGAIN).await;
                    games.look_into_the_file(&id, &folder).await;
                }
                // Nobody told this launcher how it ended.
                let process = Some(running.process);
                games
                    .see_off(&id, &folder, process, Some(running), None)
                    .await;
            });
        }
    }

    /// Sees to what a game left that ended while no launcher was there. It can have crashed.
    pub fn tidy_after(&self, folder: &Path) {
        if Running::of(folder).is_none() {
            crash_file::see_to(folder, Running::last(folder), &self.out);
        }
    }

    /// Ends the game of an instance with every process that it started. It blocks for a moment.
    pub fn stop(&self, instance: &str) -> Result<()> {
        let mut all = self.all();
        let Some(entry) = all.get_mut(instance) else {
            // It has ended by itself meanwhile.
            return Ok(());
        };
        entry.game.stopping = true;
        let running = entry.running;
        self.tell(&all);
        drop(all);
        if running.end() {
            return Ok(());
        }
        let mut all = self.all();
        if let Some(entry) = all.get_mut(instance) {
            entry.game.stopping = false;
            self.tell(&all);
        }
        Err(Error::new(
            ErrorCode::Unavailable,
            say("game.not-stopped"),
            format!("the system did not end {running:?}"),
        ))
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<String, Entry>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn enter(&self, instance: &Instance, running: Running, folder: PathBuf, held: Option<Held>) {
        let game = RunningGame {
            instance: instance.id.clone(),
            name: self.out.clean(&instance.name),
            colour: instance.colour,
            since: running.started,
            stopping: false,
        };
        let entry = Entry {
            game,
            running,
            folder,
            held,
        };
        let mut all = self.all();
        all.insert(instance.id.clone(), entry);
        self.tell(&all);
    }

    /// The event is sent while the games are held, so that the events come in the order of the changes.
    fn tell(&self, all: &BTreeMap<String, Entry>) {
        self.out.send(Event::Games(games_of(all)));
    }

    pub(super) async fn still_runs(&self, running: Running) -> bool {
        let look = move || Running::look(running.process) == Some(running);
        // It fails only when the runtime ends.
        apart(look).await.unwrap_or(false)
    }

    /// Sees to what a game has left, and then says that it has ended.
    async fn see_off(
        self: &Arc<Self>,
        instance: &str,
        folder: &Path,
        process: Option<u32>,
        running: Option<Running>,
        code: Option<i32>,
    ) {
        let (games, instance) = (Arc::clone(self), instance.to_owned());
        let folder = folder.to_owned();
        let work = move || {
            crash_file::see_to(&folder, process, &games.out);
            games.ended(&instance, running, code);
        };
        // It fails only when the runtime ends.
        let _ = apart(work).await;
    }

    /// The log of a game that writes into the pipes of another launcher is in its file.
    async fn look_into_the_file(&self, instance: &str, folder: &Path) {
        let (logs, folder) = (Arc::clone(&self.logs), folder.to_owned());
        let instance = instance.to_owned();
        // It fails only when the runtime ends.
        let _ = apart(move || logs.look_into_the_file(&instance, &folder)).await;
    }

    async fn follow(
        self: &Arc<Self>,
        instance: &str,
        folder: &Path,
        running: Option<Running>,
        mut child: Child,
    ) {
        let process = child.id();
        let said = child.stdout.take().expect("it is piped");
        let complained = child.stderr.take().expect("it is piped");
        let mut read = pin!(self.logs.follow(instance, said, complained));
        let ended = {
            let mut ended = pin!(child.wait());
            tokio::select! {
                ended = &mut ended => {
                    // The rest of it. A process that the game has started can hold the pipes for longer.
                    let _ = timeout(LAST_WORDS, &mut read).await;
                    ended
                }
                () = &mut read => ended.await,
            }
        };
        self.logs.tell_of(instance);
        let code = match ended {
            Ok(status) => status.code(),
            Err(error) => {
                let line = format!("the game of {instance:?} cannot be followed: {error}");
                self.out.log(LogLevel::Error, line);
                None
            }
        };
        self.see_off(instance, folder, process, running, code).await;
    }

    /// It blocks.
    fn ended(&self, instance: &str, running: Option<Running>, code: Option<i32>) {
        let entered = self
            .all()
            .get(instance)
            .map(|entry| (entry.running, entry.folder.join(FILE)));
        let mut turn = None;
        if let Some((entered, record)) = &entered {
            // One that ended at once was never entered, and another may have begun since. The launch is about
            // that one then.
            if Some(*entered) != running {
                return;
            }
            // Before the games are held, and while nobody can begin the next launch. Left behind it does no
            // harm: no process has its number and its time.
            let _ = patiently(|| fs::remove_file(record));
            // Whoever hears of the end sees the mods as they are then.
            turn = Some(self.changer.settle_after_the_game(instance));
        }
        let mut all = self.all();
        let mut was_stopped = false;
        if let Some(entry) = entered.and_then(|_| all.remove(instance)) {
            was_stopped = entry.game.stopping;
            // Before anyone hears of the end, because they may begin the next launch at once.
            drop(entry.held);
            self.tell(&all);
        }
        drop(all);
        drop(turn);

        let said = match code {
            Some(code) => format!("exit code {code}"),
            None => "its exit code is not known".to_owned(),
        };
        let stopped = if was_stopped {
            ", stopped by the player"
        } else {
            ""
        };
        let line = format!("the game of {instance:?} has ended: {said}{stopped}");
        let state = match code {
            _ if was_stopped => LaunchStepState::Stopped,
            None | Some(0) => LaunchStepState::Done,
            Some(code) => LaunchStepState::Failed(Error::new(
                ErrorCode::GameFailed,
                fill("game.failed", &[("code", &code.to_string())]),
                line.clone(),
            )),
        };
        let has_failed = matches!(state, LaunchStepState::Failed(_));
        let level = match has_failed {
            true => LogLevel::Warning,
            false => LogLevel::Info,
        };
        self.out.log(level, line);
        self.launches.change(instance, |launch| {
            let step = launch.step(LaunchPart::Game);
            // A launch that was refused because the game runs is not the one of this game.
            if let Some(step) = step.filter(|step| step.state == LaunchStepState::Going) {
                step.state = state;
                step.text = match step.state {
                    LaunchStepState::Failed(_) => say("launch.game.failed"),
                    _ => say("launch.game.ended"),
                };
                launch.exit_code = code;
            }
        });
        // After any other end the player did not ask for the launcher. Over another game it would be in the way.
        let all = self.all();
        if has_failed && all.is_empty() && self.is_down.swap(false, Ordering::AcqRel) {
            self.out.send(Event::Window(WindowForAGame::ComesBack));
        }
    }
}

fn games_of(all: &BTreeMap<String, Entry>) -> Vec<RunningGame> {
    all.values().map(|entry| entry.game.clone()).collect()
}
