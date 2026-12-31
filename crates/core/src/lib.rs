//! The core of MC Launcher.
//!
//! This library is the only part of the launcher that touches the network, the disk and sign-in
//! tokens. It has no UI code and does not depend on Tauri, so everything in it can be called and
//! tested without a window: the command-line test binary in `crates/cli` does that. The app in
//! `src-tauri` connects it to the UI: it passes on the commands of the UI and the events of the
//! core. The TypeScript types of both are generated from the types here.

mod about;
pub mod auth;
pub mod browser;
pub mod busy;
pub mod content;
pub mod credentials;
pub mod error;
pub mod event;
mod filter;
mod first_start;
mod ids;
mod install;
pub mod instance;
pub mod java;
pub mod launch;
pub mod loader;
mod log;
pub mod meta;
pub mod net;
mod panic;
pub mod preset;
pub mod profile;
mod secret;
pub mod settings;
mod signs;
pub mod store;
pub mod task;
pub mod text;
mod throttle;
pub mod world;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use sysinfo::{MemoryRefreshKind, System};
use tokio::time::timeout;

pub use about::{AppInfo, Page, app_info};
use auth::{Auth, Kept, SignIn, Way};
use browser::{Browser, Opener};
use busy::{Begun, Busy, ForInstance, InstanceWork, LookForGames};
use content::add::{Adder, Terms};
use content::change::{Changer, ModChange, ModRemoval};
use content::choose::{ModVersion, VersionDoubts};
use content::faults::ModFinding;
use content::icons::{self, Icon, IconOf, Icons};
use content::iris::{self, ForIris, IrisPlan};
use content::left::LeftOut;
use content::modrinth::{Modrinth, page_of};
use content::mods::{self, FoundMods, ModSearch};
use content::packs::add::{self as add_packs, AddedPacks};
use content::packs::copy::{self, PacksElsewhere};
use content::packs::find::{self as find_packs, FoundPacks, PackSearch};
use content::packs::online::{Hashes, PackUpdates, Packer};
use content::packs::{self, InstancePack, PackKind};
use content::plan::ModPlan;
use content::portable::{Portable, PresetOf};
use content::update::{InstanceMods, ModUpdates};
use content::{Fits, Kind, Source, SourceId};
use credentials::{CredentialStore, InMemory};
use error::{Error, ErrorCode, Result};
use event::{Event, LogLevel, LogLine};
use filter::Filter;
use first_start::FirstStart;
use install::Installer;
use instance::{
    Instance, InstanceChange, InstanceCopy, Instances, NewInstance, Recycler, UnusableInstance,
    WorldNames,
};
use java::{JavaOptions, JavaSettings, JavaTest, Layers, Memory, MemoryOf};
use launch::{
    GameLog, Games, Launch, LaunchWish, Launcher, Launches, RunningGame, folder_of_the_logs,
};
use loader::demand::LoaderTooOld;
use loader::fabric::{self, FabricVersions};
use loader::{Loader, LoaderKind, Played};
use log::LogFile;
use meta::description::kept::Sources;
use meta::versions::Releases;
use meta::{Computer, Described, Description, GameVersions, Resolved, versions};
use net::Net;
use preset::apply::{Applier, IrisHere, PresetPlanSeen, Whole, Wish};
use preset::matrix::{Column, Look, PresetGames, columns};
use preset::packs::PacksHere;
use preset::plan::{Here, PresetPlan};
use preset::{Entry, Preset, PresetChange, PresetSeen, PresetsSeen};
use settings::{CurrentSettings, SettingChange, SettingsFile};
use signs::on_one_line;
use store::DataFolder;
use task::{Task, TaskState, Tasks};
use text::{Text, fill, say};
use throttle::{Pass, Throttle};
use world::World;
use world::backup::{Places, Progress, RestoreTo, WorldBackup};

/// The name and the version as one text.
fn title() -> String {
    let AppInfo { name, version, .. } = app_info();
    format!("{name} {version}")
}

/// The longest problem report the log takes, in characters. The rest is cut off.
const LONGEST_REPORT: usize = 4000;

/// How many problem reports the log takes in a minute. A screen that fails on every log line would
/// otherwise fill the log with reports of its own reports.
const REPORTS_PER_MINUTE: u32 = 20;

/// Where unfinished downloads wait, inside the data folder. Like everything in `cache`, it can be
/// deleted at any time.
const UNFINISHED_DOWNLOADS: &str = "cache/downloads";

/// How much of a report is read, in characters. It is filtered before it is cut to its length, so that
/// no secret is cut in two and passes.
const LARGEST_REPORT: usize = 100_000;

/// How many errors the diagnostics show, and how many characters of each.
const ERRORS_SHOWN: usize = 20;
const LONGEST_ERROR_SHOWN: usize = 1000;

/// How long the tasks have to tidy up before the launcher ends. Most need far less than a second.
const LAST_PATIENCE: Duration = Duration::from_secs(10);

/// How long a test of Java may take to end when the launcher closes. Most need a few milliseconds.
const PATIENCE_WITH_A_TEST: Duration = Duration::from_secs(2);

/// How long a preset waits for the names of the pages of its mods.
const PATIENCE_FOR_PAGES: Duration = Duration::from_secs(3);

/// Where every event leaves the core, whichever part of it has something to say. Nothing gets past
/// the filter here, neither to the listener nor into the file of the launcher log.
pub(crate) struct Outlet {
    listener: Box<dyn Fn(Event) + Send + Sync>,
    filter: Filter,
    file: Option<LogFile>,
}

impl Outlet {
    pub(crate) fn to(listener: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self {
            listener: Box::new(listener),
            filter: Filter::of_this_user(),
            file: None,
        }
    }

    /// The same outlet, which also writes each log line into a file.
    fn with_file(self, file: LogFile) -> Self {
        Self {
            file: Some(file),
            ..self
        }
    }

    /// It can run while the list of tasks is held, so it asks the tasks for nothing.
    pub(crate) fn send(&self, event: Event) {
        let event = match event {
            Event::Log(line) => {
                let line = LogLine {
                    level: line.level,
                    text: self.clean(&line.text),
                };
                if let Some(file) = &self.file {
                    file.write(&line);
                }
                Event::Log(line)
            }
            // The texts of a launch and of a game are filtered where they are kept.
            Event::CloseAsked
            | Event::Drag(_)
            | Event::FirstInstance
            | Event::Launch(_)
            | Event::Games(_)
            | Event::Window(_)
            | Event::GameLog(_) => event,
            Event::Task(task) => Event::Task(Task {
                title: self.clean_text(&task.title),
                stage: self.clean_text(&task.stage),
                state: match task.state {
                    TaskState::Failed(error) => TaskState::Failed(self.clean_error(error)),
                    state => state,
                },
                ..task
            }),
            Event::TasksGone(gone) => Event::TasksGone(gone),
            Event::SignIn(SignIn::SignedOut {
                problem: Some(problem),
                failed,
            }) => Event::SignIn(SignIn::SignedOut {
                problem: Some(self.clean_error(problem)),
                failed,
            }),
            Event::SignIn(SignIn::SignedIn {
                player,
                problem: Some(problem),
            }) => Event::SignIn(SignIn::SignedIn {
                player,
                problem: Some(self.clean_error(problem)),
            }),
            Event::SignIn(state) => Event::SignIn(state),
        };
        (self.listener)(event);
    }

    /// A text without secrets and without the name of the user in a path.
    pub(crate) fn clean(&self, text: &str) -> String {
        self.filter.clean(text)
    }

    pub(crate) fn clean_text(&self, text: &Text) -> Text {
        text.cleaned(&self.filter)
    }

    pub(crate) fn clean_error(&self, error: Error) -> Error {
        Error {
            code: error.code,
            message: self.clean_text(&error.message),
            detail: self.clean(&error.detail),
        }
    }

    pub(crate) fn log(&self, level: LogLevel, text: String) {
        self.send(Event::Log(LogLine { level, text }));
    }
}

/// Maximises the window of the game with this process, and says whether there is nothing more to do. A game has
/// no window for its first seconds.
pub type Maximiser = Arc<dyn Fn(u32) -> bool + Send + Sync>;

/// Shows a folder of the data folder to the player.
pub type FolderShower = Box<dyn Fn(&Path) -> std::io::Result<()> + Send + Sync>;

/// What the core reaches outside of itself. The app has the real services, the browser of the player, and
/// the credential store and the recycle bin of the system; a test has its own.
pub struct Outside {
    pub net: net::Settings,
    pub sign_in: auth::Services,
    pub meta: meta::Services,
    pub content: content::Services,
    pub browser: Opener,
    /// Where the sign-in is kept when the launcher ends.
    pub credentials: Arc<dyn CredentialStore>,
    pub recycle: Recycler,
    /// Shows a folder to the player, in the Explorer of Windows.
    pub show_folder: FolderShower,
    /// Maximises the window of a game.
    pub maximise: Maximiser,
    /// How much memory the computer has.
    pub memory_mb: u32,
    /// Starts the demo of the game, without an account. A release build has no such thing.
    #[cfg(debug_assertions)]
    pub demo: bool,
}

impl Default for Outside {
    /// The real services, no browser, no recycle bin, and a sign-in that ends with the core.
    fn default() -> Self {
        Self {
            net: net::Settings::default(),
            sign_in: auth::Services::default(),
            meta: meta::Services::default(),
            content: content::Services::default(),
            browser: Box::new(|_| Err(std::io::Error::other("this core has no browser"))),
            credentials: Arc::new(InMemory::default()),
            recycle: Box::new(|_| Err(std::io::Error::other("this core has no recycle bin"))),
            show_folder: Box::new(|_| Err(std::io::Error::other("this core shows no folders"))),
            maximise: Arc::new(|_| true),
            memory_mb: memory_of_this_computer(),
            #[cfg(debug_assertions)]
            demo: false,
        }
    }
}

/// Nothing when the system does not say.
fn memory_of_this_computer() -> u32 {
    let Ok(mut system) = System::new() else {
        return 0;
    };
    system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    u32::try_from(system.total_memory() / 1024 / 1024).unwrap_or(u32::MAX)
}

/// The running core. Whoever creates it opens the data folder and says where the events go.
pub struct Core {
    data: DataFolder,
    /// The operating system and its version, for whoever reads the log.
    system: String,
    out: Arc<Outlet>,
    reports: Mutex<Throttle>,
    /// What the log says of the instances that the last look could not use.
    unusable: Mutex<HashSet<String>>,
    /// What the log says last of the settings that could not be read.
    settings_problem: Mutex<Option<String>>,
    recycle: Arc<Recycler>,
    busy: Busy,
    show_folder: FolderShower,
    maximise: Maximiser,
    is_demo: bool,
    memory_mb: u32,
    settings: Arc<SettingsFile>,
    net_settings: net::Settings,
    net: OnceLock<Result<Net>>,
    tasks: Tasks,
    auth: Arc<Auth>,
    browser: Arc<Browser>,
    launches: Arc<Launches>,
    games: Arc<Games>,
    meta: meta::Services,
    content: content::Services,
    /// It is made when it is first asked for. There is one, because it counts its requests.
    modrinth: OnceLock<Arc<Modrinth>>,
    /// Mods are added one after another, and so are resource packs.
    mods_turn: Arc<tokio::sync::Mutex<()>>,
    packs_turn: Arc<tokio::sync::Mutex<()>>,
    /// What the files of the resource packs are.
    pack_hashes: Arc<Hashes>,
    /// One at a time asks for which versions the presets are ready.
    matrix_turn: tokio::sync::Mutex<()>,
    /// How many have asked so far. Only the last one is still wanted.
    matrix_looks: AtomicU64,
    mods_left: Arc<LeftOut>,
    changer: Arc<Changer>,
    /// Ends the look at a version of a mod that goes on.
    doubting: Mutex<net::CancellationToken>,
    /// Ends the test of Java that goes on, and for which instance that is.
    testing_java: Mutex<(String, net::CancellationToken)>,
}

/// What the log says of an instance whose file is of no use.
fn problem_of(id: &str, problem: &Error) -> String {
    format!("the instance {id:?}: {problem}")
}

impl Core {
    pub fn new(data: DataFolder, events: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self::with_network(data, net::Settings::default(), events)
    }

    /// A core whose network works by other numbers than the usual ones. The tests and the
    /// command-line binary use it to reach the test server on this computer.
    pub fn with_network(
        data: DataFolder,
        net: net::Settings,
        events: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let outside = Outside {
            net,
            ..Outside::default()
        };
        Self::with_outside(data, outside, events)
    }

    pub fn with_outside(
        data: DataFolder,
        outside: Outside,
        events: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let Outside {
            net: net_settings,
            sign_in,
            meta,
            content,
            browser,
            credentials,
            recycle,
            show_folder,
            maximise,
            memory_mb,
            #[cfg(debug_assertions)]
                demo: is_demo,
        } = outside;
        #[cfg(not(debug_assertions))]
        let is_demo = false;
        store::aside::tidy_up(data.root());
        let browser = Browser::new(browser, net_settings.http_to_this_computer);
        let system = os_info::get().to_string();
        let file = LogFile::in_folder(data.root().join(log::FOLDER));
        // Only in the file: it is no news for a screen.
        file.write(&LogLine {
            level: LogLevel::Info,
            text: format!("{} started on {system}", title()),
        });
        let out = Arc::new(Outlet::to(events).with_file(file));
        let launches = Arc::new(Launches::new(Arc::clone(&out)));
        let busy = Busy::default();
        let recycle = Arc::new(recycle);
        let changer = Arc::new(Changer {
            root: data.root().to_owned(),
            out: Arc::clone(&out),
            busy: busy.clone(),
            recycle: Arc::clone(&recycle),
            turn: Mutex::default(),
        });
        let accounts = data.root().join(auth::ACCOUNTS);
        let kept = Kept::new(accounts, credentials);
        let browser = Arc::new(browser);
        let auth = Auth::new(sign_in, Arc::clone(&browser), kept, Arc::clone(&out));
        #[cfg(debug_assertions)]
        if is_demo {
            auth.plays_a_demo();
        }
        Self {
            settings: Arc::new(SettingsFile::at(data.root().join(settings::FILE))),
            data,
            system,
            tasks: Tasks::new(Arc::clone(&out), task::TICK, busy.clone()),
            auth: Arc::new(auth),
            browser,
            games: Arc::new(Games::new(
                Arc::clone(&out),
                Arc::clone(&launches),
                busy.clone(),
                Arc::clone(&changer),
            )),
            launches,
            meta,
            content,
            modrinth: OnceLock::new(),
            mods_turn: Arc::default(),
            packs_turn: Arc::default(),
            pack_hashes: Arc::default(),
            matrix_turn: tokio::sync::Mutex::default(),
            matrix_looks: AtomicU64::new(0),
            mods_left: Arc::default(),
            changer,
            doubting: Mutex::default(),
            testing_java: Mutex::default(),
            out,
            unusable: Mutex::default(),
            recycle,
            busy,
            show_folder,
            maximise,
            is_demo,
            memory_mb,
            settings_problem: Mutex::default(),
            reports: Mutex::new(Throttle::new(REPORTS_PER_MINUTE, Duration::from_secs(60))),
            net_settings,
            net: OnceLock::new(),
        }
    }

    pub fn data(&self) -> &DataFolder {
        &self.data
    }

    /// The settings of the launcher as they are on the disk. When their file cannot be used, the usual
    /// ones hold, and the answer says why.
    pub fn settings(&self) -> CurrentSettings {
        let current = self.settings.current();
        let problem = current.problem.as_ref();
        let problem = problem.map(|problem| format!("settings: {problem}"));
        let mut known = self
            .settings_problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // The screens read them again and again, and the log needs a problem once.
        if let Some(problem) = problem.as_ref().filter(|_| *known != problem) {
            self.log(LogLevel::Error, problem.clone());
        }
        *known = problem;
        drop(known);
        current
    }

    /// The further options of Java that an instance has, and what its Java gets in the end. It runs inside a tokio
    /// runtime.
    pub async fn java_options(&self, id: &str) -> Result<JavaOptions> {
        self.launcher()?.java_options(id).await
    }

    /// Lets the Java of an instance start with its options, without the game, and says what came of it. It runs inside a
    /// tokio runtime.
    pub async fn test_java_options(&self, id: &str) -> Result<JavaTest> {
        let stop = net::CancellationToken::new();
        // Before it begins, so that a delete that begins after it finds it.
        self.test_java_next(id, stop.clone());
        let (busy, this) = (self.busy.clone(), id.to_owned());
        let begin = move |_: &Path| {
            let held = busy.begin(&this, InstanceWork::TestJava);
            held.map_err(|in_the_way| in_the_way.is_in_the_way(&this))
        };
        let _held = store::on_the_disk(self.data.root(), begin).await?;
        self.launcher()?.test_java_options(id, &stop).await
    }

    /// Ends that test, when the player does not wait for it any more. It answers with the code `cancelled`.
    pub fn stop_java_test(&self) {
        self.test_java_next("", net::CancellationToken::new());
    }

    /// Ends that test and waits until its Java has ended, so that none outlives the launcher. It blocks for a moment.
    fn end_java_test(&self) {
        self.stop_java_test();
        let began = Instant::now();
        while self.is_testing_java() && began.elapsed() < PATIENCE_WITH_A_TEST {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn test_java_next(&self, id: &str, stop: net::CancellationToken) {
        let mut now = self
            .testing_java
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (_, before) = std::mem::replace(&mut *now, (id.to_owned(), stop));
        before.cancel();
    }

    fn is_java_test_of(&self, id: &str) -> bool {
        let now = self
            .testing_java
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        now.0 == id
    }

    /// What a slider for the memory goes by.
    pub fn memory(&self, of: &MemoryOf) -> Result<Memory> {
        let nothing = JavaSettings::default();
        let root = self.data.root();
        let presets = match of {
            MemoryOf::Instance(id) => preset::java_of(root, &instance::one(root, id)?.presets).0,
            MemoryOf::Launcher | MemoryOf::NewInstance => Vec::new(),
        };
        let everywhere = match of {
            MemoryOf::Launcher => nothing.clone(),
            MemoryOf::NewInstance | MemoryOf::Instance(_) => self.settings().settings.java,
        };
        let layers = Layers {
            instance: &nothing,
            presets: &presets,
            launcher: &everywhere,
            usual_memory_mb: java::usual_memory(self.memory_mb),
            java: None,
        };
        let inherited = java::resolve(&layers, &[]).memory_mb;
        Ok(Memory::new(self.memory_mb, inherited))
    }

    /// Saves one setting of the launcher.
    pub fn change_setting(&self, change: SettingChange) -> Result<()> {
        self.settings.change(change)
    }

    /// One instance, by its ID. It reads the file of this one only. When the file is of no use, the error says what
    /// [`Self::instances`] says of it.
    pub fn instance(&self, id: &str) -> Result<Instance> {
        instance::one(self.data.root(), id).map_err(|error| {
            // It is gone, and that is no fault.
            if error.code == ErrorCode::InvalidInput {
                return error;
            }
            let error = error.with_state(say("instance.left-alone"));
            let line = problem_of(id, &error);
            let mut known = self.unusable.lock().unwrap_or_else(PoisonError::into_inner);
            // The screen looks each time the player comes back to it, and the log needs it once.
            if known.insert(line.clone()) {
                self.log(LogLevel::Error, line);
            }
            error
        })
    }

    /// Every instance that has a folder now, the one played last first. It reads the folders each time it
    /// is asked.
    pub fn instances(&self) -> Result<Instances> {
        let mut found = instance::find(self.data.root())?;
        let first = self.settings.current().settings.first_sign_in;
        found.first = first.and_then(|first| first.instance);
        let line = |one: &UnusableInstance| problem_of(&one.id, &one.problem);
        let problems: HashSet<String> = found.unusable.iter().map(line).collect();
        let mut known = self.unusable.lock().unwrap_or_else(PoisonError::into_inner);
        // The window looks each time the player comes back to it, and the log needs a problem once.
        for problem in problems.difference(&known) {
            self.log(LogLevel::Error, problem.clone());
        }
        *known = problems;
        drop(known);
        Ok(found)
    }

    /// What the worlds of the instances are called. It opens a file of each world, so it is asked only when
    /// somebody searches.
    pub fn world_names(&self) -> Result<Vec<WorldNames>> {
        instance::world_names(self.data.root())
    }

    /// The worlds of an instance, the one played last first. It runs inside a tokio runtime.
    pub async fn worlds(&self, id: &str) -> Result<Vec<World>> {
        let id = id.to_owned();
        let releases = self.releases().await;
        let look = move |root: &Path| {
            let game = instance::one(root, &id)?.played().game;
            let client = install::place_of_the_client(root, &game);
            let opener = world::Opener {
                game: &game,
                data_version: client.and_then(|client| install::client::data_version(&client)),
                releases: &releases,
            };
            world::list(&instance::worlds_of(root, &id)?, &opener)
        };
        store::on_the_disk(self.data.root(), look).await
    }

    /// Shows the player the folder of a world.
    pub fn show_world_folder(&self, id: &str, folder: &str) -> Result<()> {
        let world = world::one(&instance::worlds_of(self.data.root(), id)?, folder)?;
        (self.show_folder)(&world).map_err(|error| {
            let detail = format!("{}: {error}", world.display());
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// The backups of the worlds of an instance, the newest first. It opens each of them.
    pub async fn world_backups(&self, id: &str) -> Result<Vec<WorldBackup>> {
        let id = id.to_owned();
        let look = move |root: &Path| Places::of(root, &id)?.backups();
        store::on_the_disk(self.data.root(), look).await
    }

    /// Makes a backup of a world, as a task.
    pub fn back_up_world(&self, id: &str, folder: &str) -> Result<Begun> {
        let world = self.world_of(id, folder)?;
        let folder = folder.to_owned();
        let of = (InstanceWork::BackUpWorld, folder.clone());
        self.with_the_world(id, of, world, move |places, most, progress| {
            places.back_up(&folder, most, progress)
        })
    }

    /// Makes a backup of a world and deletes the world then, as a task.
    pub fn delete_world(&self, id: &str, folder: &str) -> Result<Begun> {
        let world = self.world_of(id, folder)?;
        let folder = folder.to_owned();
        let of = (InstanceWork::DeleteWorld, folder.clone());
        self.with_the_world(id, of, world, move |places, most, progress| {
            places.delete(&folder, most, progress)
        })
    }

    /// Takes a world out of a backup, as a task.
    pub fn restore_world(&self, id: &str, file: &str, to: RestoreTo) -> Result<Begun> {
        let world = Places::of(self.data.root(), id)?.world_in(file)?;
        let file = file.to_owned();
        let of = (InstanceWork::RestoreWorld, file.clone());
        self.with_the_world(id, of, world, move |places, most, progress| {
            places.restore(&file, to, most, progress)
        })
    }

    /// The name of a world that is there.
    fn world_of(&self, id: &str, folder: &str) -> Result<String> {
        let world = world::one(&instance::worlds_of(self.data.root(), id)?, folder)?;
        Ok(world::name_of(&world, folder))
    }

    /// Something that is done to a world, as a task. The work is about its folder or about the file of a backup. `does`
    /// gets how many backups of the world the player wants to keep.
    fn with_the_world(
        &self,
        id: &str,
        (work, what): (InstanceWork, String),
        world: String,
        does: impl Fn(&Places, Option<u8>, &Progress) -> Result<Text> + Send + Sync + 'static,
    ) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let name = &instance.name;
        let title = match work {
            InstanceWork::BackUpWorld => {
                fill("backup.making", &[("name", name), ("world", &world)])
            }
            InstanceWork::RestoreWorld => {
                fill("backup.restoring", &[("name", name), ("world", &world)])
            }
            _ => fill("world.deleting", &[("name", name), ("world", &world)]),
        };
        let of = ForInstance {
            id: id.to_owned(),
            work,
            project: Some(what),
        };
        let (root, id, does) = (self.data.root().to_owned(), id.to_owned(), Arc::new(does));
        let settings = Arc::clone(&self.settings);
        self.tasks.start_for(of, title, move |step| {
            let (root, id, does) = (root.clone(), id.clone(), Arc::clone(&does));
            let settings = Arc::clone(&settings);
            async move {
                let done = move |root: &Path| {
                    let most = settings.current().settings.kept_backups;
                    let progress = Progress {
                        percent: &|percent| step.percent(percent),
                        stop: step.stop(),
                    };
                    does(&Places::of(root, &id)?, most, &progress)
                };
                store::on_the_disk(&root, done).await
            }
        })
    }

    /// Puts a backup into the recycle bin of the system.
    pub fn delete_world_backup(&self, id: &str, file: &str) -> Result<()> {
        let _held = self
            .busy
            .begin(id, InstanceWork::DeleteBackup)
            .map_err(|work| work.is_in_the_way(id))?;
        let file = Places::of(self.data.root(), id)?.place(file)?;
        (self.recycle)(&file).map_err(|error| {
            let detail = format!("{}: {error}", file.display());
            Error::new(ErrorCode::Storage, say("backup.not-deleted"), detail)
        })
    }

    /// Shows the player the folder with the backups of an instance.
    pub fn show_backups_folder(&self, id: &str) -> Result<()> {
        let folder = instance::backups_of(self.data.root(), id)?;
        (self.show_folder)(&folder).map_err(|error| {
            let detail = format!("{}: {error}", folder.display());
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// Makes a new instance, which is a folder of its own, and begins to fetch the game for it as a task.
    pub fn create_instance(&self, wanted: NewInstance) -> Result<Instance> {
        let made = instance::create(self.data.root(), wanted)?;
        // The instance is there, whatever comes of the download, and Play can begin it anew.
        if let Err(error) = self.install_for(&made) {
            self.log(LogLevel::Error, format!("install {:?}: {error}", made.id));
        }
        Ok(made)
    }

    /// Changes one setting of an instance.
    pub fn change_instance(&self, id: &str, change: InstanceChange) -> Result<Instance> {
        instance::change(self.data.root(), id, change)
    }

    /// The mods of an instance that would need a newer version of the loader than this one.
    pub fn loader_too_old(&self, id: &str, loader: &str) -> Result<Option<LoaderTooOld>> {
        instance::loader_too_old(self.data.root(), id, loader)
    }

    /// Checks the files of the game of an instance, as `verify_files` does.
    pub fn verify_instance(&self, id: &str) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let installer = Arc::new(self.installer()?);
        let played = instance.played();
        let title = fill("verify.title", &[("name", &instance.name)]);
        let id = id.to_owned();
        let work = InstanceWork::Verify;
        self.tasks.start_for(
            ForInstance {
                id,
                work,
                project: None,
            },
            title,
            move |step| {
                let (installer, played) = (Arc::clone(&installer), played.clone());
                async move { installer.verify(&played, &step).await }
            },
        )
    }

    /// Copies an instance under another name, as a task. The answer is the number of the task.
    pub fn duplicate_instance(&self, id: &str, wanted: InstanceCopy) -> Result<u32> {
        let name = instance::checked(&wanted.name)?;
        instance::one(self.data.root(), id)?;
        let (root, id) = (self.data.root().to_owned(), id.to_owned());
        let title = fill("duplicate.title", &[("name", &name)]);
        let (busy, changer) = (self.busy.clone(), Arc::clone(&self.changer));
        self.tasks.start(title, move |step| {
            let (root, id, wanted) = (root.clone(), id.clone(), wanted.clone());
            let changer = Arc::clone(&changer);
            let held = busy.begin(&id, InstanceWork::Copy);
            async move {
                let held = held.map_err(|in_the_way| in_the_way.is_in_the_way(&id))?;
                step.stage(say("duplicate.copying"));
                store::on_the_disk(&root, move |root| {
                    changer.let_finish();
                    let percent = |percent| step.percent(percent);
                    let done = instance::duplicate(root, &id, &wanted, percent, step.stop());
                    let done = done.map(|copied| {
                        step.made(copied.id);
                        copied.said
                    });
                    drop(held);
                    // The game may have ended meanwhile.
                    changer.settle_after_a_copy(&id);
                    done
                })
                .await
            }
        })
    }

    /// Puts an instance into the recycle bin of the system and ends what still runs for it. `typed` is the
    /// name of the instance as the player typed it, which has to be right when there are worlds in it.
    pub fn delete_instance(&self, id: &str, typed: &str) -> Result<()> {
        self.delete_within(LAST_PATIENCE, id, typed)
    }

    fn delete_within(&self, patience: Duration, id: &str, typed: &str) -> Result<()> {
        // From here on nothing begins for it.
        let held = self.busy.begin(id, InstanceWork::Delete).map_err(|work| {
            let mut error = work.is_in_the_way(id);
            match work {
                InstanceWork::Copy => error.message = say("delete.being-copied"),
                InstanceWork::Game => error.message = say("delete.running"),
                _ => {}
            }
            error
        })?;
        let folder = instance::to_delete(self.data.root(), id, typed)?;
        // What is cancelled may still write into the folder, which would come back with it.
        self.tasks.end_for(id);
        if self.is_java_test_of(id) {
            self.stop_java_test();
        }
        if !self.busy.is_at_rest(id, &held, patience) {
            let detail = format!("the work for {id:?} did not end in time");
            return Err(Error::new(
                ErrorCode::InstanceBusy,
                say("delete.not-at-rest"),
                detail,
            ));
        }
        instance::delete(&folder, &self.recycle)?;
        self.launches.forget(id);
        self.games.logs.forget(id);
        self.log(
            LogLevel::Info,
            format!("the instance {id:?} is in the recycle bin"),
        );
        Ok(())
    }

    /// The name of the folder that a new instance of this name would get now.
    pub fn instance_folder(&self, name: &str) -> String {
        instance::free_id(self.data.root(), name)
    }

    /// Plays an instance, as a task: checks what a launch needs, fetches what is missing and starts
    /// the game. Only a player who is signed in owns the game for certain.
    pub fn play(&self, id: &str, wish: LaunchWish) -> Result<Begun> {
        if !matches!(self.sign_in_state(), SignIn::SignedIn { .. }) {
            let detail = "Play without a sign-in";
            return Err(Error::new(
                ErrorCode::SignIn,
                say("play.signed-out"),
                detail,
            ));
        }
        self.play_signed_in(id, wish)
    }

    fn play_signed_in(&self, id: &str, wish: LaunchWish) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let launcher = Arc::new(self.launcher()?);
        let title = fill("launch.title", &[("name", &instance.name)]);
        let (id, work) = (id.to_owned(), InstanceWork::Launch);
        let this = ForInstance {
            id: id.clone(),
            work,
            project: None,
        };
        self.tasks.start_for(this, title, move |step| {
            let (launcher, id) = (Arc::clone(&launcher), id.clone());
            async move { launcher.launch(&id, wish, &step).await }
        })
    }

    /// The games that run now.
    pub fn running_games(&self) -> Vec<RunningGame> {
        self.games.list()
    }

    /// What the game of an instance has written, from the line with the number `after` on. It is cleaned of
    /// the token. Without a game that this launcher has started it is the file of the last one.
    pub fn game_log(&self, id: &str, after: u32) -> Result<GameLog> {
        let folder = instance::folder_of(self.data.root(), id)?;
        Ok(self.games.logs.read(id, &folder, after))
    }

    /// Shows the player the folder where the game of an instance keeps its logs.
    pub fn show_log_folder(&self, id: &str) -> Result<()> {
        let game = instance::game_of(self.data.root(), id)?;
        (self.show_folder)(&folder_of_the_logs(&game)).map_err(|error| {
            let detail = format!("the folder of the logs of {id:?}: {error}");
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// Says that the look for games of an earlier launcher is about to begin. Until the answer is dropped,
    /// whatever a player begins for an instance waits, because its game may run.
    pub fn is_to_look_for_games(&self) -> LookForGames {
        self.busy.look_for_games()
    }

    /// Shows the player the folder of an instance, also of one whose file is of no use.
    pub fn show_instance_folder(&self, id: &str) -> Result<()> {
        let folder = instance::folder_of(self.data.root(), id)?;
        (self.show_folder)(&folder).map_err(|error| {
            let detail = format!("the folder of {id:?}: {error}");
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// Shows the player the folder with the log of the launcher.
    pub fn show_launcher_log(&self) -> Result<()> {
        (self.show_folder)(&self.data.root().join(log::FOLDER)).map_err(|error| {
            let detail = format!("the folder of the launcher log: {error}");
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// Looks for games that an earlier launcher started and that still run. The app calls it once, as it
    /// starts. It reads every instance, and does what has waited for the end of a game.
    pub fn find_running_games(&self) -> Result<()> {
        let root = self.data.root();
        let folder = |one: Instance| {
            let folder = instance::folder_of(root, &one.id).ok()?;
            Some((one, folder))
        };
        let found = instance::find(root)?;
        for one in &found.unusable {
            if let Ok(folder) = instance::folder_of(root, &one.id) {
                self.games.tidy_after(&folder);
            }
        }
        let all = found.all.into_iter().filter_map(folder);
        self.games
            .find(&all.collect::<Vec<_>>(), self.tasks.runtime()?);
        Ok(())
    }

    /// Ends the game of an instance with every process that it started. It blocks for a moment.
    pub fn stop_game(&self, id: &str) -> Result<()> {
        self.games.stop(id)
    }

    /// The last launch of an instance since the launcher was started.
    pub fn launch_of(&self, id: &str) -> Option<Launch> {
        self.launches.of(id)
    }

    /// Fetches the game of an instance, unless that is going on already.
    fn install_for(&self, instance: &Instance) -> Result<()> {
        let installer = Arc::new(self.installer()?);
        let played = instance.played();
        let title = fill("install.title", &[("name", &instance.name)]);
        let instance = ForInstance {
            id: instance.id.clone(),
            work: InstanceWork::Install,
            project: None,
        };
        let begun = self.tasks.start_for(instance, title, move |step| {
            let (installer, played) = (Arc::clone(&installer), played.clone());
            async move { installer.install(&played, &step).await }
        });
        begun.map(|_| ())
    }

    /// Whether the player has to be asked before the launcher ends, because a task still runs. If so, the
    /// UI is told to ask.
    pub fn asks_before_the_end(&self) -> bool {
        let is_going = self.tasks.are_going();
        if is_going {
            self.send(Event::CloseAsked);
        }
        is_going
    }

    /// Whether a test of Java goes on. That is no task and nobody is asked about it, but the launcher ends it before it
    /// closes.
    pub fn is_testing_java(&self) -> bool {
        self.busy.goes_on_somewhere(InstanceWork::TestJava)
    }

    /// Cancels what still runs and waits until nothing half done is left of it. It blocks.
    pub fn end(&self) {
        self.tasks.end_all(LAST_PATIENCE);
        self.end_java_test();
    }

    /// Tells the listener what happened. It must not take long: it runs in the caller's thread.
    pub fn send(&self, event: Event) {
        self.out.send(event);
    }

    /// Adds a line to the launcher log: to its file, and to the events. Secrets and the name of the
    /// user are taken out before it goes anywhere.
    pub fn log(&self, level: LogLevel, text: impl Into<String>) {
        self.out.log(level, text.into());
    }

    /// The network. It is made when it is first asked for, keeps its unfinished downloads in the
    /// cache of the data folder, and writes into the launcher log when a try fails.
    pub fn net(&self) -> Result<&Net> {
        let net = self.net.get_or_init(|| {
            let out = Arc::clone(&self.out);
            Net::new(
                self.data.root().join(UNFINISHED_DOWNLOADS),
                self.net_settings.clone(),
                move |level, text| out.log(level, text),
            )
        });
        net.as_ref().map_err(Error::clone)
    }

    /// The long work of the launcher: what runs, what failed and what has finished.
    pub fn tasks(&self) -> &Tasks {
        &self.tasks
    }

    /// How far the sign-in of the player is. Every change is an event as well.
    pub fn sign_in_state(&self) -> SignIn {
        self.auth.state()
    }

    /// Opens Microsoft's page in the player's browser and waits for them in the background.
    pub fn start_sign_in(&self) -> Result<()> {
        self.start(Way::Browser)
    }

    /// Asks Microsoft for a code that the player can type on another device, and waits until it was
    /// used. It takes the place of a sign-in in the browser that is going on.
    pub fn start_sign_in_with_code(&self) -> Result<()> {
        self.start(Way::Code)
    }

    fn start(&self, way: Way) -> Result<()> {
        let runtime = self.tasks.runtime()?;
        let first_start = self.first_start()?;
        if let Some(ending) = self.auth.start(way, self.net()?, runtime) {
            runtime.spawn(async move {
                let _ = ending.await;
                first_start.get_ready().await;
            });
        }
        Ok(())
    }

    fn first_start(&self) -> Result<FirstStart> {
        Ok(FirstStart {
            root: self.data.root().to_owned(),
            auth: Arc::clone(&self.auth),
            settings: Arc::clone(&self.settings),
            meta: self.meta.clone(),
            net: self.net()?.clone(),
            out: Arc::clone(&self.out),
        })
    }

    /// Renews the session of a player who is signed in from before, in the background and without a
    /// question. The app calls it once at its start.
    pub fn renew_sign_in(&self) -> Result<()> {
        if self.auth.has_a_player() {
            let runtime = self.tasks.runtime()?;
            self.auth.renew(self.net()?, runtime);
            // The last time there may have been no way to ask for the latest version.
            runtime.spawn(self.first_start()?.get_ready());
        }
        Ok(())
    }

    /// The player and the token for a game that is about to start, with a session that lasts for an
    /// evening where that is possible.
    #[cfg(test)]
    pub(crate) async fn sign_in_for_a_game(&self) -> Result<auth::ForAGame> {
        self.auth.for_a_game(self.net()?).await
    }

    /// Opens that page once more while the launcher waits.
    pub fn open_sign_in_page(&self) -> Result<()> {
        self.auth.open_page_again()
    }

    /// Stops waiting.
    pub fn cancel_sign_in(&self) {
        self.auth.cancel();
    }

    /// Signs the player out and deletes what was kept of the sign-in. After an error they are still
    /// signed in.
    pub fn sign_out(&self) -> Result<()> {
        self.auth.sign_out()
    }

    /// Opens a page about the launcher in the player's browser. This can take a moment.
    pub fn open_page(&self, page: Page) -> Result<()> {
        self.browser.open(page.address())
    }

    /// Asks the services anew for the name, the skin and the licence of the player, and renews the session on the
    /// way. What came of it is in the state as well. It runs inside a tokio runtime.
    pub async fn refresh_profile(&self) -> Result<()> {
        self.auth.refresh(self.net()?).await
    }

    /// The ID of the player who is signed in, for a server that asks for it. It waits while the sign-in is
    /// written down.
    pub fn player_id(&self) -> Option<String> {
        self.auth.player_id()
    }

    /// Every version of the game that Mojang publishes. Without an answer of Mojang it is the list from
    /// before, which says so. It runs inside a tokio runtime.
    pub async fn game_versions(&self) -> Result<GameVersions> {
        let file = self.data.root().join(versions::FILE);
        versions::list(&self.meta, self.net()?, file, &self.out).await
    }

    /// What one version of the game is made of, as Mojang describes it, with all that a description of a
    /// mod loader inherits. It comes from the shared store, and Mojang is asked for what is not there.
    /// It runs inside a tokio runtime.
    pub async fn describe_version(&self, id: &str) -> Result<Described> {
        self.installer()?.describe(id).await
    }

    /// The versions of Fabric's loader for a version of the game, or that Fabric does not support it, which
    /// is no error. Without an answer of Fabric it is what Fabric said before. It runs inside a tokio
    /// runtime.
    pub async fn fabric_versions(&self, game: &str) -> Result<FabricVersions> {
        fabric::versions(game, &self.sources()?).await
    }

    /// Makes a Vanilla instance one of Fabric, with the loader that Fabric recommends. One that has a loader keeps
    /// it. It runs inside a tokio runtime.
    pub async fn add_fabric(&self, id: &str) -> Result<Instance> {
        let instance = instance::one(self.data.root(), id)?;
        if instance.loader.is_some() {
            return Ok(instance);
        }
        let loader = fabric::usual(&instance.game.version, &self.sources()?).await?;
        self.change_instance(id, InstanceChange::Loader(Some(loader)))
    }

    /// The launch profile of Fabric for a version of the game and one of the loader: what Fabric lays over
    /// Mojang's description. Fabric is asked for it once. It runs inside a tokio runtime.
    pub async fn fabric_profile(&self, game: &str, loader: &str) -> Result<Description> {
        fabric::profile(game, loader, &self.sources()?).await
    }

    /// Where mods, packs and shaders are found.
    pub fn content(&self, source: SourceId) -> Result<Arc<dyn Source>> {
        let net = self.net()?;
        match source {
            SourceId::Modrinth => {
                let modrinth = self.modrinth.get_or_init(|| {
                    let (services, out) = (self.content.clone(), Arc::clone(&self.out));
                    Arc::new(Modrinth::new(services, net.clone(), out))
                });
                Ok(Arc::clone(modrinth) as Arc<dyn Source>)
            }
        }
    }

    /// A page of the mods that an instance can have, or those for every version of the game, for a preset. It runs
    /// inside a tokio runtime.
    pub async fn find_mods(&self, id: Option<&str>, wanted: ModSearch) -> Result<FoundMods> {
        let Some(id) = id else {
            let source = self.content(SourceId::Modrinth)?;
            return mods::find_any(source, LoaderKind::Fabric, wanted).await;
        };
        let instance = instance::one(self.data.root(), id)?;
        mods::find(
            self.content(SourceId::Modrinth)?,
            &instance.played(),
            wanted,
        )
        .await
    }

    /// The names of these mods at Modrinth, in the same order, and nothing for one that is gone. It runs inside a
    /// tokio runtime.
    pub async fn mod_names(&self, projects: Vec<String>) -> Result<Vec<Option<String>>> {
        let source = self.content(SourceId::Modrinth)?;
        let known = source.projects_of(&projects).await?;
        let name = |id: &String| known.get(id).map(|one| on_one_line(&one.name));
        Ok(projects.iter().map(name).collect())
    }

    /// The presets, in the order of their names.
    pub fn presets(&self) -> Result<PresetsSeen> {
        preset::find(self.data.root()).map(PresetsSeen::from)
    }

    /// A new preset with nothing in it.
    pub fn create_preset(&self, name: &str) -> Result<PresetSeen> {
        preset::begin(self.data.root(), name, Vec::new()).map(PresetSeen::from)
    }

    /// A copy of a preset, under another name.
    pub fn duplicate_preset(&self, id: &str, name: &str) -> Result<PresetSeen> {
        preset::duplicate(self.data.root(), id, name).map(PresetSeen::from)
    }

    /// Changes one thing about a preset.
    pub fn change_preset(&self, id: &str, change: PresetChange) -> Result<PresetSeen> {
        preset::change_one(self.data.root(), id, change).map(PresetSeen::from)
    }

    /// Puts a preset into the recycle bin of the system. Instances keep the mods that they have from it, and
    /// follow its Java settings no longer.
    pub fn delete_preset(&self, id: &str) -> Result<()> {
        preset::delete(self.data.root(), id, &self.recycle)
    }

    /// Adds a mod or a pack of Modrinth to a preset. It runs inside a tokio runtime.
    pub async fn add_to_preset(&self, id: &str, project: &str, kind: Kind) -> Result<PresetSeen> {
        let mut entries = vec![Entry {
            kind,
            ..Entry::new(SourceId::Modrinth, project)
        }];
        self.name_the_pages(&mut entries).await?;
        let id = id.to_owned();
        let work = move |root: &Path| {
            let entry = entries.remove(0);
            preset::add(root, &id, entry)
        };
        let saved = store::on_the_disk(self.data.root(), work).await?;
        Ok(saved.into())
    }

    /// What a preset gives in a new instance of this version of the game, before anything is fetched. It runs
    /// inside a tokio runtime.
    pub async fn plan_preset_on(&self, id: &str, game: &str) -> Result<PresetPlan> {
        let preset = self.preset(id).await?;
        Ok(self.plan_new(id, &preset, game).await?.mods)
    }

    async fn preset(&self, id: &str) -> Result<Preset> {
        let id = id.to_owned();
        store::on_the_disk(self.data.root(), move |root| preset::one(root, &id)).await
    }

    async fn plan_new(&self, id: &str, preset: &Preset, game: &str) -> Result<Whole> {
        let fits = Fits {
            kind: Kind::Mod,
            game: Some(game.to_owned()),
            loader: Some(preset.loader),
        };
        let source = self.content(SourceId::Modrinth)?;
        let games = self.games().await;
        let has_loader = preset.has_mods() || self.loader_for(preset, game).await?.is_some();
        let iris = match has_loader {
            true => IrisHere::Missing,
            false => IrisHere::NoLoader,
        };
        let here = (Here::default(), &PacksHere::default(), iris);
        let plan = preset::apply::whole(&source, &fits, (id, preset), here, &games).await?;
        Ok(plan.0)
    }

    /// The mod loader that an instance without one gets for a preset. Shader packs come also where there is none.
    async fn loader_for(&self, preset: &Preset, game: &str) -> Result<Option<Loader>> {
        if preset.has_mods() {
            return fabric::usual(game, &self.sources()?).await.map(Some);
        }
        match preset.packs(PackKind::Shader).next() {
            Some(_) => fabric::usual_if_any(game, &self.sources()?).await,
            None => Ok(None),
        }
    }

    /// The same, in the words that the player sees before there is an instance. It runs inside a tokio runtime.
    pub async fn plan_new_instance(&self, preset: &str, game: &str) -> Result<PresetPlanSeen> {
        let id = preset;
        let preset = self.preset(id).await?;
        let plan = self.plan_new(id, &preset, game).await?;
        let links = Some(preset.followed(id, &JavaSettings::default(), Vec::new()));
        Ok(PresetPlanSeen::of(plan, game.to_owned(), links, None, &[]))
    }

    /// For which versions of the player's instances a preset is ready. `asks` is whether Modrinth is asked about what is
    /// old or not known; without that the answer comes at once, with what was known before. It runs inside a tokio
    /// runtime.
    pub async fn preset_games(&self, id: &str, asks: bool) -> Result<PresetGames> {
        // Whoever comes while another one asks ends that, and finds the answers that have come. Who came last is settled
        // before anything is waited for, because the waiting can let an older one pass.
        let looks = &self.matrix_looks;
        let mine = match asks {
            true => looks.fetch_add(1, Ordering::Relaxed) + 1,
            false => 0,
        };
        let id = id.to_owned();
        let read = store::on_the_disk(self.data.root(), move |root| {
            Ok((preset::one(root, &id)?, instance::find(root)?))
        });
        let (preset, instances) = read.await?;
        let order = self.games().await;
        let supported = fabric::games(&self.sources()?, asks).await;
        // An instance that has the loader shows that there is one.
        let with_loader = instances.all.iter().filter(|one| one.loader.is_some());
        let with_loader: HashSet<String> =
            with_loader.map(|one| one.game.version.clone()).collect();
        let games = instances.all.into_iter().map(|one| one.game.version);
        let games = columns(games, &order).into_iter().map(|id| Column {
            has_loader: with_loader.contains(&id)
                || supported.as_ref().is_none_or(|all| all.contains(&id)),
            id,
        });
        let games = games.collect();

        let turn = match asks {
            true => Some(self.matrix_turn.lock().await),
            false => None,
        };
        let look = Look {
            is_wanted: &|| looks.load(Ordering::Relaxed) == mine,
            root: self.data.root(),
            source: turn
                .as_ref()
                .map(|_| self.content(SourceId::Modrinth))
                .transpose()?,
            out: &self.out,
        };
        Ok(look.at(&preset, games).await)
    }

    /// The versions of the game that the launcher knows, the newest first. Mojang is not asked, so nobody waits for it. A
    /// plan is as good without them: it only does not say for which one a missing mod has a build.
    async fn games(&self) -> Vec<String> {
        versions::known(self.data.root().join(versions::FILE), &self.out).await
    }

    /// When the versions of the game came out that the launcher knows. Mojang is not asked.
    async fn releases(&self) -> Releases {
        versions::releases(self.data.root().join(versions::FILE), &self.out).await
    }

    /// What a preset gives in an instance, before anything is done. The player does without the `skipped` entries,
    /// which are projects. It runs inside a tokio runtime.
    pub async fn plan_preset(
        &self,
        id: &str,
        preset: &str,
        skipped: Vec<String>,
    ) -> Result<PresetPlanSeen> {
        let wish = self.wish(id, preset, skipped).await?;
        preset::apply::plan_for(&self.applier()?, &wish).await
    }

    /// Applies a preset to an instance, as a task. `token` is that of the plan which the player has seen, and nothing
    /// else is done. It runs inside a tokio runtime.
    pub async fn apply_preset(
        &self,
        id: &str,
        preset: &str,
        skipped: Vec<String>,
        token: &str,
    ) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let called = preset::one(self.data.root(), preset)?.name;
        let (applier, wish) = (self.applier()?, self.wish(id, preset, skipped).await?);
        let title = fill(
            "preset.applying",
            &[("name", &instance.name), ("preset", &called)],
        );
        let of = ForInstance {
            id: id.to_owned(),
            work: InstanceWork::Apply,
            project: None,
        };
        let token = token.to_owned();
        self.tasks.start_for(of, title, move |step| {
            let (applier, wish, token) = (applier.clone(), wish.clone(), token.clone());
            async move { preset::apply::apply(&applier, &wish, &token, &step).await }
        })
    }

    async fn wish(&self, id: &str, preset: &str, skipped: Vec<String>) -> Result<Wish> {
        let instance = instance::one(self.data.root(), id)?;
        let loader = match instance.loader {
            None => {
                let preset = self.preset(preset).await?;
                self.loader_for(&preset, &instance.game.version).await?
            }
            Some(_) => None,
        };
        Ok(Wish {
            loader,
            instance: id.to_owned(),
            preset: preset.to_owned(),
            skipped: skipped.into_iter().collect(),
            games: Arc::new(self.games().await),
        })
    }

    /// What of the mods and packs of an instance goes into a preset, and what does not. It asks nobody. It runs inside a
    /// tokio runtime.
    pub async fn mods_for_preset(&self, id: &str) -> Result<Portable> {
        let mut told = self.adder()?.portable(id).await?.1;
        for kind in [PackKind::Resource, PackKind::Shader] {
            let (_, packs) = self.packer(kind)?.portable(id).await?;
            if [&packs.known, &packs.local, &packs.off]
                .iter()
                .any(|names| !names.is_empty())
            {
                told.packs.push(packs);
            }
        }
        Ok(told)
    }

    /// Saves the mods that the player chose for an instance, its packs from Modrinth, or both as a new preset.
    /// It runs inside a tokio runtime.
    pub async fn save_as_preset(&self, id: &str, name: &str, of: PresetOf) -> Result<PresetSeen> {
        let mut chosen = Vec::new();
        if of != PresetOf::Packs {
            chosen = self.adder()?.portable(id).await?.0;
        }
        if of != PresetOf::Mods {
            for kind in [PackKind::Resource, PackKind::Shader] {
                chosen.extend(self.packer(kind)?.portable(id).await?.0);
            }
        }
        // Nobody waits for Modrinth when the preset cannot be saved.
        preset::can_begin(name, chosen.len())?;
        let mut entries: Vec<_> = chosen.into_iter().map(Entry::from).collect();
        if entries.is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                say("preset.nothing"),
                id,
            ));
        }
        self.name_the_pages(&mut entries).await?;
        let name = name.to_owned();
        let work = move |root: &Path| preset::begin(root, &name, entries);
        let saved = store::on_the_disk(self.data.root(), work).await?;
        Ok(saved.into())
    }

    /// Gives new entries the names of their pages. They are for a person who reads the file, so nobody waits long
    /// for them, and without an answer an entry stays as it is.
    async fn name_the_pages(&self, entries: &mut [Entry]) -> Result<()> {
        let source = self.content(SourceId::Modrinth)?;
        let projects: Vec<String> = entries.iter().map(|one| one.project.clone()).collect();
        let mut known = source.told_about(&projects);
        let new = projects.into_iter().filter(|id| !known.contains_key(id));
        let new: Vec<String> = new.collect();
        if !new.is_empty()
            && let Ok(Ok(told)) = timeout(PATIENCE_FOR_PAGES, source.projects_of(&new)).await
        {
            known.extend(told);
        }
        for entry in entries {
            entry.slug = known.remove(&entry.project).map(|one| one.slug);
        }
        Ok(())
    }

    /// Shows the player the folder with the presets.
    pub fn show_presets_folder(&self) -> Result<()> {
        let folder = self.data.root().join(preset::FOLDER);
        (self.show_folder)(&folder).map_err(|error| {
            let detail = format!("the folder of the presets: {error}");
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// What comes into an instance with a mod, before anything is fetched. It runs inside a tokio runtime.
    pub async fn plan_mod(&self, id: &str, project: &str) -> Result<ModPlan> {
        self.adder()?.plan(id, project).await
    }

    /// Adds a mod to an instance with all that it needs, as a task. `despite` says that the player has read the
    /// problems of the plan. It runs inside a tokio runtime.
    pub async fn add_mod(&self, id: &str, project: &str, despite: bool) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let adder = self.adder()?;
        let name = adder.name_of(project).await?;
        let title = fill("mods.title", &[("name", &instance.name), ("mod", &name)]);
        let (id, project) = (id.to_owned(), project.to_owned());
        let of = ForInstance {
            id: id.clone(),
            work: InstanceWork::Mods,
            project: Some(project.clone()),
        };
        self.tasks.start_for(of, title, move |step| {
            let (adder, id, project) = (adder.clone(), id.clone(), project.clone());
            async move {
                adder
                    .add(&id, &project, Terms::default(), despite, &step)
                    .await
            }
        })
    }

    /// Whether the mod Iris is loaded at the next start of an instance, which its shader packs need. It asks nobody.
    /// It runs inside a tokio runtime.
    pub async fn has_iris(&self, id: &str) -> Result<bool> {
        iris::is_there(&self.adder()?, id).await
    }

    /// What an instance lacks for its shader packs, before anything is done. It runs inside a tokio runtime.
    pub async fn plan_iris(&self, id: &str) -> Result<IrisPlan> {
        iris::plan(&self.adder()?, id, self.for_iris(id).await?).await
    }

    /// Adds Iris with all that it needs to an instance, and Fabric when it has no mod loader, as a task. `despite`
    /// says that the player has read the problems of the plan. It runs inside a tokio runtime.
    pub async fn add_iris(&self, id: &str, despite: bool) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let loader = self.for_iris(id).await?;
        let adder = self.adder()?;
        let title = fill(
            "mods.title",
            &[("name", &instance.name), ("mod", iris::NAME)],
        );
        let of = ForInstance {
            id: id.to_owned(),
            work: InstanceWork::Mods,
            project: Some(iris::PROJECT.to_owned()),
        };
        let id = id.to_owned();
        self.tasks.start_for(of, title, move |step| {
            let (adder, id, loader) = (adder.clone(), id.clone(), loader.clone());
            async move { iris::add(&adder, &id, loader, despite, &step).await }
        })
    }

    async fn for_iris(&self, id: &str) -> Result<ForIris> {
        let instance = instance::one(self.data.root(), id)?;
        if instance.loader.is_some() {
            return Ok(ForIris::Has);
        }
        let usual = fabric::usual_if_any(&instance.game.version, &self.sources()?).await?;
        Ok(usual.map_or(ForIris::None, ForIris::Gets))
    }

    /// The projects of the mods that are in an instance, on or off. It runs inside a tokio runtime.
    pub async fn mods_there(&self, id: &str) -> Result<Vec<String>> {
        self.adder()?.there(id).await
    }

    /// The icons that the launcher has of these, in the same order. It asks nobody. It runs inside a tokio runtime.
    pub async fn icons(&self, of: Vec<IconOf>) -> Vec<Icon> {
        icons::kept(self.data.root(), of).await
    }

    /// Fetches the icons of these projects and keeps them. It gives what each has then, in the same order, also
    /// when none could be fetched. It runs inside a tokio runtime.
    pub async fn fetch_icons(&self, projects: Vec<String>) -> Result<Vec<Option<String>>> {
        let source = self.content(SourceId::Modrinth)?;
        let (net, out) = (self.net()?.clone(), Arc::clone(&self.out));
        let icons = Icons::new(self.data.root(), net, out, self.content.patience);
        Ok(icons.fetch(source.as_ref(), projects).await)
    }

    /// The mods in the folder of an instance, and what the last update has changed. It asks nobody. It runs
    /// inside a tokio runtime.
    pub async fn instance_mods(&self, id: &str) -> Result<InstanceMods> {
        self.adder()?.mods(id).await
    }

    /// What about the mods of an instance does not fit. A launch asks the same. `with_projects` asks Modrinth as
    /// well which mods can be installed against it. It runs inside a tokio runtime.
    pub async fn mod_findings(&self, id: &str, with_projects: bool) -> Result<Vec<ModFinding>> {
        self.adder()?.findings(id, with_projects).await
    }

    /// Which mods of an instance have a newer build for its version of the game and its loader. `anew` asks also
    /// when the last answer is only minutes old. It runs inside a tokio runtime.
    pub async fn mod_updates(&self, id: &str, anew: bool) -> Result<ModUpdates> {
        self.adder()?.updates(id, anew).await
    }

    /// Opens the page of a mod in the player's browser. This can take a moment.
    pub fn open_mod_page(&self, project: &str) -> Result<()> {
        let page = page_of(project);
        let page =
            page.ok_or_else(|| Error::new(ErrorCode::InvalidInput, say("mods.gone"), project))?;
        self.browser.open(&page)
    }

    /// Shows the player the folder with the mods of an instance.
    pub fn show_mods_folder(&self, id: &str) -> Result<()> {
        self.show_content(id, instance::mods_of)
    }

    /// Shows a folder of an instance that the game or a loader reads.
    fn show_content(
        &self,
        id: &str,
        of: impl FnOnce(&Path, &str) -> Result<PathBuf>,
    ) -> Result<()> {
        // An instance that is gone does not come back.
        instance::game_of(self.data.root(), id)?;
        let folder = &of(self.data.root(), id)?;
        // Without anything in it the instance may not have it yet.
        let shown = std::fs::create_dir_all(folder).and_then(|()| (self.show_folder)(folder));
        shown.map_err(|error| {
            let detail = format!("{}: {error}", folder.display());
            Error::new(ErrorCode::Unavailable, say("log.folder-not-shown"), detail)
        })
    }

    /// The packs of a kind in the folder of an instance, those that are on first and in their order. It runs inside a
    /// tokio runtime.
    pub async fn instance_packs(&self, id: &str, kind: PackKind) -> Result<Vec<InstancePack>> {
        let id = id.to_owned();
        let all = self.releases().await;
        let look = move |root: &Path| packs::of_instance(root, &id, kind, &all);
        store::on_the_disk(self.data.root(), look).await
    }

    /// Adds files of the player to the packs of an instance, as a task. Those that are no packs of this kind are left
    /// out, and the answer says why. It runs inside a tokio runtime.
    pub async fn add_packs(
        &self,
        id: &str,
        kind: PackKind,
        files: Vec<PathBuf>,
    ) -> Result<AddedPacks> {
        let instance = instance::one(self.data.root(), id)?;
        let sort_out = move |_: &Path| Ok(add_packs::sort_out(files, kind));
        let (packs, refused) = store::on_the_disk(self.data.root(), sort_out).await?;
        let begun = match packs.is_empty() {
            true => None,
            false => Some(self.copy_packs(&instance, kind, packs)?),
        };
        Ok(AddedPacks { begun, refused })
    }

    /// The packs of another instance, `from`, that this one can get, compared with its version of the game and with the
    /// packs that it has. It runs inside a tokio runtime.
    pub async fn packs_of_another(
        &self,
        id: &str,
        kind: PackKind,
        from: &str,
    ) -> Result<PacksElsewhere> {
        let (this, other) = (id.to_owned(), from.to_owned());
        let all = self.releases().await;
        let look = move |root: &Path| {
            let packs = copy::of_another(root, &this, kind, &other, &all)?;
            Ok((packs, all))
        };
        let (mut packs, all) = store::on_the_disk(self.data.root(), look).await?;
        if !packs.is_empty() {
            self.packer(kind)?.compare(id, from, &mut packs, &all).await;
        }
        let (this, other) = (id.to_owned(), from.to_owned());
        let hashes = Arc::clone(&self.pack_hashes);
        let look = move |root: &Path| {
            let there = copy::there_already(root, &this, kind, &other, &packs, &hashes)?;
            Ok(PacksElsewhere { packs, there })
        };
        store::on_the_disk(self.data.root(), look).await
    }

    /// Copies packs of the instance `from` into this one, by the names of their files, as a task. Those that cannot be
    /// added are left out, and the answer says why. It runs inside a tokio runtime.
    pub async fn copy_packs_of(
        &self,
        id: &str,
        kind: PackKind,
        from: &str,
        files: Vec<String>,
    ) -> Result<AddedPacks> {
        let instance = instance::one(self.data.root(), id)?;
        let other = from.to_owned();
        let sort_out = move |root: &Path| {
            let paths = copy::paths_of(root, &other, kind, &files)?;
            Ok(add_packs::sort_out(paths, kind))
        };
        let (packs, refused) = store::on_the_disk(self.data.root(), sort_out).await?;
        let begun = match packs.is_empty() {
            true => None,
            false => Some(self.copy_packs(&instance, kind, packs)?),
        };
        Ok(AddedPacks { begun, refused })
    }

    fn copy_packs(
        &self,
        instance: &Instance,
        kind: PackKind,
        packs: Vec<PathBuf>,
    ) -> Result<Begun> {
        let title = kind.pick(
            fill("packs.adding", &[("name", &instance.name)]),
            fill("shaders.adding", &[("name", &instance.name)]),
        );
        let (root, id) = (self.data.root().to_owned(), instance.id.clone());
        let of = ForInstance {
            id: id.clone(),
            work: kind.adding(),
            project: None,
        };
        let changer = Arc::clone(&self.changer);
        self.tasks.start_for(of, title, move |step| {
            let (root, id, packs) = (root.clone(), id.clone(), packs.clone());
            let changer = Arc::clone(&changer);
            async move {
                step.stage(say("packs.copying"));
                store::on_the_disk(&root, move |root| {
                    let percent = |percent| step.percent(percent);
                    let copied = add_packs::add(root, &id, kind, &packs, percent, step.stop())?;
                    Ok(changer.turn_on_new(&id, kind, &copied.files, copied.said))
                })
                .await
            }
        })
    }

    /// A page of the packs of a kind that an instance can have, or those for every version of the game, for a preset. It
    /// runs inside a tokio runtime.
    pub async fn find_packs(
        &self,
        id: Option<&str>,
        kind: PackKind,
        wanted: PackSearch,
    ) -> Result<FoundPacks> {
        let instance = id
            .map(|id| instance::one(self.data.root(), id))
            .transpose()?;
        let game = instance.map(|one| one.played().game);
        let all = self.releases().await;
        let source = self.content(SourceId::Modrinth)?;
        find_packs::find(source, game.as_deref(), kind, wanted, &all).await
    }

    /// The projects of the packs that are in an instance. It runs inside a tokio runtime.
    pub async fn packs_there(&self, id: &str, kind: PackKind) -> Result<Vec<String>> {
        self.packer(kind)?.there(id).await
    }

    /// Which packs of an instance have a newer build for its version of the game. `anew` asks also when the
    /// last answer is only minutes old. It runs inside a tokio runtime.
    pub async fn pack_updates(&self, id: &str, kind: PackKind, anew: bool) -> Result<PackUpdates> {
        self.packer(kind)?.updates(id, anew).await
    }

    /// Adds a pack of a project to an instance, as a task. It runs inside a tokio runtime.
    pub async fn install_pack(&self, id: &str, kind: PackKind, project: &str) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let packer = self.packer(kind)?;
        let name = packer.name_of(project).await?;
        let title = fill("mods.title", &[("name", &instance.name), ("mod", &name)]);
        let (id, project) = (id.to_owned(), project.to_owned());
        let of = ForInstance {
            id: id.clone(),
            work: kind.adding(),
            project: Some(project.clone()),
        };
        self.tasks.start_for(of, title, move |step| {
            let (packer, id) = (packer.clone(), id.clone());
            let (project, name) = (project.clone(), name.clone());
            async move { packer.add(&id, &project, &name, &step).await }
        })
    }

    /// Updates a pack of an instance, or all of a kind, as a task.
    pub fn update_packs(&self, id: &str, kind: PackKind, project: Option<&str>) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let packer = self.packer(kind)?;
        let title = kind.pick(
            fill("packs.updating", &[("name", &instance.name)]),
            fill("shaders.updating", &[("name", &instance.name)]),
        );
        let (id, project) = (id.to_owned(), project.map(String::from));
        let of = ForInstance {
            id: id.clone(),
            work: kind.updating(),
            project: project.clone(),
        };
        self.tasks.start_for(of, title, move |step| {
            let (packer, id, project) = (packer.clone(), id.clone(), project.clone());
            async move { packer.update(&id, project.as_deref(), &step).await }
        })
    }

    fn packer(&self, kind: PackKind) -> Result<Packer> {
        Ok(Packer {
            kind,
            source: self.content(SourceId::Modrinth)?,
            net: self.net()?.clone(),
            root: self.data.root().to_owned(),
            out: Arc::clone(&self.out),
            turn: Arc::clone(&self.packs_turn),
            hashes: Arc::clone(&self.pack_hashes),
            changer: Arc::clone(&self.changer),
        })
    }

    /// Turns a resource pack of an instance on or off, or removes a pack of any kind, by the name of its file. While the
    /// game of the instance runs, that waits until it has ended. It runs inside a tokio runtime.
    pub async fn change_pack(
        &self,
        id: &str,
        kind: PackKind,
        file: &str,
        change: ModChange,
    ) -> Result<()> {
        let (changer, id, file) = (Arc::clone(&self.changer), id.to_owned(), file.to_owned());
        let work = move |_: &Path| changer.change_pack(&id, kind, &file, change);
        store::on_the_disk(self.data.root(), work).await
    }

    /// Lets a resource pack change places with the one that wins over it, or with the one that it wins over. It runs
    /// inside a tokio runtime.
    pub async fn move_pack(&self, id: &str, file: &str, is_up: bool) -> Result<()> {
        let (changer, id, file) = (Arc::clone(&self.changer), id.to_owned(), file.to_owned());
        let work = move |_: &Path| changer.move_pack(&id, &file, is_up);
        store::on_the_disk(self.data.root(), work).await
    }

    /// Shows the player the folder with the packs of a kind of an instance.
    pub fn show_packs_folder(&self, id: &str, kind: PackKind) -> Result<()> {
        self.show_content(id, |root, id| instance::packs_of(root, id, kind))
    }

    /// Turns mods of an instance on or off, or removes them, by the names of their files. While the game of the
    /// instance runs, that waits until it has ended. It runs inside a tokio runtime.
    pub async fn change_mods(&self, id: &str, files: Vec<String>, change: ModChange) -> Result<()> {
        let (changer, id) = (Arc::clone(&self.changer), id.to_owned());
        let work = move |_: &Path| changer.change(&id, &files, change);
        store::on_the_disk(self.data.root(), work).await
    }

    /// What the player decides about when they remove a mod: the libraries that nothing needs without it. It
    /// runs inside a tokio runtime.
    pub async fn mod_removal(&self, id: &str, file: &str) -> Result<ModRemoval> {
        self.adder()?.removal(id, file).await
    }

    /// Updates a mod of an instance with what it needs, or all of its mods, as a task.
    pub fn update_mods(&self, id: &str, project: Option<&str>) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let adder = self.adder()?;
        let title = fill("mods.updating", &[("name", &instance.name)]);
        let (id, project) = (id.to_owned(), project.map(str::to_owned));
        let of = ForInstance {
            id: id.clone(),
            work: InstanceWork::Update,
            project: project.clone(),
        };
        self.tasks.start_for(of, title, move |step| {
            let (adder, id, project) = (adder.clone(), id.clone(), project.clone());
            async move { adder.update(&id, project.as_deref(), &step).await }
        })
    }

    /// The versions of a mod that fit an instance which has it. It runs inside a tokio runtime.
    pub async fn mod_versions(&self, id: &str, project: &str) -> Result<Vec<ModVersion>> {
        self.adder()?.versions(id, project).await
    }

    /// Why a version of a mod may not work in an instance. It fetches the files to see what they say, and runs inside
    /// a tokio runtime. It ends the look before it, because the player looks at one version at a time.
    pub async fn version_doubts(
        &self,
        id: &str,
        project: &str,
        build: &str,
    ) -> Result<VersionDoubts> {
        let cancel = net::CancellationToken::new();
        self.doubt_next(cancel.clone());
        self.adder()?.doubts(id, project, build, &cancel).await
    }

    /// Ends that look, when the player does not wait for it any more.
    pub fn stop_version_doubts(&self) {
        self.doubt_next(net::CancellationToken::new());
    }

    fn doubt_next(&self, cancel: net::CancellationToken) {
        let mut now = self.doubting.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *now, cancel).cancel();
    }

    /// Puts another version of a mod into an instance, as a task. The mod stays on it. `despite` says that the player
    /// has read the doubts.
    pub fn choose_version(
        &self,
        id: &str,
        project: &str,
        build: &str,
        despite: bool,
    ) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let adder = self.adder()?;
        let title = fill("mods.choosing", &[("name", &instance.name)]);
        let (id, project, build) = (id.to_owned(), project.to_owned(), build.to_owned());
        let of = ForInstance {
            id: id.clone(),
            work: InstanceWork::Update,
            project: Some(project.clone()),
        };
        self.tasks.start_for(of, title, move |step| {
            let adder = adder.clone();
            let (id, project, build) = (id.clone(), project.clone(), build.clone());
            async move { adder.choose(&id, &project, &build, despite, &step).await }
        })
    }

    /// Lets a mod be updated again whose version the player had chosen. It runs inside a tokio runtime.
    pub async fn let_mod_update(&self, id: &str, project: &str) -> Result<()> {
        let (changer, id, project) = (Arc::clone(&self.changer), id.to_owned(), project.to_owned());
        let work = move |_: &Path| changer.let_update(&id, &project);
        store::on_the_disk(self.data.root(), work).await
    }

    /// Puts the mods of an instance back to what they were before the last update, as a task.
    pub fn undo_update(&self, id: &str) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let adder = self.adder()?;
        let title = fill("mods.going-back", &[("name", &instance.name)]);
        let id = id.to_owned();
        let of = ForInstance {
            id: id.clone(),
            work: InstanceWork::Undo,
            project: None,
        };
        self.tasks.start_for(of, title, move |step| {
            let (adder, id) = (adder.clone(), id.clone());
            async move { adder.go_back(&id, &step).await }
        })
    }

    /// Brings back the mods that the lockfile of an instance names and that are not there, as a task. An
    /// instance with nothing but its two files has all of its mods again after that.
    pub fn restore_mods(&self, id: &str) -> Result<Begun> {
        let instance = instance::one(self.data.root(), id)?;
        let adder = self.adder()?;
        let title = fill("mods.restoring", &[("name", &instance.name)]);
        let id = id.to_owned();
        let of = ForInstance {
            id: id.clone(),
            work: InstanceWork::Mods,
            project: None,
        };
        self.tasks.start_for(of, title, move |step| {
            let (adder, id) = (adder.clone(), id.clone());
            async move { adder.restore(&id, &step).await }
        })
    }

    fn applier(&self) -> Result<Applier> {
        Ok(Applier {
            adder: self.adder()?,
            packers: [
                self.packer(PackKind::Resource)?,
                self.packer(PackKind::Shader)?,
            ],
        })
    }

    fn adder(&self) -> Result<Adder> {
        Ok(Adder {
            source: self.content(SourceId::Modrinth)?,
            net: self.net()?.clone(),
            root: self.data.root().to_owned(),
            out: Arc::clone(&self.out),
            turn: Arc::clone(&self.mods_turn),
            changer: Arc::clone(&self.changer),
            left: Arc::clone(&self.mods_left),
        })
    }

    fn sources(&self) -> Result<Sources<'_>> {
        Ok(Sources {
            services: &self.meta,
            net: self.net()?,
            root: self.data.root(),
            out: &self.out,
        })
    }

    /// Fetches the files of a version into the shared store, as a task, and gives the number of the task.
    /// A file that is there and is the right one is not fetched again. `name` is what the player knows it
    /// by, the name of the instance: the ID of a mod loader's version is no word for a player.
    pub fn install_version(&self, id: &str, name: &str) -> Result<u32> {
        let installer = Arc::new(self.installer()?);
        let played = Played::vanilla(id);
        let title = fill("install.title", &[("name", name)]);
        self.tasks.start(title, move |step| {
            let (installer, played) = (Arc::clone(&installer), played.clone());
            async move { installer.install(&played, &step).await }
        })
    }

    /// Checks every file of a version, as a task, and fetches those that are not there or are not the
    /// right ones. The task ends with a report of what was fetched. `name` is as for `install_version`.
    pub fn verify_files(&self, id: &str, name: &str) -> Result<u32> {
        let installer = Arc::new(self.installer()?);
        let played = Played::vanilla(id);
        let title = fill("verify.title", &[("name", name)]);
        self.tasks.start(title, move |step| {
            let (installer, played) = (Arc::clone(&installer), played.clone());
            async move { installer.verify(&played, &step).await }
        })
    }

    fn installer(&self) -> Result<Installer> {
        Ok(Installer {
            services: self.meta.clone(),
            net: self.net()?.clone(),
            root: self.data.root().to_owned(),
            out: Arc::clone(&self.out),
        })
    }

    pub(crate) fn launcher(&self) -> Result<Launcher> {
        Ok(Launcher {
            installer: self.installer()?,
            auth: Arc::clone(&self.auth),
            settings: Arc::clone(&self.settings),
            launches: Arc::clone(&self.launches),
            games: Arc::clone(&self.games),
            changer: Arc::clone(&self.changer),
            maximise: Arc::clone(&self.maximise),
            is_demo: self.is_demo,
            computer_memory_mb: self.memory_mb,
        })
    }

    /// The Java that an installed version runs on: the program that starts the game. It runs inside a
    /// tokio runtime.
    pub async fn java_of(&self, resolved: &Resolved) -> Result<PathBuf> {
        self.installer()?.java_of(resolved).await
    }

    /// The versions of Java that are in the shared store, for a report of a problem.
    fn installed_java(&self) -> Vec<String> {
        install::installed_java(self.data.root(), &Computer::this())
    }

    /// Unpacks the native code of an installed version for the launch of an instance and gives the folder,
    /// which is in that of the instance. Each launch gets it anew. It runs inside a tokio runtime.
    pub async fn unpack_natives(&self, resolved: &Resolved, instance: &str) -> Result<PathBuf> {
        self.installer()?.unpack_natives(resolved, instance).await
    }

    /// Puts the assets of an installed version where it looks for them, and says which folder that is: the
    /// one that `${game_assets}` in the options of an old version stands for. `game_folder` is the folder
    /// that the game runs in. It runs inside a tokio runtime.
    pub async fn lay_out_assets(&self, resolved: &Resolved, game_folder: &Path) -> Result<PathBuf> {
        self.installer()?
            .lay_out_assets(resolved, game_folder)
            .await
    }

    /// Does the work of a command, and prepares its result for whoever called it. The answer leaves out the detail
    /// of an error, so the detail is logged here. A mistake in the launcher is an error as well: Tauri gives the page
    /// no answer at all when a command panics. So every command that reads a file, asks somebody or waits does it in
    /// here or in `answer_async`.
    pub fn answer<T>(&self, command: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.logged(command, panic::caught(work).flatten())
    }

    /// The same for work that waits in between.
    pub async fn answer_async<T>(
        &self,
        command: &str,
        work: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        self.logged(command, panic::caught_async(work).await.flatten())
    }

    fn logged<T>(&self, command: &str, result: Result<T>) -> Result<T> {
        // What the player has stopped is no fault.
        if let Err(error) = &result
            && error.code != ErrorCode::Cancelled
        {
            self.log(LogLevel::Error, format!("{command}: {error}"));
        }
        result
    }

    /// What a report of a problem needs: the version of the launcher, the system, the Java runtimes that are
    /// installed, and the last errors of the launcher log, also those of earlier runs. It reads files.
    pub fn diagnostics(&self) -> String {
        let errors = match &self.out.file {
            Some(file) => file.errors(ERRORS_SHOWN),
            None => Ok(Vec::new()),
        };
        let errors = match errors {
            Err(error) => format!("The launcher log cannot be read: {error}"),
            Ok(errors) if errors.is_empty() => {
                "There are no errors in the launcher log.".to_owned()
            }
            Ok(errors) => {
                // The file was written through the filter. It is filtered again because the file of an
                // earlier version, or a changed one, may hold more.
                let errors: Vec<String> = errors
                    .iter()
                    .map(|error| self.out.clean(error))
                    .map(
                        |error| match error.char_indices().nth(LONGEST_ERROR_SHOWN) {
                            Some((end, _)) => format!("{}...", &error[..end]),
                            None => error,
                        },
                    )
                    .collect();
                format!(
                    "The last errors, the newest at the end (times in UTC):\n{}",
                    errors.join("\n")
                )
            }
        };
        let java = match self.installed_java() {
            installed if installed.is_empty() => "none is installed".to_owned(),
            installed => installed.join(", "),
        };
        format!("{}\n{}\nJava: {java}\n\n{errors}\n", title(), self.system)
    }

    /// Takes a script error of the UI into the launcher log, which the UI cannot write itself.
    /// Too many in a short time are left out.
    pub fn report_problem(&self, text: &str) -> Result<()> {
        // Counted before anything else, because a refused report becomes a log line too.
        let pass = self
            .reports
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pass(Instant::now());
        match pass {
            Pass::Yes => {}
            Pass::FirstRefusal => {
                self.log(
                    LogLevel::Warning,
                    "UI: too many problems, the next ones are left out for up to a minute",
                );
                return Ok(());
            }
            Pass::No => return Ok(()),
        }

        let text = text.trim();
        if text.is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                say("report.empty"),
                "the UI reported a problem without a text",
            ));
        }
        let text: String = text.chars().take(LARGEST_REPORT).collect();
        let text: String = self.out.clean(&text).chars().take(LONGEST_REPORT).collect();
        self.log(LogLevel::Error, format!("UI: {text}"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use mc_launcher_test_server::{Answer, Server};

    use super::*;

    fn core() -> (Core, mpsc::Receiver<Event>) {
        core_with(net::Settings::default())
    }

    #[test]
    fn everybody_asks_the_same_client_of_modrinth() {
        let (core, _events) = core();
        let first = core.content(SourceId::Modrinth).unwrap();
        let second = core.content(SourceId::Modrinth).unwrap();

        // It counts its requests, so two of them would ask twice as often.
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(first.id(), SourceId::Modrinth);
    }

    /// A core that may ask the test server, which speaks plain http on this computer.
    fn core_beside_the_test_server() -> (Core, mpsc::Receiver<Event>) {
        core_with(net::Settings {
            http_to_this_computer: true,
            ..net::Settings::default()
        })
    }

    fn core_with(settings: net::Settings) -> (Core, mpsc::Receiver<Event>) {
        let (sender, events) = mpsc::channel();
        let folder = tempfile::tempdir().unwrap();
        let data = DataFolder::open(folder.path()).unwrap();
        let core = Core::with_network(data, settings, move |event| {
            let _keep = &folder;
            sender.send(event).unwrap();
        });
        (core, events)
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
    fn the_memory_goes_from_the_computer_to_the_launcher_and_to_the_instance() {
        let folder = tempfile::tempdir().unwrap();
        let data = DataFolder::open(folder.path()).unwrap();
        let outside = Outside {
            memory_mb: 16_200,
            ..Default::default()
        };
        let core = Core::with_outside(data, outside, |_| {});
        let wanted = |name: &str, memory_mb| NewInstance {
            name: name.to_owned(),
            game: instance::Game {
                version: "26.4.1".to_owned(),
                kind: meta::Kind::Release,
            },
            loader: None,
            folder: None,
            memory_mb,
        };
        let own = core.create_instance(wanted("Own", Some(6144))).unwrap();
        let other = core.create_instance(wanted("Other", None)).unwrap();
        assert_eq!(
            (own.java.memory_mb, other.java.memory_mb),
            (Some(6144), None)
        );
        let inherited = |of| core.memory(&of).unwrap().inherited.value;
        let own = || MemoryOf::Instance(own.id.clone());
        assert_eq!([inherited(MemoryOf::Launcher), inherited(own())], [4096; 2]);

        core.change_setting(SettingChange::Memory(3072)).unwrap();

        assert_eq!(core.memory(&MemoryOf::Launcher).unwrap().total_mb, 16384);
        assert_eq!(inherited(MemoryOf::Launcher), 4096);
        // What it would be without a value of its own.
        assert_eq!(
            [inherited(own()), inherited(MemoryOf::NewInstance)],
            [3072; 2]
        );
        let gone = MemoryOf::Instance("gone".to_owned());
        assert_eq!(
            core.memory(&gone).unwrap_err().message,
            "This instance is not there any more."
        );
    }

    #[test]
    fn settings_that_cannot_be_read_are_logged_with_the_detail() {
        let (core, events) = core();
        std::fs::write(core.data().root().join("launcher.json"), "{").unwrap();

        assert!(core.settings().problem.is_some());

        let Event::Log(line) = events.try_recv().unwrap() else {
            panic!("it is a log line");
        };
        assert_eq!(line.level, LogLevel::Error);
        assert!(
            line.text.starts_with("settings: DamagedFile"),
            "{}",
            line.text
        );
        assert!(line.text.contains("EOF"), "{}", line.text);

        // The screens ask again and again, and the log needs it once, until it was put right.
        core.settings();
        assert!(events.try_recv().is_err());
        core.change_setting(SettingChange::Memory(2048)).unwrap();
        assert!(core.settings().problem.is_none());
        std::fs::write(core.data().root().join("launcher.json"), "{").unwrap();
        core.settings();
        assert!(events.try_recv().is_ok());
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
    fn a_flood_of_reports_is_cut_off_with_one_warning() {
        let (core, events) = core();

        for _ in 0..100 {
            core.report_problem("again").unwrap();
        }

        let sent: Vec<_> = events.try_iter().collect();
        assert_eq!(sent.len(), REPORTS_PER_MINUTE as usize + 1);
        assert_eq!(sent[19], error_line("UI: again"));
        assert!(matches!(
            &sent[20],
            Event::Log(LogLine { level: LogLevel::Warning, text }) if text.contains("too many")
        ));
    }

    #[test]
    fn a_flood_of_empty_reports_is_cut_off_too() {
        let (core, events) = core();

        for _ in 0..100 {
            let _ = core.answer("report_problem", || core.report_problem(""));
        }

        assert_eq!(events.try_iter().count(), REPORTS_PER_MINUTE as usize + 1);
    }

    #[test]
    fn the_answer_of_a_command_logs_an_error_and_nothing_else() {
        let (core, events) = core();
        let error = Error::new(ErrorCode::InvalidInput, "Type a name.", "name was empty");

        assert_eq!(core.answer("rename", || Ok(5)), Ok(5));
        assert!(events.try_recv().is_err());

        assert_eq!(
            core.answer::<()>("rename", || Err(error.clone())),
            Err(error)
        );
        assert_eq!(
            events.try_recv().unwrap(),
            error_line("rename: InvalidInput: Type a name. (name was empty)")
        );

        // What the player has stopped is no fault.
        let stopped = core.answer::<()>("test_java_options", || Err(Error::cancelled()));
        assert_eq!(stopped.unwrap_err().code, ErrorCode::Cancelled);
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn an_answer_that_waits_is_logged_the_same_way_also_after_a_mistake() {
        let (core, events) = core();
        let careless = async || -> Result<()> { panic!("token=abc") };

        let error = core.answer_async("rename", careless()).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Internal);
        let line = format!(
            "rename: Internal: {} (work in the launcher panicked)",
            error.message
        );
        assert_eq!(events.try_recv().unwrap(), error_line(&line));
        let fine = core.answer_async("rename", async { Ok(5) });
        assert_eq!(fine.await, Ok(5));
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn a_report_without_text_is_refused_and_not_logged() {
        let (core, events) = core();

        let error = core.report_problem(" \n").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(events.try_recv().is_err());
    }

    fn log_of(core: &Core) -> String {
        std::fs::read_to_string(core.data().root().join("logs/launcher.log")).unwrap()
    }

    #[test]
    fn a_line_goes_to_the_file_and_to_the_events_without_its_secret() {
        let (core, events) = core();
        let file = std::env::home_dir().unwrap().join("a.txt");

        core.log(
            LogLevel::Warning,
            format!("one\ntwo access_token=abc {}", file.display()),
        );

        let slash = std::path::MAIN_SEPARATOR;
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [Event::Log(LogLine {
                level: LogLevel::Warning,
                text: format!("one\ntwo access_token=[removed] ~{slash}a.txt"),
            })]
        );
        let log = log_of(&core);
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 2, "{log}");
        let started = format!(
            "Z INFO MC Launcher {} started on ",
            env!("CARGO_PKG_VERSION")
        );
        assert!(lines[0].contains(&started), "{log}");
        let written = format!(r"Z WARNING one\ntwo access_token=[removed] ~{slash}a.txt");
        assert!(lines[1].ends_with(&written), "{log}");
    }

    #[test]
    fn every_text_of_a_task_event_is_filtered() {
        let (core, events) = core();
        let task = |text: &str| Task {
            id: 1,
            title: format!("title {text}").into(),
            instance: None,
            state: TaskState::Failed(Error::new(
                ErrorCode::Internal,
                format!("message {text}"),
                format!("detail {text}"),
            )),
            stage: format!("stage {text}").into(),
            percent: Some(5),
            done_bytes: None,
            total_bytes: None,
            ended: None,
            ending: None,
            made: None,
        };

        core.send(Event::Task(task("token=abc")));

        assert_eq!(events.try_recv(), Ok(Event::Task(task("token=[removed]"))));
    }

    #[test]
    fn the_problem_of_a_sign_in_is_filtered() {
        let (core, events) = core();
        let ended = |text: &str| {
            Event::SignIn(SignIn::SignedOut {
                problem: Some(Error::new(
                    ErrorCode::SignIn,
                    format!("message {text}"),
                    format!("detail {text}"),
                )),
                failed: Some(auth::Step::Xbox),
            })
        };

        core.send(ended("token=abc"));

        assert_eq!(events.try_recv(), Ok(ended("token=[removed]")));

        let not_kept = |text: &str| {
            Event::SignIn(SignIn::SignedIn {
                player: profile::Player {
                    name: "PixelMarten".into(),
                    face: None,
                },
                problem: Some(Error::new(ErrorCode::Storage, text.to_owned(), text)),
            })
        };

        core.send(not_kept("token=abc"));

        assert_eq!(events.try_recv(), Ok(not_kept("token=[removed]")));
    }

    #[tokio::test]
    async fn the_client_of_the_instance_says_whether_a_world_is_of_its_version() {
        use std::io::Write;

        let (core, _events) = core();
        let root = core.data.root();
        let one = root.join("instances/one");
        let world = one.join(".minecraft/saves/Oakridge");
        std::fs::create_dir_all(&world).unwrap();
        let about =
            r#"{ "schema": 1, "name": "One", "game": { "version": "26.1", "type": "release" } }"#;
        std::fs::write(one.join("instance.json"), about).unwrap();
        std::fs::write(world.join("level.dat"), world::tests::whole("Mine", 10)).unwrap();
        let client = install::place_of_the_client(root, "26.1").unwrap();
        std::fs::create_dir_all(client.parent().unwrap()).unwrap();
        let install = |data_version: u32| {
            let mut archive = zip::ZipWriter::new(std::fs::File::create(&client).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            archive.start_file("version.json", options).unwrap();
            write!(archive, r#"{{ "world_version": {data_version} }}"#).unwrap();
            archive.finish().unwrap();
        };
        let saved_in = async || core.worlds("one").await.unwrap().remove(0).saved_in;

        // Without the client and the list of versions only the name is known.
        assert_eq!(saved_in().await.unwrap().age, None);
        install(4786);
        let older = world::SavedIn {
            version: Some("1.21.4".to_owned()),
            age: Some(world::WorldAge::Older),
        };
        assert_eq!(saved_in().await, Some(older));
        install(4189);
        assert_eq!(saved_in().await, None);
        assert_eq!(
            core.worlds("two").await.unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn diagnostics_name_the_version_the_system_and_the_last_errors() {
        let (core, _events) = core();
        let lines = || -> Vec<String> { core.diagnostics().lines().map(str::to_owned).collect() };

        let before = lines();
        assert_eq!(
            before[0],
            format!("MC Launcher {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(before[1], os_info::get().to_string());
        assert_eq!(before[2], "Java: none is installed");
        assert_eq!(
            before[3..],
            ["", "There are no errors in the launcher log."]
        );

        for number in 1..=ERRORS_SHOWN + 5 {
            core.log(LogLevel::Error, format!("error {number}"));
        }
        core.log(LogLevel::Warning, "only a warning");
        core.log(LogLevel::Error, "é".repeat(LONGEST_ERROR_SHOWN + 1));

        let after = lines();
        assert_eq!(after.len(), 5 + ERRORS_SHOWN);
        assert!(after[5].ends_with("Z error 7"), "{}", after[5]);
        let last = after.last().unwrap();
        assert!(last.ends_with("é..."), "{last}");
        assert_eq!(last.chars().count(), LONGEST_ERROR_SHOWN + 3);
    }

    #[test]
    fn an_instance_that_cannot_be_used_is_logged_once_until_its_problem_changes() {
        let (core, events) = core();
        let folder = core.data.root().join(instance::FOLDER).join("old-worlds");
        std::fs::create_dir_all(&folder).unwrap();
        let logged = |content: &str| {
            std::fs::write(folder.join("instance.json"), content).unwrap();
            assert_eq!(core.instances().unwrap().unusable.len(), 1);
            events.try_iter().count()
        };

        assert_eq!(logged("{"), 1);
        assert_eq!(logged("{"), 0);
        assert_eq!(logged(r#"{ "schema": 99 }"#), 1);
        assert_eq!(logged("{"), 1);
    }

    #[test]
    fn no_secret_is_cut_in_two_and_passes() {
        const DRAWN: &str = "Zk3vQ9xLw2Rt7BnY5cHs8JdF1gMp4KaXe6UoT0iWq3VbN7yCz2SrE9hGj5DlP8mA";
        let (core, events) = core();

        let before = "x ".repeat(LONGEST_REPORT / 2 - 10);
        core.report_problem(&format!("{before}{DRAWN}")).unwrap();

        let Ok(Event::Log(line)) = events.try_recv() else {
            panic!("the report is logged");
        };
        assert!(line.text.ends_with("x [removed]"), "{}", line.text);

        let before = "x ".repeat(LONGEST_ERROR_SHOWN / 2 - 20);
        let line = format!("2026-01-01T00:00:00Z ERROR {before}{DRAWN}\n");
        std::fs::write(core.data().root().join("logs/launcher.log"), line).unwrap();

        let shown = core.diagnostics();

        assert!(shown.ends_with("x [removed]\n"), "{shown}");
    }

    #[test]
    fn diagnostics_are_filtered_whatever_the_file_holds() {
        let (core, _events) = core();
        let log = core.data().root().join("logs/launcher.log");
        let home = std::env::home_dir().unwrap();
        let line = format!(
            "2026-01-01T00:00:00Z ERROR token=abc in {}\n",
            home.display()
        );
        std::fs::write(log, line).unwrap();

        let diagnostics = core.diagnostics();

        assert!(
            diagnostics.ends_with("\n2026-01-01T00:00:00Z token=[removed] in ~\n"),
            "{diagnostics}"
        );
    }

    /// A download of `content` from the server, into the data folder.
    fn download(core: &Core, server: &Server, content: &[u8]) -> net::Download {
        use sha1::Digest;

        let sha1: String = sha1::Sha1::digest(content)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        net::Download {
            url: server.url("/file"),
            target: core.data().root().join("shared/libraries/a/file.jar"),
            expected: net::Expected::sha1(content.len() as u64, &sha1).unwrap(),
        }
    }

    #[tokio::test]
    async fn the_network_writes_into_the_launcher_log_when_a_try_fails() {
        let (core, events) = core_beside_the_test_server();
        let server = Server::start();
        server.serve("/file", [Answer::status(503), Answer::file("the file")]);
        let file = download(&core, &server, b"the file");

        core.net()
            .unwrap()
            .download(&file, &net::Transfer::new(), &net::CancellationToken::new())
            .await
            .unwrap();

        assert_eq!(std::fs::read(&file.target).unwrap(), b"the file");
        let sent: Vec<_> = events.try_iter().collect();
        assert_eq!(sent.len(), 1);
        assert!(matches!(
            &sent[0],
            Event::Log(LogLine { level: LogLevel::Warning, text })
                if text.starts_with("Download: http://127.0.0.1:") && text.contains("status 503")
        ));
    }

    #[tokio::test]
    async fn an_unfinished_download_waits_in_the_cache_of_the_data_folder() {
        let (core, _events) = core_beside_the_test_server();
        let server = Server::start();
        server.serve("/file", [Answer::file("the file").stall_after(4)]);
        let file = download(&core, &server, b"the file");
        let cancel = net::CancellationToken::new();
        let unfinished = core.data().root().join("cache/downloads");

        let fetching = {
            let (net, file, cancel) = (core.net().unwrap().clone(), file.clone(), cancel.clone());
            tokio::spawn(async move { net.download(&file, &net::Transfer::new(), &cancel).await })
        };
        let waiting = Instant::now();
        let parts = || -> Vec<_> {
            std::fs::read_dir(&unfinished)
                .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
                .unwrap_or_default()
        };
        while !parts()
            .first()
            .is_some_and(|part| std::fs::metadata(part).is_ok_and(|part| part.len() == 4))
        {
            assert!(waiting.elapsed() < Duration::from_secs(30));
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let named_part = parts()[0]
            .extension()
            .is_some_and(|ending| ending == "part");
        cancel.cancel();
        let error = fetching.await.unwrap().unwrap_err();

        assert!(named_part);
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(parts(), [] as [std::path::PathBuf; 0]);
        assert!(!file.target.exists());
    }

    #[tokio::test]
    async fn the_launcher_itself_does_not_ask_over_plain_http() {
        let (core, _events) = core();
        let server = Server::start();
        server.serve("/file", [Answer::file("the file")]);
        let file = download(&core, &server, b"the file");

        let error = core
            .net()
            .unwrap()
            .download(&file, &net::Transfer::new(), &net::CancellationToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(server.requests().is_empty());
        assert!(!file.target.exists());
    }

    /// A data folder with the instance `survival`, whose folder has two files of the game.
    fn with_survival() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let survival = folder.path().join("instances/survival");
        std::fs::create_dir_all(&survival).unwrap();
        let content = r#"{ "schema": 1, "name": "Survival", "game": { "version": "26.4.1", "type": "release" } }"#;
        std::fs::write(survival.join("instance.json"), content).unwrap();
        std::fs::write(survival.join("options.txt"), "fov:1").unwrap();
        std::fs::write(survival.join("servers.dat"), "").unwrap();
        folder
    }

    fn wait_until(what: &str, holds: impl Fn() -> bool) {
        let began = Instant::now();
        while !holds() {
            assert!(began.elapsed().as_secs() < 10, "{what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_start_removes_what_a_copy_left_that_was_ended() {
        let folder = tempfile::tempdir().unwrap();
        let half = folder.path().join("cache/copies/half/.minecraft");
        std::fs::create_dir_all(&half).unwrap();

        let _core = Core::new(DataFolder::open(folder.path()).unwrap(), |_| {});

        wait_until("the half copy is still there", || !half.exists());
    }

    /// Keeps a file from being copied, and so the copy from its end. Only Windows can do that.
    #[cfg(windows)]
    fn kept_from_others(file: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;

        let mut alone = std::fs::OpenOptions::new();
        alone.read(true).share_mode(0).open(file).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_copy_that_is_cancelled_becomes_no_instance() {
        let folder = with_survival();
        let core = Core::new(DataFolder::open(folder.path()).unwrap(), |_| {});
        let in_use = kept_from_others(&folder.path().join("instances/survival/options.txt"));
        let wanted = InstanceCopy {
            name: "Test".to_owned(),
            worlds: true,
        };

        let id = core.duplicate_instance("survival", wanted).unwrap();
        wait_until("no copy began", || {
            core.busy.goes_on("survival", InstanceWork::Copy)
        });
        core.tasks().cancel(id);
        drop(in_use);

        wait_until("the copy did not end", || {
            !core.busy.goes_on("survival", InstanceWork::Copy)
        });
        assert!(!folder.path().join("instances/test").exists());
    }

    #[cfg(windows)]
    #[test]
    fn resource_packs_that_are_cancelled_do_not_come() {
        let folder = with_survival();
        let core = Core::new(DataFolder::open(folder.path()).unwrap(), |_| {});
        let own = tempfile::tempdir().unwrap();
        let file = own.path().join("Good.zip");
        std::fs::write(&file, content::packs::tests::a_pack("Good", 15)).unwrap();
        let survival = instance::one(folder.path(), "survival").unwrap();
        // The copy waits for the file until it was cancelled.
        let in_use = kept_from_others(&file);

        let begun = core
            .copy_packs(&survival, PackKind::Resource, vec![file.clone()])
            .unwrap();
        let id = begun.task().unwrap();
        core.tasks().cancel(id);
        drop(in_use);

        let state = || core.tasks().list()[0].state.clone();
        wait_until("the packs did not end", || !state().is_going());
        assert_eq!(state(), task::TaskState::Cancelled);
        let packs = instance::packs_of(folder.path(), "survival", PackKind::Resource).unwrap();
        assert!(!packs.join("Good.zip").exists());
        let aside = std::fs::read_dir(folder.path().join(store::aside::PACKS));
        assert!(aside.map_or(true, |mut left| left.next().is_none()));
    }

    /// G3-4
    #[test]
    fn a_world_is_backed_up_deleted_and_brought_back() {
        let folder = with_survival();
        let world = folder
            .path()
            .join("instances/survival/.minecraft/saves/Oakridge");
        std::fs::create_dir_all(&world).unwrap();
        let level = world::tests::whole("Oakridge", 1_797_518_200);
        std::fs::write(world.join("level.dat"), level).unwrap();
        let (shows, shown) = mpsc::channel();
        let outside = Outside {
            recycle: Box::new(|file| std::fs::remove_file(file)),
            show_folder: Box::new(move |folder| {
                shows.send(folder.to_owned()).unwrap();
                Ok(())
            }),
            ..Outside::default()
        };
        let data = DataFolder::open(folder.path()).unwrap();
        let core = Core::with_outside(data, outside, |_| {});
        core.change_setting(SettingChange::KeptBackups(Some(2)))
            .unwrap();
        let done = |begun: Result<Begun>| {
            let id = begun.unwrap().task().expect("it began");
            let task = || {
                let all = core.tasks().list();
                all.into_iter().find(|task| task.id == id).unwrap()
            };
            wait_until("the task goes on", || !task().state.is_going());
            assert_eq!(task().state, TaskState::Finished, "{:?}", task());
            task()
        };
        let backups = || {
            let places = Places::of(folder.path(), "survival").unwrap();
            places.backups().unwrap()
        };

        let game = core.busy.begin("survival", InstanceWork::Game).ok();
        let refused = core.back_up_world("survival", "Oakridge").unwrap();
        assert_eq!(refused, Begun::InTheWay(InstanceWork::Game));
        drop(game);
        for _ in 0..3 {
            done(core.back_up_world("survival", "Oakridge"));
        }
        assert_eq!(backups().len(), 2);
        let task = done(core.delete_world("survival", "Oakridge"));
        assert_eq!(task.title, "Survival: deleting Oakridge");
        let of = task.instance.unwrap();
        assert_eq!(of.work, InstanceWork::DeleteWorld);
        assert_eq!(of.project.as_deref(), Some("Oakridge"));
        assert!(!world.exists());
        let gone = core.back_up_world("survival", "Oakridge").unwrap_err();
        assert_eq!(
            gone.message,
            "The folder with the worlds has no Oakridge any more."
        );
        let all = backups();
        assert_eq!(all.len(), 2);

        let task = done(core.restore_world("survival", &all[0].file, RestoreTo::New));
        assert_eq!(task.title, "Survival: restoring Oakridge");
        // Several backups can be of one world, so the screen has to know which one it is.
        assert_eq!(task.instance.unwrap().project.as_ref(), Some(&all[0].file));

        assert!(world.join("level.dat").exists());
        let held = core.busy.begin("survival", InstanceWork::RestoreWorld);
        let refused = core.delete_world_backup("survival", &all[0].file);
        assert_eq!(refused.unwrap_err().code, ErrorCode::InstanceBusy);
        drop(held);
        core.delete_world_backup("survival", &all[0].file).unwrap();
        assert_eq!(
            backups(),
            [all[1].clone()].map(|one| WorldBackup {
                world: Some("Oakridge".to_owned()),
                ..one
            })
        );
        let gone = core.delete_world_backup("survival", &all[0].file);
        assert_eq!(gone.unwrap_err().code, ErrorCode::InvalidInput);
        std::fs::write(world.join("level.dat"), "what came after").unwrap();
        done(core.restore_world("survival", &all[1].file, RestoreTo::Replace));
        let level = world::tests::whole("Oakridge", 1_797_518_200);
        assert_eq!(std::fs::read(world.join("level.dat")).unwrap(), level);
        core.show_backups_folder("survival").unwrap();
        let expected = folder.path().join("instances/survival/backups");
        assert_eq!(shown.recv().unwrap(), expected);
    }

    #[test]
    fn an_instance_is_not_deleted_while_it_is_copied() {
        let folder = with_survival();
        let survival = folder.path().join("instances/survival");
        let outside = Outside {
            recycle: Box::new(|folder| std::fs::remove_dir_all(folder)),
            ..Outside::default()
        };
        let data = DataFolder::open(folder.path()).unwrap();
        let core = Core::with_outside(data, outside, |_| {});
        // As its copy holds it, for as long as this test wants.
        let held = core.busy.begin("survival", InstanceWork::Copy);

        let refused = core.delete_instance("survival", "").unwrap_err();

        assert_eq!(
            refused.message,
            "This instance is being copied. Delete it when the copy is ready, or cancel the copy first."
        );
        assert!(survival.exists());
        drop(held);

        // Nor does a copy begin while it is deleted.
        let held = core.busy.begin("survival", InstanceWork::Delete);
        let wanted = InstanceCopy {
            name: "Copy".to_owned(),
            worlds: true,
        };
        core.duplicate_instance("survival", wanted).unwrap();
        wait_until("the copy goes on", || !core.tasks().are_going());
        let copy = core.tasks().list().pop().unwrap();
        assert!(
            matches!(copy.state, TaskState::Failed(error) if error.code == ErrorCode::InstanceBusy)
        );
        drop(held);
        core.delete_instance("survival", "").unwrap();
        assert!(!survival.exists());
    }

    /// The screen of an instance asks each time the player comes back to the window.
    #[test]
    fn one_instance_is_read_alone_and_the_log_has_its_problem_once() {
        let folder = with_survival();
        let broken = folder.path().join("instances/broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("instance.json"), "{").unwrap();
        let (tell, said) = mpsc::channel();
        let data = DataFolder::open(folder.path()).unwrap();
        let core = Core::new(data, move |event| {
            if let Event::Log(line) = event {
                tell.send(line.text).unwrap();
            }
        });

        assert_eq!(core.instance("survival").unwrap().name, "Survival");
        assert_eq!(said.try_iter().count(), 0, "the other one was read as well");
        let damaged = core.instance("broken").unwrap_err();
        core.instance("broken").unwrap_err();
        assert_eq!(damaged, core.instances().unwrap().unusable[0].problem);
        assert_eq!(said.try_iter().count(), 1);
        let gone = core.instance("gone").unwrap_err();
        assert_eq!(gone.message, say("instance.gone"));
        assert_ne!(damaged.message, gone.message);
        assert_eq!(said.try_iter().count(), 0);
    }

    /// Work that writes into the folder, and goes on doing so for a while after it was told to stop.
    #[test]
    fn an_instance_is_deleted_only_when_its_work_has_come_to_rest() {
        let folder = with_survival();
        let survival = folder.path().join("instances/survival");
        let outside = Outside {
            recycle: Box::new(|folder| std::fs::remove_dir_all(folder)),
            ..Outside::default()
        };
        let data = DataFolder::open(folder.path()).unwrap();
        let core = Core::with_outside(data, outside, |_| {});
        let mods = survival.join(".minecraft/mods");
        let writes = move |step: task::Step| {
            let mods = mods.clone();
            async move {
                let write = |number: u32| {
                    std::fs::create_dir_all(&mods).unwrap();
                    std::fs::write(mods.join(format!("{number}.jar")), "a mod").unwrap();
                };
                write(0);
                step.stop().cancelled().await;
                for number in 1..20 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    write(number);
                }
                Err(Error::cancelled())
            }
        };
        let this = ForInstance {
            id: "survival".to_owned(),
            work: InstanceWork::Install,
            project: None,
        };
        let begun = core.tasks().start_for(this, "Mods", writes).unwrap();
        wait_until("nothing was written", || {
            survival.join(".minecraft/mods/0.jar").exists()
        });

        // A refused delete ends nothing.
        std::fs::create_dir_all(survival.join(".minecraft/saves/World")).unwrap();
        std::fs::write(survival.join(".minecraft/saves/World/level.dat"), "").unwrap();
        core.delete_instance("survival", "Another").unwrap_err();
        assert!(core.tasks().are_going());

        // And neither does one whose work takes too long to end lose anything.
        let error = core
            .delete_within(Duration::ZERO, "survival", "Survival")
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InstanceBusy);
        assert!(survival.join(".minecraft/mods/0.jar").exists());
        assert!(!core.busy.goes_on("survival", InstanceWork::Delete));

        core.delete_instance("survival", "Survival").unwrap();

        assert!(!survival.exists());
        let task = core.tasks().list().pop().unwrap();
        assert_eq!(Some(task.id), begun.task());
        assert_eq!(task.state, TaskState::Cancelled);
        assert!(!core.busy.goes_on("survival", InstanceWork::Delete));
    }

    #[test]
    fn the_network_is_made_once() {
        let (core, _events) = core();

        let first = core.net().unwrap() as *const Net;

        assert_eq!(core.net().unwrap() as *const Net, first);
    }
}
