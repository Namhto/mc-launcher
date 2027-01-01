use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::id;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use mc_launcher_test_server::Answer;
use serde_json::json;

use super::running::Running;
use super::*;
use crate::busy::{Begun, Busy, InstanceWork};
use crate::content::about::tests::{a_mod, a_mod_with};
use crate::content::change::ModChange;
use crate::error::ErrorCode;
use crate::event::LogLevel;
use crate::install::tests::{
    BROKEN_BUILD, Bench, CLIENT, LOADER, LOADER_PATH, LOST_BUILD, OLD_JAVA, THE_LOADER, failure,
    files_below, java_files, sha1_of,
};
use crate::instance::{Colour, InstanceChange, InstanceCopy};
use crate::java::MemoryOf;
use crate::loader::{Loader, LoaderKind};
use crate::task::{Task, TaskState};
use crate::text::say;
use crate::world::backup::BackupReason;
use crate::world::tests::whole;

const ID: &str = "069a79f444e94726a5befca90e38aaf5";
const TOKEN: &str = "a-token-that-nobody-reads";

const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

const DESPITE_MODS: LaunchWish = LaunchWish {
    despite_mods: true,
    without_options: false,
    without_backup: false,
};
const WITHOUT_OPTIONS: LaunchWish = LaunchWish {
    despite_mods: false,
    without_options: true,
    without_backup: false,
};
const WITHOUT_BACKUP: LaunchWish = LaunchWish {
    despite_mods: false,
    without_options: false,
    without_backup: true,
};

/// How a step stands, and the text beside it.
type Seen = (LaunchPart, &'static str, String);

fn seen(launch: &Launch) -> Vec<Seen> {
    let steps = launch.steps.iter();
    steps
        .map(|step| {
            let (state, text) = match &step.state {
                LaunchStepState::Waiting => ("waiting", &step.text),
                LaunchStepState::Going => ("going", &step.text),
                LaunchStepState::Done => ("done", &step.text),
                LaunchStepState::Noted => ("noted", &step.text),
                LaunchStepState::Stopped => ("stopped", &step.text),
                LaunchStepState::Failed(error) => ("failed", &error.message),
            };
            (step.part, state, text.to_string())
        })
        .collect()
}

/// How the checks stand, which are all steps but the last.
fn states(launch: &Launch) -> Vec<&'static str> {
    let mut states: Vec<_> = seen(launch).iter().map(|(_, state, _)| *state).collect();
    states.pop();
    states
}

/// What the game of the instance does.
const SCRIPT: &str = ".minecraft/stand-in-java.txt";

impl Bench {
    pub(crate) fn signed_in(self) -> Self {
        self.core.auth.takes_in(ID, "Notch", TOKEN, A_DAY);
        self
    }

    /// Presses Play and waits for what comes of it.
    fn play(&self) -> (Task, Launch) {
        self.play_as(LaunchWish::default())
    }

    fn play_as(&self, wish: LaunchWish) -> (Task, Launch) {
        self.core.play("first", wish).unwrap();
        let task = self.core.tasks().list().pop().unwrap();
        let ended = match task.ended {
            Some(_) => task,
            None => self.ended(task.id),
        };
        (ended, self.core.launch_of("first").unwrap())
    }

    fn test_java(&self) -> crate::error::Result<crate::java::JavaTest> {
        let runtime = self.core.tasks().runtime().unwrap();
        runtime.block_on(self.core.test_java_options("first"))
    }

    /// Waits for the end of the game and gives how the launch stands then.
    fn until_the_game_has_ended(&self) -> Launch {
        let began = Instant::now();
        loop {
            let launch = self.core.launch_of("first").unwrap();
            if !matches!(seen(&launch).last().unwrap().1, "going" | "waiting") {
                return launch;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "{launch:?}");
            sleep(Duration::from_millis(5));
        }
    }

    fn waits_until(&self, mut is_so: impl FnMut() -> bool) {
        let began = Instant::now();
        while !is_so() {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "it takes too long"
            );
            sleep(Duration::from_millis(5));
        }
    }

    /// The game does these things when it is started.
    fn game_does(&self, things: &str) {
        fs::create_dir_all(self.first().join(".minecraft")).unwrap();
        fs::write(self.first().join(SCRIPT), things).unwrap();
    }

    /// The command for the instance, for a player without a session.
    fn command(&self, id: &str) -> crate::error::Result<Command> {
        let player = ForAGame {
            id: ID.to_owned(),
            name: "Notch".to_owned(),
            token: None,
            notice: None,
        };
        let launcher = self.core.launcher().unwrap();
        let runtime = self.core.tasks().runtime().unwrap();
        runtime.block_on(async {
            let set = launcher.as_set(id).await?;
            launcher.command(id, &set, &player).await
        })
    }
}

#[test]
fn play_checks_everything_and_fetches_the_game_first() {
    let bench = Bench::with_an_instance().signed_in();
    let slow = Answer::file(CLIENT).after(Duration::from_millis(200));
    bench.server.serve("/client.jar", [slow]);

    bench.core.play("first", LaunchWish::default()).unwrap();
    // A second press while it goes on begins nothing.
    bench.core.play("first", LaunchWish::default()).unwrap();

    let tasks = bench.core.tasks().list();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "First: starting");
    let instance = tasks[0].instance.as_ref().unwrap();
    assert_eq!(
        (instance.id.as_str(), instance.work),
        ("first", InstanceWork::Launch)
    );
    let ended = bench.ended(tasks[0].id);
    assert_eq!(ended.state, TaskState::Finished);
    assert!(ended.total_bytes.unwrap() > 0);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(launch.instance, "first");
    let done = |part, text: &str| (part, "done", text.to_owned());
    let expected = [
        done(LaunchPart::NotRunning, "The game is not running yet"),
        done(LaunchPart::Session, "Signed in as Notch"),
        done(LaunchPart::Files, "Game files downloaded and checked"),
        done(LaunchPart::Java, "Java 8 is ready"),
    ];
    assert_eq!(seen(&launch)[..4], expected);

    // The screen follows each step, and nothing it gets has the token.
    let on_the_way = bench.launches();
    assert_eq!(states(&on_the_way[0]), ["waiting"; 4]);
    let texts = |launch: &Launch| seen(launch).into_iter().map(|(.., text)| text);
    let ahead: Vec<String> = texts(&on_the_way[0]).collect();
    let questions = [
        "Checking whether the game is running",
        "Checking your sign-in",
        "Checking the game files",
        "Checking Java",
        "Starting the game",
    ];
    assert_eq!(ahead, questions);
    let at_the_files = ["done", "done", "going", "waiting"];
    assert!(on_the_way.iter().any(|one| states(one) == at_the_files));
    assert!(!format!("{on_the_way:?}{:?}", bench.log()).contains(TOKEN));
    let command = launch.command.unwrap();
    assert!(command.starts_with("java "), "{command}");
    assert!(command.contains(" -cp ... net.minecraft.client.main.Main Notch token:[removed]:"));

    // The next time everything is there.
    bench.until_the_game_has_ended();
    let (_, launch) = bench.play();
    let files = "Game files checked, nothing was missing";
    assert_eq!(seen(&launch)[2], done(LaunchPart::Files, files));
}

#[test]
fn only_an_instance_that_is_there_can_be_played() {
    let bench = Bench::with_an_instance().signed_in();

    for gone in ["second", "../instances/first", ""] {
        let error = bench.core.play(gone, LaunchWish::default()).unwrap_err();
        assert_eq!(error.message, "This instance is not there any more.");
    }
    assert_eq!(bench.core.tasks().list(), []);
    assert_eq!(bench.core.launch_of("first"), None);
}

#[test]
fn a_game_that_runs_is_not_started_again() {
    let bench = Bench::with_an_instance().signed_in();
    let this = Running::look(id()).unwrap();
    this.keep(&bench.first()).unwrap();

    let (task, launch) = bench.play();

    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::GameRunning);
    assert_eq!(states(&launch), ["failed", "waiting", "waiting", "waiting"]);
    assert_eq!(seen(&launch)[0].2, *refused.message);
    assert_eq!(launch.command, None);
    assert!(!launch.has_started);
    assert_eq!(bench.server.requests().len(), 0);

    // Retry looks again.
    fs::remove_file(bench.first().join(RUNNING)).unwrap();
    bench.core.tasks().retry(task.id).unwrap();
    assert_eq!(bench.ended(task.id).state, TaskState::Finished);
    assert_eq!(states(&bench.core.launch_of("first").unwrap()), ["done"; 4]);
}

#[test]
fn a_session_that_was_not_renewed_is_said_and_one_that_is_gone_ends_the_launch() {
    let bench = Bench::with_an_instance();
    let notice = "Your session was not renewed. You can still play in single-player.";
    let auth = &bench.core.auth;
    auth.takes_in(ID, "Notch", TOKEN, Duration::ZERO);
    bench.server.serve("/token", [Answer::status(503)]);

    let (task, launch) = bench.play();

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(states(&launch), ["done", "noted", "done", "done"]);
    assert_eq!(seen(&launch)[1].2, notice);

    bench.until_the_game_has_ended();
    // The player signs out between the press and the check.
    auth.sign_out().unwrap();
    bench
        .core
        .play_signed_in("first", LaunchWish::default())
        .unwrap();
    let task = bench.core.tasks().list().pop().unwrap();
    let task = bench.ended(task.id);

    assert_eq!(failure(&task).code, ErrorCode::SignIn);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(states(&launch), ["done", "failed", "waiting", "waiting"]);
}

#[test]
fn files_that_do_not_come_and_a_java_that_does_not_start_are_named() {
    let bench = Bench::with_an_instance().signed_in();
    bench.server.serve("/client.jar", [Answer::status(404)]);

    let (task, launch) = bench.play();

    assert_eq!(failure(&task).code, ErrorCode::Unavailable);
    assert_eq!(states(&launch), ["done", "done", "failed", "waiting"]);

    bench.server.serve("/client.jar", [Answer::file(CLIENT)]);
    fs::remove_file(bench.folder.path().join("data/cache/java-runtimes.json")).unwrap();
    bench.mojang_has_java(&[(OLD_JAVA, BROKEN_BUILD)]);
    bench.log();

    let (task, launch) = bench.play();

    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::JavaDoesNotStart);
    assert_eq!(states(&launch), ["done", "done", "done", "failed"]);
    assert_eq!(launch.command, None);
    let log = bench.log();
    assert!(
        log.iter().any(|line| line.contains("-version: ")),
        "{log:?}"
    );
}

/// A Java that cannot read the name of its folder says so and ends with 2.
#[test]
fn a_java_that_starts_and_gives_up_is_none() {
    let bench = Bench::with_an_instance().signed_in();
    bench.mojang_has_java(&[(OLD_JAVA, LOST_BUILD)]);

    let (task, launch) = bench.play();

    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::JavaDoesNotStart);
    assert_eq!(states(&launch)[3], "failed");
    assert_eq!(launch.command, None);
    let log = bench.log();
    assert!(
        log.iter()
            .any(|line| line.contains("could not find java.dll")),
        "{log:?}"
    );
}

#[test]
fn a_java_that_does_not_start_is_explained_by_its_folder() {
    let why = |path: &str| launcher::does_not_start(Path::new(path), "it broke").message;

    let usual = why("C:/Users/notch/java.exe");
    assert!(usual.contains("virus scanner"), "{usual}");
    let elsewhere = why("C:/Users/李/java.exe");
    assert!(elsewhere.contains("a letter in the name"), "{elsewhere}");
}

/// Has a file open as a virus scanner has it: others go on writing, and nobody can remove it. So whoever does not
/// wait for the removal is done before it.
fn hold_for_a_moment(file: &Path) -> std::thread::JoinHandle<()> {
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0x3);
    let open = options.open(file).unwrap();
    std::thread::spawn(move || {
        sleep(Duration::from_millis(100));
        drop(open);
    })
}

#[test]
fn a_launch_that_is_stopped_says_where_and_the_next_one_begins_anew() {
    let bench = Bench::with_an_instance().signed_in();
    let never = Answer::file(CLIENT).stall_after(4);
    bench.server.serve("/client.jar", [never]);
    bench.core.play("first", LaunchWish::default()).unwrap();
    let task = bench.core.tasks().list()[0].id;
    let at_the_files = |launch: &Launch| states(launch)[2] == "going";
    while !bench.launches().iter().any(at_the_files) {
        sleep(Duration::from_millis(5));
    }
    // What a cancel leaves shows only once something of the file has come.
    let downloads = bench.folder.path().join("data/cache/downloads");
    let client = downloads.join(format!("{}.part", sha1_of(CLIENT)));
    bench.waits_until(|| client.exists());
    let is_free = hold_for_a_moment(&client);

    bench.core.tasks().cancel(task);

    assert_eq!(bench.ended(task).state, TaskState::Cancelled);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(states(&launch), ["done", "done", "stopped", "waiting"]);
    let left: Vec<String> = files_below(&downloads).into_keys().collect();
    assert_eq!(left, [""; 0]);
    is_free.join().unwrap();

    bench.server.serve("/client.jar", [Answer::file(CLIENT)]);
    assert_eq!(states(&bench.play().1), ["done"; 4]);
}

/// A download that failed just before Cancel says so when the launch is stopped already.
#[test]
fn a_step_that_fails_when_the_launch_is_stopped_is_shown_as_stopped() {
    let bench = Bench::with_an_instance();
    let launches = Arc::clone(&bench.core.launches);
    let launch = move |step: crate::task::Step| {
        let launches = Arc::clone(&launches);
        async move {
            let checks = launches.begin("first", false, LaunchWish::default(), &step);
            let fails = async {
                step.stop().cancelled().await;
                Err::<checks::Passed<()>, _>(crate::error::Error::new(
                    ErrorCode::Network,
                    say("task.broken"),
                    "the connection broke",
                ))
            };
            checks
                .take_to_its_end(LaunchPart::Files, fails)
                .await
                .map(|()| say("task.broken"))
        }
    };
    let task = bench.core.tasks().start("A launch", launch).unwrap();

    bench.core.tasks().cancel(task);

    assert_eq!(bench.ended(task).state, TaskState::Cancelled);
    let launch = bench.core.launch_of("first").unwrap();
    assert!(states(&launch).contains(&"stopped"), "{launch:?}");
    assert!(!states(&launch).contains(&"failed"), "{launch:?}");
}

/// The loader of the other choice is not there, so a step that went by it would fail.
#[test]
fn a_launch_starts_what_was_set_when_play_was_pressed() {
    let bench = Bench::with_an_instance().signed_in();
    let slow = Answer::file(CLIENT).after(Duration::from_millis(300));
    bench.server.serve("/client.jar", [slow]);
    bench.core.play("first", LaunchWish::default()).unwrap();
    let task = bench.core.tasks().list()[0].id;
    let is_at_the_files = |launch: Launch| states(&launch)[2] == "going";
    bench.waits_until(|| bench.core.launch_of("first").is_some_and(is_at_the_files));

    let fabric = Loader {
        kind: LoaderKind::Fabric,
        version: LOADER.to_owned(),
    };
    let change = InstanceChange::Loader(Some(fabric.clone()));
    bench.core.change_instance("first", change).unwrap();

    assert_eq!(bench.ended(task).state, TaskState::Finished);
    let launch = bench.until_the_game_has_ended();
    assert_eq!(states(&launch), ["done"; 4]);
    let command = launch.command.unwrap();
    assert!(
        command.contains("net.minecraft.client.main.Main"),
        "{command}"
    );
    let now = bench.core.instance("first").unwrap();
    assert_eq!(now.loader, Some(fabric));
}

#[test]
fn a_launch_goes_with_its_instance_and_not_into_a_copy() {
    let bench = Bench::with_an_instance().signed_in();
    bench.play();
    bench.until_the_game_has_ended();
    let this = Running::look(id()).unwrap();
    this.keep(&bench.first()).unwrap();

    let wanted = InstanceCopy {
        name: "Second".to_owned(),
        worlds: true,
    };
    let copy = bench.core.duplicate_instance("first", wanted).unwrap();
    let copied = bench.ended(copy);
    assert_eq!(copied.state, TaskState::Finished);
    assert_eq!(copied.made.as_deref(), Some("second"));
    let second = bench.first().with_file_name("second");
    assert!(second.join("instance.json").is_file());
    assert_eq!(Running::of(&second), None);

    bench.core.delete_instance("second", "").unwrap();
    assert!(bench.core.launch_of("first").is_some());
    let _ = fs::remove_file(bench.first().join(RUNNING));
    bench.core.delete_instance("first", "").unwrap();
    assert_eq!(bench.core.launch_of("first"), None);
}

/// What is made for the start after the checks can go wrong too, as on a full disk.
#[test]
fn a_game_that_cannot_be_got_ready_is_a_failed_step_with_its_reason() {
    let bench = Bench::with_an_instance().signed_in();
    let in_the_way = bench.first().join(".minecraft");
    fs::write(&in_the_way, "").unwrap();

    let (task, launch) = bench.play();

    assert_eq!(states(&launch), ["done"; 4]);
    let LaunchStepState::Failed(error) = &launch.steps[4].state else {
        panic!("{launch:?}");
    };
    assert_eq!(error.code, ErrorCode::Storage);
    assert_eq!(error.message, failure(&task).message);
    assert_eq!(launch.command, None);

    fs::remove_file(in_the_way).unwrap();
    bench.play();
    assert_eq!(seen(&bench.until_the_game_has_ended())[4].1, "done");
}

/// The files that are new, gone or changed.
fn changed(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let is_changed = |name: &&&String| before.get(**name) != after.get(**name);
    names
        .iter()
        .filter(is_changed)
        .map(|name| (*name).clone())
        .collect()
}

/// G1-4: the games of two instances run at the same time, on two versions.
#[test]
fn g1_4_two_instances_share_nothing_a_player_can_change() {
    let bench = Bench::with_an_instance().signed_in();
    let second = bench.first().with_file_name("second");
    fs::create_dir_all(second.join(".minecraft")).unwrap();
    let content = r#"{ "schema": 1, "name": "Second", "game": { "version": "1.5.1", "type": "release" }, "colour": "red" }"#;
    fs::write(second.join("instance.json"), content).unwrap();
    let play = |id: &str| {
        bench.core.play(id, LaunchWish::default()).unwrap();
        let task = bench.core.tasks().list().pop().unwrap().id;
        assert_eq!(bench.ended(task).state, TaskState::Finished);
    };
    let until = |what: &str, is_so: &dyn Fn() -> bool| {
        let began = Instant::now();
        while !is_so() {
            assert!(began.elapsed() < Duration::from_secs(20), "{what}");
            sleep(Duration::from_millis(5));
        }
    };
    let nothing_runs = || bench.core.running_games().is_empty();
    // Whatever is fetched for the two is there, and each has run once.
    play("first");
    play("second");
    until("both have ended", &nothing_runs);
    let everything = bench.folder.path();
    let before = files_below(everything);
    assert!(
        before
            .keys()
            .any(|name| name.starts_with("data/shared/versions/1.5.1/"))
    );

    let does = |world: &str| {
        format!("write options.txt lang:{world}\nwrite saves/{world}/level.dat {world}\nwait\n")
    };
    bench.game_does(&does("one"));
    fs::write(second.join(SCRIPT), does("two")).unwrap();
    play("first");
    play("second");
    let worlds = [
        bench.first().join(".minecraft/saves/one/level.dat"),
        second.join(".minecraft/saves/two/level.dat"),
    ];
    until("both have written", &|| {
        worlds.iter().all(|world| world.is_file())
    });
    let games = bench.core.running_games();
    let shown: Vec<_> = games
        .iter()
        .map(|game| (&*game.name, game.colour))
        .collect();
    let first = Colour::of_folder("first");
    assert_ne!(first, Colour::Red);
    assert_eq!(shown, [("First", first), ("Second", Colour::Red)]);
    for folder in [&bench.first(), &second] {
        fs::write(folder.join(".minecraft/go-on.txt"), "").unwrap();
    }
    until("both have ended", &nothing_runs);

    let after = files_below(everything);
    let of = |id: &str, file: &str| format!("data/instances/{id}/{file}");
    let mut expected = Vec::new();
    for (id, world) in [("first", "one"), ("second", "two")] {
        for file in ["go-on.txt", "options.txt", "stand-in-java.txt"] {
            expected.push(of(id, &format!(".minecraft/{file}")));
        }
        expected.push(of(id, &format!(".minecraft/saves/{world}/level.dat")));
    }
    let mut changes = changed(&before, &after);
    // What the launcher itself writes: when each was played last, and its log.
    let of_the_launcher = [
        "data/logs/launcher.log".to_owned(),
        of("first", "instance.json"),
        of("second", "instance.json"),
    ];
    changes.retain(|name| !of_the_launcher.contains(name));
    expected.sort();
    assert_eq!(changes, expected);

    // While one is played, the other stays byte for byte as it is.
    bench.game_does("write options.txt lang:three\nwrite saves/three/level.dat three\n");
    let rest = files_below(&second);
    play("first");
    until("it has ended", &nothing_runs);
    assert!(
        bench
            .first()
            .join(".minecraft/saves/three/level.dat")
            .is_file()
    );
    assert!(files_below(&second) == rest);
}

#[test]
fn an_instance_starts_with_its_own_folder_and_its_own_window() {
    let bench = Bench::with_an_instance().signed_in();
    bench.play();
    bench.until_the_game_has_ended();
    // Somebody has cleaned up.
    let _ = fs::remove_dir_all(bench.first().join(".minecraft"));

    let command = bench.command("first").unwrap();

    let game = bench.first().join(".minecraft");
    assert_eq!(command.folder, game);
    let store: std::path::PathBuf = bench.in_the_store("").components().collect();
    assert!(command.program.starts_with(store));
    let shown: Vec<&str> = command.arguments.iter().map(|one| one.shown()).collect();
    let main = shown
        .iter()
        .position(|one| *one == "net.minecraft.client.main.Main");
    let (java, options) = shown.split_at(main.unwrap() + 1);
    let resources = game.join("resources");
    let expected = [
        "Notch",
        "token:0:069a79f444e94726a5befca90e38aaf5",
        "--gameDir",
        game.to_str().unwrap(),
        "--assetsDir",
        resources.to_str().unwrap(),
        "${later}",
        "--width",
        "1280",
        "--height",
        "720",
    ];
    assert_eq!(options, expected);
    assert!(resources.join("lang/de_DE.lang").is_file());
    let natives = bench.first().join("natives");
    let path = format!("-Djava.library.path={}", natives.display());
    assert!(java.contains(&path.as_str()), "{java:?}");
    // Nobody has set any memory, so it is what the slider says.
    let memory = bench.core.memory(&MemoryOf::Launcher).unwrap();
    assert_eq!(memory.inherited.value, 3072);
    assert!(java.contains(&"-Xmx3072M"), "{java:?}");
    assert!(natives.join("lwjgl.dll").is_file());
    let class_path = java[java.len() - 2];
    let entries: Vec<_> = std::env::split_paths(class_path).collect();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|entry| entry.is_file()), "{entries:?}");
    assert!(entries[2].ends_with("1.5.2.jar"));
    let log = bench.log();
    assert!(
        log.iter()
            .any(|line| line.contains("${later}, which is not known"))
    );

    let window = InstanceChange::Window(Some(GameWindow::FullScreen));
    bench.core.change_instance("first", window).unwrap();
    let command = bench.command("first").unwrap();
    assert_eq!(command.arguments.last().unwrap().shown(), "--fullscreen");
    // No game opens in a window of nothing.
    for (width, height) in [(0, 900), (900, 0)] {
        let window = InstanceChange::Window(Some(GameWindow::Size { width, height }));
        bench.core.change_instance("first", window).unwrap();
        let command = bench.command("first").unwrap().to_string();
        assert!(command.ends_with("--width 1280 --height 720"), "{command}");
    }
    let gone = bench.command("second").unwrap_err();
    assert_eq!(gone.code, ErrorCode::InvalidInput);
}

#[test]
fn a_command_has_what_the_version_suggests_and_the_window_of_the_launcher() {
    let bench = Bench::with_an_instance().signed_in();
    let mut game = bench.game("1.5.2");
    game["arguments"] =
        json!({ "default-user-jvm": [{ "value": ["-Xss3M", "-XX:+UseSerialGC"] }] });
    // The native code of the bench is no archive.
    game["libraries"].as_array_mut().unwrap().truncate(3);
    bench.mojang_describes(&[game]);
    bench.mojang_has_the_files();
    let settings = r#"{ "schema": 1, "gameWindow": "fullScreen" }"#;
    fs::write(bench.core.data().root().join("launcher.json"), settings).unwrap();
    let (task, _) = bench.play();
    assert_eq!(task.state, TaskState::Finished);

    let command = bench.command("first").unwrap();

    let shown: Vec<&str> = command.arguments.iter().map(|one| one.shown()).collect();
    assert_eq!(shown[..2], ["-Xss3M", "-XX:+UseSerialGC"]);
    assert_eq!(*shown.last().unwrap(), "--fullscreen");
}

#[test]
fn the_preview_of_the_java_options_is_what_the_game_gets() {
    let bench = Bench::with_an_instance().signed_in();
    let mut game = bench.game("1.5.2");
    let options = json!({
        "default-user-jvm": [{ "value": ["-Xss3M", "-XX:+UseSerialGC"] }],
        "jvm": ["-Dmine=no", "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
    });
    game["arguments"] = options;
    // The native code of the bench is no archive.
    game["libraries"].as_array_mut().unwrap().truncate(3);
    bench.mojang_describes(&[game]);
    bench.mojang_has_the_files();
    let settings = r#"{ "schema": 1, "java": { "extraArgs": ["-Dall=1", "-Dnone=1"] } }"#;
    fs::write(bench.core.data().root().join("launcher.json"), settings).unwrap();
    let change = |change| bench.core.change_instance("first", change).unwrap();
    change(InstanceChange::AddJavaOptions(
        "-Dmine=1 -Down=1 -Xmx9G".to_owned(),
    ));
    change(InstanceChange::DropJavaOption("-Dnone=1".to_owned()));
    let runtime = bench.core.tasks().runtime().unwrap();
    let seen = || {
        let asked = bench.core.java_options("first");
        runtime.block_on(asked).unwrap()
    };

    // Before the game is there, nobody knows what its version adds, and Mojang is not asked.
    let before = seen();
    assert_eq!(before.others, Others::NotInstalled);
    let runs: Vec<_> = before.runs.iter().map(|one| one.value.as_str()).collect();
    assert_eq!(runs, ["-Xmx3072M", "-Dall=1", "-Dmine=1", "-Down=1"]);

    bench.play();
    bench.until_the_game_has_ended();

    let now = seen();
    let fates: Vec<_> = now.extra.iter().map(|one| one.fate).collect();
    use crate::java::{
        Collector,
        Fate::{Dropped, Owned, SetAsMemory, Used},
        Others,
    };
    assert_eq!(fates, [Used, Dropped, Owned, Used, SetAsMemory]);
    let runs: Vec<_> = now.runs.iter().map(|one| one.value.as_str()).collect();
    let expected = [
        "-Xss3M",
        "-XX:+UseSerialGC",
        "-Xmx3072M",
        "-Dall=1",
        "-Down=1",
    ];
    assert_eq!(runs, expected);
    let command = bench.command("first").unwrap();
    let shown: Vec<&str> = command.arguments.iter().map(|one| one.shown()).collect();
    assert_eq!(shown[..expected.len()], expected);
    // Behind them those of the game and the launcher, up to the class. The class path is a value.
    let class = shown
        .iter()
        .position(|one| one.starts_with("net.minecraft"));
    let others = &shown[expected.len()..class.unwrap()];
    let others = others.iter().filter(|one| one.starts_with('-')).count();
    assert_eq!(now.others, Others::Known(others.try_into().unwrap()));

    // The Java of this version is too old for it, and the game starts all the same.
    change(InstanceChange::Collector(Some(Collector::Zgc)));
    let gc = seen().gc;
    assert_eq!(
        (gc.set.value, gc.used),
        (Collector::Zgc, Collector::Automatic)
    );
    assert_eq!(gc.missing, [Collector::Zgc]);
    assert_eq!(seen().runs, now.runs);
    // Java 8 would refuse it, in the test before the game as well.
    assert_eq!(bench.play().0.state, TaskState::Finished);
    bench.until_the_game_has_ended();
    let command = bench.command("first").unwrap().to_string();
    assert!(!command.contains("UseZGC"), "{command}");
    // Another one takes the place of the one that Mojang suggests.
    change(InstanceChange::Collector(Some(Collector::G1)));
    let runs = seen().runs;
    let runs: Vec<_> = runs.iter().map(|one| one.value.as_str()).collect();
    assert_eq!(
        runs,
        ["-Xss3M", "-Xmx3072M", "-XX:+UseG1GC", "-Dall=1", "-Down=1"]
    );
    let changed = change(InstanceChange::Collector(None));
    assert_eq!(changed.java.gc, None);

    // A look asks nobody, also when Mojang has something newer or the list is gone.
    let asked = bench.server.requests().len();
    fs::remove_file(
        bench
            .folder
            .path()
            .join("data")
            .join(crate::meta::versions::FILE),
    )
    .unwrap();
    assert_eq!(seen(), now);
    assert_eq!(bench.server.requests().len(), asked);
    // The marks of the store say that it is whole, and this file is damaged since.
    let file = crate::meta::description::kept::file_of(bench.core.data().root(), "1.5.2");
    fs::write(file, "{").unwrap();
    bench.log();
    let unreadable = seen();
    assert_eq!(unreadable.others, Others::Unreadable);
    let is_logged = || format!("{:?}", bench.log()).contains("the Java options of");
    assert!(is_logged());
    seen();
    assert!(!is_logged());
    assert_eq!(unreadable.extra.len(), 5);

    let gone = runtime.block_on(bench.core.java_options("gone"));
    assert_eq!(gone.unwrap_err().code, ErrorCode::InvalidInput);
}

/// A launch that was cancelled too late can do that. The native code that a game has open stays where it is.
#[test]
fn a_game_that_another_launch_started_meanwhile_is_not_started_again() {
    let bench = Bench::with_an_instance().signed_in();
    let is_started = Arc::new(AtomicBool::new(false));
    let client = Answer::file(CLIENT).once(&is_started);
    bench.server.serve("/client.jar", [client]);

    bench.core.play("first", LaunchWish::default()).unwrap();
    let began = Instant::now();
    let at_the_files = |launch: Launch| states(&launch)[2] == "going";
    while !bench.core.launch_of("first").is_some_and(at_the_files) {
        assert!(began.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(5));
    }
    let _game = bench.core.busy.begin("first", InstanceWork::Game);
    is_started.store(true, Ordering::Release);
    let task = bench.ended(bench.core.tasks().list()[0].id);

    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(failure(&task).code, ErrorCode::GameRunning);
    assert_eq!(states(&launch), ["done"; 4]);
    assert_eq!(seen(&launch)[4].1, "failed");
    assert!(!bench.first().join("natives").exists());
}

/// Every text hides the token, so only the game itself can say that it got one.
#[test]
fn the_game_gets_the_token_of_the_session() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("keep command.txt");

    bench.play();
    bench.until_the_game_has_ended();

    let command = fs::read_to_string(bench.first().join(".minecraft/command.txt")).unwrap();
    assert!(
        command.contains(&format!(" Notch token:{TOKEN}:")),
        "{command}"
    );
}

#[test]
fn a_game_is_followed_from_its_start_to_its_end() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("wait\nexit 0");
    let before = crate::instance::one(bench.core.data().root(), "first").unwrap();
    assert_eq!(before.last_played, None);

    let (task, launch) = bench.play();

    assert_eq!(task.stage, "The game has started");
    let game = (LaunchPart::Game, "going", "The game is running".to_owned());
    assert_eq!(seen(&launch)[4], game);
    assert_eq!(launch.exit_code, None);
    let running = bench.core.running_games();
    assert_eq!(running.len(), 1);
    assert_eq!(
        (running[0].instance.as_str(), running[0].name.as_str()),
        ("first", "First")
    );
    assert!(!running[0].stopping);
    let kept = Running::of(&bench.first()).unwrap();
    assert_eq!(kept.started, running[0].since);
    let after = crate::instance::one(bench.core.data().root(), "first").unwrap();
    assert!(after.last_played.unwrap().abs_diff(kept.started as i64) < 60);
    // It is not started twice, and not deleted under the game.
    let again = bench.core.play("first", LaunchWish::default()).unwrap();
    assert_eq!(again, Begun::InTheWay(InstanceWork::Game));
    let kept_from_it = bench.core.delete_instance("first", "").unwrap_err();
    assert_eq!(kept_from_it.code, ErrorCode::GameRunning);

    fs::write(bench.first().join(".minecraft/go-on.txt"), "").unwrap();
    while !bench.core.running_games().is_empty() {
        sleep(Duration::from_millis(5));
    }
    assert_eq!(Running::of(&bench.first()), None);
    let mut log = Vec::new();
    while !log.contains(&"the game of \"first\" has ended: exit code 0".to_owned()) {
        log.extend(bench.log());
    }
    // The press on Play meanwhile began no launch of its own. The log says the end a moment before the steps do.
    let launch = bench.until_the_game_has_ended();
    assert_eq!((seen(&launch)[4].1, launch.exit_code), ("done", Some(0)));
}

#[test]
fn the_exit_code_of_a_game_that_breaks_is_recorded() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("exit 3");

    bench.play();
    let launch = bench.until_the_game_has_ended();

    assert_eq!(launch.exit_code, Some(3));
    assert!(launch.has_started);
    let message = "The game ended with an error (number 3). Try again. If it ends like this again, check the game files.";
    assert_eq!(
        seen(&launch)[4],
        (LaunchPart::Game, "failed", message.to_owned())
    );
    let log = bench.log();
    assert!(
        log.iter()
            .any(|line| line.ends_with("has ended: exit code 3")),
        "{log:?}"
    );
}

#[test]
fn stop_ends_the_game_with_every_process_that_came_from_it() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("child\nwait");
    bench.play();
    let number = bench.first().join(".minecraft/child.txt");
    let child = loop {
        match fs::read_to_string(&number)
            .ok()
            .and_then(|number| number.parse().ok())
        {
            Some(child) => break child,
            None => sleep(Duration::from_millis(5)),
        }
    };
    let child = Running::look(child).unwrap();
    let game = Running::of(&bench.first()).unwrap();

    bench.core.stop_game("first").unwrap();

    let launch = bench.until_the_game_has_ended();
    assert_eq!(seen(&launch)[4].1, "stopped");
    assert_eq!(bench.core.running_games(), []);
    for process in [child, game] {
        let began = Instant::now();
        while Running::look(process.process) == Some(process) {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "{process:?} still runs"
            );
            sleep(Duration::from_millis(5));
        }
    }
    // Stopping what has ended is no mistake.
    bench.core.stop_game("first").unwrap();
}

/// What the game has started may go on after it, and holds what the game wrote into.
#[test]
fn a_game_has_ended_although_a_process_of_it_goes_on() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("child\nsay Last words");
    bench.play();

    let launch = bench.until_the_game_has_ended();

    assert_eq!(seen(&launch)[4].1, "done");
    assert_eq!(bench.core.running_games(), []);
    let log = bench.core.game_log("first", 0).unwrap();
    assert_eq!(log.lines.last().unwrap().text, "Last words");
    let folder = bench.first().join(".minecraft");
    let child = fs::read_to_string(folder.join("child.txt")).unwrap();
    let child = Running::look(child.parse().unwrap()).unwrap();
    fs::write(folder.join("go-on.txt"), "").unwrap();
    // It reads its folder once more before it ends. Without the folder it would go on for two minutes.
    bench.waits_until(|| Running::look(child.process) != Some(child));
}

/// Whoever changes a launch may put an outside text into it: what Java answered, or the name of a mod.
#[test]
fn every_text_of_a_launch_is_filtered() {
    let bench = Bench::with_an_instance();
    let (told, events) = std::sync::mpsc::channel();
    let out = Arc::new(crate::Outlet::to(move |event| {
        let _ = told.send(event);
    }));
    let launches = Arc::new(Launches::new(out));
    let of = crate::busy::ForInstance {
        id: "first".to_owned(),
        work: InstanceWork::Launch,
        project: None,
    };
    let (these, step_done) = (Arc::clone(&launches), std::sync::mpsc::channel());
    let work = move |step: crate::task::Step| {
        drop(these.begin("first", false, LaunchWish::default(), &step));
        these.change("first", |launch| {
            launch.command = Some("java token=abc".to_owned());
            launch.steps[0].text = "text token=abc".into();
            launch.steps[1].state = LaunchStepState::Failed(crate::error::Error::new(
                ErrorCode::Internal,
                "message token=abc",
                "detail token=abc",
            ));
        });
        let _ = step_done.0.send(());
        async { Ok("done".into()) }
    };

    bench.core.tasks().start_for(of, "A launch", work).unwrap();

    step_done.1.recv_timeout(Duration::from_secs(20)).unwrap();
    let kept = launches.of("first").unwrap();
    assert_eq!(kept.command.as_deref(), Some("java token=[removed]"));
    assert_eq!(kept.steps[0].text.to_string(), "text token=[removed]");
    let LaunchStepState::Failed(error) = &kept.steps[1].state else {
        panic!("{kept:?}");
    };
    assert_eq!(error.message.to_string(), "message token=[removed]");
    assert_eq!(error.detail, "detail token=[removed]");
    let last = events.try_iter().last();
    assert_eq!(last, Some(crate::event::Event::Launch(kept)));
}

/// What the player did with the mods while the game ran is done before anybody hears of its end.
#[test]
fn the_mods_change_when_the_game_has_ended() {
    let bench = Bench::with_an_instance().signed_in();
    let mods = bench.first().join(".minecraft/mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("one.jar"), "a mod").unwrap();
    let off = mods.join("one.jar.disabled");
    let change = |change| {
        let file = vec!["one.jar".to_owned()];
        let runtime = bench.core.tasks().runtime().unwrap();
        runtime
            .block_on(bench.core.change_mods("first", file, change))
            .unwrap();
    };
    bench.game_does("wait");
    bench.play();
    change(ModChange::TurnOff);
    assert!(!off.exists());
    bench.core.stop_game("first").unwrap();
    bench.until_the_game_has_ended();
    assert!(off.exists());

    // The launcher was closed when this game ended.
    fs::rename(&off, mods.join("one.jar")).unwrap();
    let game = bench.core.busy.begin("first", InstanceWork::Game).ok();
    change(ModChange::TurnOff);
    drop(game);
    bench.core.find_running_games().unwrap();
    assert!(off.exists());

    // In a copy it has waited for the first start.
    fs::rename(&off, mods.join("one.jar")).unwrap();
    let game = bench.core.busy.begin("first", InstanceWork::Game).ok();
    change(ModChange::TurnOff);
    drop(game);
    bench.play();
    assert!(off.exists());
    bench.core.stop_game("first").unwrap();
    bench.until_the_game_has_ended();
}

#[test]
fn a_launcher_that_starts_again_finds_the_game() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("wait");
    bench.play();
    let (told, events) = std::sync::mpsc::channel();
    // The next launcher, beside the first one, which still has the folder.
    let root = bench.core.data().root();
    let out = Arc::new(crate::Outlet::to(move |event| {
        let _ = told.send(event);
    }));
    let launches = Arc::new(Launches::new(Arc::clone(&out)));
    let busy = Busy::default();
    let next = Arc::new(Games::new(
        out,
        launches,
        busy.clone(),
        Arc::clone(&bench.core.changer),
    ));
    let instance = crate::instance::one(root, "first").unwrap();
    let runtime = bench.core.tasks().runtime().unwrap();
    next.find(&[(instance, bench.first())], runtime);
    assert_eq!(next.list(), bench.core.running_games());
    // Nobody deletes the instance under it.
    let delete = || busy.begin("first", InstanceWork::Delete).err();
    assert_eq!(delete(), Some(InstanceWork::Game));
    // What it writes goes to the first one, so the next one follows its file.
    let logs = bench.first().join(".minecraft").join("logs");
    fs::create_dir_all(&logs).unwrap();
    let write = |text: &str| fs::write(logs.join("latest.log"), text).unwrap();
    write("one\n");
    let last = || {
        next.logs
            .read("first", &bench.first(), 0)
            .lines
            .pop()
            .map(|line| line.text)
    };
    assert_eq!(last().as_deref(), Some("one"));
    write("one\ntwo\n");
    let began = Instant::now();
    while last().as_deref() != Some("two") {
        assert!(began.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(5));
    }

    next.stop("first").unwrap();

    let began = Instant::now();
    while !next.list().is_empty() {
        assert!(began.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(5));
    }
    let counts: Vec<_> = events
        .try_iter()
        .filter_map(|event| match event {
            crate::event::Event::Games(games) => Some(games.len()),
            _ => None,
        })
        .collect();
    assert_eq!(counts, [1, 1, 0]);
    assert_eq!(delete(), None);
}

#[test]
fn the_window_does_not_close_for_a_game_while_something_else_goes_on() {
    use super::{WindowForAGame, window_for_a_game};
    use crate::settings::WhenGameStarts::{Close, KeepOpen, Minimise};

    assert_eq!(window_for_a_game(Close, false), WindowForAGame::Closes);
    assert_eq!(window_for_a_game(Close, true), WindowForAGame::GoesDown);
    assert_eq!(window_for_a_game(Minimise, false), WindowForAGame::GoesDown);
    assert_eq!(window_for_a_game(KeepOpen, false), WindowForAGame::Stays);
}

/// Closing the launcher ends every task, also one of the same instance.
#[test]
fn a_launch_knows_whether_other_work_goes_on() {
    let bench = Bench::with_an_instance();
    let waits = |step: crate::task::Step| async move {
        step.stop().cancelled().await;
        Err(crate::error::Error::cancelled())
    };
    let of = |id: &str, work| crate::busy::ForInstance {
        id: id.to_owned(),
        work,
        project: None,
    };
    let tasks = bench.core.tasks();
    let (give, given) = std::sync::mpsc::channel();
    let launch = move |step: crate::task::Step| {
        let stop = step.stop().clone();
        let _ = give.send(step);
        async move {
            stop.cancelled().await;
            Err(crate::error::Error::cancelled())
        }
    };
    tasks
        .start_for(of("first", InstanceWork::Launch), "Its own launch", launch)
        .unwrap();
    let launch = given.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(!launch.is_beside_others());

    for other in [
        of("second", InstanceWork::Launch),
        of("first", InstanceWork::Mods),
    ] {
        let other = tasks.start_for(other, "A download", waits).unwrap().task();
        assert!(launch.is_beside_others());
        tasks.cancel(other.unwrap());
        bench.ended(other.unwrap());
        assert!(!launch.is_beside_others());
    }

    // A copy belongs to no instance.
    tasks.start("A copy", waits).unwrap();
    assert!(launch.is_beside_others());
}

#[test]
fn a_game_closes_the_launcher_unless_another_task_would_end_with_it() {
    use crate::settings::{SettingChange, WhenGameStarts};
    let bench = Bench::with_an_instance().signed_in();
    let close = SettingChange::WhenGameStarts(WhenGameStarts::Close);
    bench.core.change_setting(close).unwrap();
    bench.game_does("wait");
    let play = || {
        assert_eq!(bench.play().0.state, TaskState::Finished);
        let mut windows = Vec::new();
        bench.waits_until(|| {
            windows.extend(bench.windows());
            !windows.is_empty()
        });
        bench.core.stop_game("first").unwrap();
        bench.until_the_game_has_ended();
        windows
    };

    assert_eq!(play(), [WindowForAGame::Closes]);
    let downloads = |step: crate::task::Step| async move {
        step.stop().cancelled().await;
        Err(crate::error::Error::cancelled())
    };
    bench.core.tasks().start("A download", downloads).unwrap();
    assert_eq!(play(), [WindowForAGame::GoesDown]);
}

#[test]
fn a_launcher_that_went_down_comes_back_only_when_the_game_broke() {
    use crate::settings::{SettingChange, WhenGameStarts};
    let bench = Bench::with_an_instance().signed_in();
    let second = bench.first().with_file_name("second");
    fs::create_dir_all(second.join(".minecraft")).unwrap();
    let content =
        r#"{ "schema": 1, "name": "Second", "game": { "version": "1.5.1", "type": "release" } }"#;
    fs::write(second.join("instance.json"), content).unwrap();
    fs::write(second.join(SCRIPT), "wait").unwrap();
    let wants = |wish| {
        let change = SettingChange::WhenGameStarts(wish);
        bench.core.change_setting(change).unwrap();
    };
    let play = |id: &str| {
        bench.core.play(id, LaunchWish::default()).unwrap();
        let task = bench.core.tasks().list().pop().unwrap().id;
        assert_eq!(bench.ended(task).state, TaskState::Finished);
        bench.windows()
    };
    let go_on = bench.first().join(".minecraft/go-on.txt");
    let ends = || {
        fs::write(&go_on, "").unwrap();
        bench.until_the_game_has_ended();
        // Long enough for a window that must not come.
        sleep(Duration::from_millis(100));
        fs::remove_file(&go_on).unwrap();
        bench.windows()
    };

    wants(WhenGameStarts::Minimise);
    bench.game_does("wait");
    assert_eq!(play("first"), [WindowForAGame::GoesDown]);
    assert_eq!(ends(), []);
    assert_eq!(play("first"), [WindowForAGame::GoesDown]);
    bench.core.stop_game("first").unwrap();
    bench.until_the_game_has_ended();

    bench.game_does("wait\nexit 3");
    assert_eq!(play("first"), [WindowForAGame::GoesDown]);
    assert_eq!(ends(), [WindowForAGame::ComesBack]);
    // Not over another game.
    assert_eq!(play("second"), [WindowForAGame::GoesDown]);
    assert_eq!(play("first"), [WindowForAGame::GoesDown]);
    assert_eq!(ends(), []);
    bench.core.stop_game("second").unwrap();
    bench.waits_until(|| bench.core.running_games().is_empty());

    // A window that did not go down is where the player has put it.
    wants(WhenGameStarts::KeepOpen);
    assert_eq!(play("first"), [WindowForAGame::Stays]);
    assert_eq!(ends(), []);

    // A game that has ended before the window goes down would leave it there.
    bench.core.games.make_way(WhenGameStarts::Minimise, false);
    assert_eq!(bench.windows(), [WindowForAGame::Stays]);
}

/// Counts how often the window of a game is looked for, and has one from the given time on.
fn has_a_window_after(bench: &mut Bench, times: usize) -> Arc<Mutex<Vec<u32>>> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let looks = Arc::clone(&asked);
    bench.core.maximise = Arc::new(move |process| {
        let mut looks = looks.lock().unwrap();
        looks.push(process);
        looks.len() > times
    });
    asked
}

#[test]
fn the_window_of_a_game_is_maximised_as_soon_as_it_is_there() {
    let mut bench = Bench::with_an_instance().signed_in();
    let asked = has_a_window_after(&mut bench, 2);
    bench.game_does("wait");

    assert_eq!(bench.play().0.state, TaskState::Finished);

    let game = Running::of(&bench.first()).unwrap();
    bench.waits_until(|| asked.lock().unwrap().len() == 3);
    // Afterwards it belongs to the player.
    sleep(Duration::from_millis(600));
    assert_eq!(*asked.lock().unwrap(), [game.process; 3]);
    bench.core.stop_game("first").unwrap();
    bench.until_the_game_has_ended();

    // Whoever chose another window gets that one.
    let size = GameWindow::Size {
        width: 1280,
        height: 720,
    };
    let window = InstanceChange::Window(Some(size));
    bench.core.change_instance("first", window).unwrap();
    assert_eq!(bench.play().0.state, TaskState::Finished);
    sleep(Duration::from_millis(600));
    assert_eq!(asked.lock().unwrap().len(), 3);
    bench.core.stop_game("first").unwrap();
}

#[test]
fn the_launcher_closes_when_the_game_has_its_window_and_not_when_it_ended_before() {
    use crate::settings::{SettingChange, WhenGameStarts};
    let mut bench = Bench::with_an_instance().signed_in();
    let close = SettingChange::WhenGameStarts(WhenGameStarts::Close);
    bench.core.change_setting(close).unwrap();
    let asked = has_a_window_after(&mut bench, usize::MAX);
    bench.game_does("wait");

    bench.play();
    bench.waits_until(|| asked.lock().unwrap().len() >= 2);
    bench.core.stop_game("first").unwrap();
    bench.until_the_game_has_ended();
    sleep(Duration::from_millis(600));
    assert_eq!(bench.windows(), []);

    let asked = has_a_window_after(&mut bench, 1);
    bench.play();
    bench.waits_until(|| asked.lock().unwrap().len() == 2);
    let mut windows = Vec::new();
    bench.waits_until(|| {
        windows.extend(bench.windows());
        !windows.is_empty()
    });
    assert_eq!(windows, [WindowForAGame::Closes]);
    bench.core.stop_game("first").unwrap();
}

/// Else the first game would open small, because nobody is there any more who maximises it.
#[test]
fn of_two_games_that_start_the_one_whose_window_comes_last_closes_the_launcher() {
    use crate::settings::{SettingChange, WhenGameStarts};
    let mut bench = Bench::with_an_instance().signed_in();
    let second = bench.first().with_file_name("second");
    fs::create_dir_all(second.join(".minecraft")).unwrap();
    let content =
        r#"{ "schema": 1, "name": "Second", "game": { "version": "1.5.1", "type": "release" } }"#;
    fs::write(second.join("instance.json"), content).unwrap();
    bench.game_does("wait");
    fs::write(second.join(SCRIPT), "wait").unwrap();
    let close = SettingChange::WhenGameStarts(WhenGameStarts::Close);
    bench.core.change_setting(close).unwrap();
    let with_a_window = Arc::new(Mutex::new(Vec::new()));
    let there = Arc::clone(&with_a_window);
    bench.core.maximise = Arc::new(move |process| there.lock().unwrap().contains(&process));
    let play = |id: &str| {
        bench.core.play(id, LaunchWish::default()).unwrap();
        let task = bench.core.tasks().list().pop().unwrap().id;
        assert_eq!(bench.ended(task).state, TaskState::Finished);
    };
    let window_comes = |folder: &Path| {
        let game = Running::of(folder).unwrap();
        with_a_window.lock().unwrap().push(game.process);
        let mut windows = Vec::new();
        bench.waits_until(|| {
            windows.extend(bench.windows());
            !windows.is_empty()
        });
        windows
    };

    play("first");
    play("second");
    assert_eq!(window_comes(&second), [WindowForAGame::GoesDown]);
    assert_eq!(window_comes(&bench.first()), [WindowForAGame::Closes]);

    bench.core.stop_game("first").unwrap();
    bench.core.stop_game("second").unwrap();
}

/// A file that no other program can read or replace while the answer is there, as a virus scanner has it.
fn held(path: &Path) -> fs::File {
    let mut options = fs::File::options();
    options.read(true).write(true).create(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    options.open(path).unwrap()
}

/// `store` waits almost half a second for a file that another program holds. On a thread of the tasks that
/// would hold up every other task.
#[test]
fn a_launch_that_waits_for_a_file_holds_up_no_other_task() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("wait");
    bench.core.tasks().runtime_with(1).unwrap();
    let longest = Arc::new(std::sync::Mutex::new(Duration::ZERO));
    let measured = Arc::clone(&longest);
    let reports = move |step: crate::task::Step| {
        let longest = Arc::clone(&measured);
        async move {
            let mut last = Instant::now();
            while !step.stop().is_cancelled() {
                tokio::time::sleep(Duration::from_millis(5)).await;
                let mut longest = longest.lock().unwrap();
                *longest = longest.max(last.elapsed());
                last = Instant::now();
            }
            Err(crate::error::Error::cancelled())
        }
    };
    let beside = bench.core.tasks().start("Downloading", reports).unwrap();
    let files = [
        held(&bench.core.data().root().join("launcher.json")),
        held(&bench.first().join(RUNNING)),
    ];
    let began = Instant::now();

    let instance = bench.core.play("first", LaunchWish::default()).unwrap();
    let launch = bench.ended(instance.task().unwrap());

    assert_eq!(launch.state, TaskState::Finished);
    // It did wait for them, as long as for two files at least.
    #[cfg(windows)]
    assert!(began.elapsed() > Duration::from_millis(880));
    drop(files);
    fs::write(bench.first().join(".minecraft/go-on.txt"), "").unwrap();
    bench.until_the_game_has_ended();
    bench.core.tasks().cancel(beside);
    let longest = *longest.lock().unwrap();
    assert!(
        longest < Duration::from_millis(400),
        "{longest:?} without a report"
    );
}

/// `running.json` can be held by a virus scanner as well when the game ends.
#[test]
fn the_end_of_a_game_holds_up_nobody_who_asks_for_the_games() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("wait");
    bench.play();
    let record = bench.first().join(RUNNING);
    assert!(record.exists());
    let file = held(&record);
    fs::write(bench.first().join(".minecraft/go-on.txt"), "").unwrap();

    let began = Instant::now();
    let mut longest = Duration::ZERO;
    loop {
        let asked = Instant::now();
        let games = bench.core.running_games();
        longest = longest.max(asked.elapsed());
        if games.is_empty() {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(1));
    }

    assert!(longest < Duration::from_millis(300), "{longest:?}");
    // Nobody could remove it, so there was something to wait for.
    #[cfg(windows)]
    assert!(record.exists());
    drop(file);
}

/// What Java leaves of a crash holds its command line.
#[test]
fn a_crash_of_java_leaves_no_token() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("crash");
    let left = || fs::read_to_string(bench.first().join(JAVA_CRASH)).unwrap();
    let raw = bench.first().join(RAW_JAVA_CRASH);

    bench.play();
    assert_eq!(bench.until_the_game_has_ended().exit_code, Some(1));

    assert!(left().contains(" Notch token:[removed]"), "{}", left());
    assert!(!left().contains(TOKEN));
    assert!(!raw.exists());

    // A game that crashed while no launcher was there.
    fs::write(&raw, format!("java_command: --accessToken {TOKEN} --later")).unwrap();
    bench.core.find_running_games().unwrap();
    assert_eq!(left(), "java_command: --accessToken [removed] --later");
    assert!(!raw.exists());
}

/// The launcher does not hear the end of a game that another one started, and looks for it.
#[test]
fn a_crash_of_a_game_that_was_found_leaves_no_token() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("wait\ncrash");
    bench.play();
    let out = Arc::new(crate::Outlet::to(|_| {}));
    let next = Arc::new(Games::new(
        Arc::clone(&out),
        Arc::new(Launches::new(out)),
        Busy::default(),
        Arc::clone(&bench.core.changer),
    ));
    let instance = crate::instance::one(bench.core.data().root(), "first").unwrap();
    // The first launcher does not look at this one.
    let folder = bench.folder.path().join("beside");
    fs::create_dir_all(&folder).unwrap();
    let game = Running::of(&bench.first()).unwrap();
    game.keep(&folder).unwrap();
    let runtime = bench.core.tasks().runtime().unwrap();
    next.find(&[(instance, folder.clone())], runtime);
    let raw = folder.join(RAW_JAVA_CRASH);
    fs::write(&raw, format!("java_command: --accessToken {TOKEN}")).unwrap();
    let elsewhere = &super::crash_file::elsewhere(&folder, game.process)[0];
    fs::create_dir(elsewhere.parent().unwrap()).unwrap();
    fs::write(elsewhere, format!("{RAW_JAVA_CRASH} --accessToken {TOKEN}")).unwrap();

    fs::write(bench.first().join(".minecraft/go-on.txt"), "").unwrap();

    let began = Instant::now();
    while !next.list().is_empty() {
        assert!(began.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(5));
    }
    assert!(!raw.exists());
    assert!(!elsewhere.exists());
    let left = fs::read_to_string(folder.join(JAVA_CRASH)).unwrap();
    assert_eq!(left, "java-crash.raw --accessToken [removed]");
}

#[test]
fn what_java_wrote_elsewhere_goes_when_its_game_has_ended() {
    let left = |bench: &Bench, process| {
        let files = super::crash_file::elsewhere(&bench.first(), process);
        let text = format!("-XX:ErrorFile=x/{RAW_JAVA_CRASH} --accessToken {TOKEN}");
        for file in &files {
            fs::write(file, &text).unwrap();
        }
        files
    };
    let is_seen_to = |bench: &Bench, files: [std::path::PathBuf; 2]| {
        assert_eq!(files.each_ref().map(|file| file.exists()), [false, false]);
        let kept = bench.first().join(JAVA_CRASH);
        assert!(!fs::read_to_string(&kept).unwrap().contains(TOKEN));
        fs::remove_file(kept).unwrap();
    };
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("wait");
    bench.play();
    let game = Running::of(&bench.first()).unwrap();
    let files = left(&bench, game.process);
    assert_eq!(
        files[0].parent(),
        Some(bench.first().join(".minecraft").as_path())
    );
    assert_eq!(files[1].parent(), Some(std::env::temp_dir().as_path()));

    bench.core.stop_game("first").unwrap();
    bench.until_the_game_has_ended();
    is_seen_to(&bench, files);

    // It ended while no launcher was there: only the record has its number.
    game.keep(&bench.first()).unwrap();
    let files = left(&bench, game.process);
    bench.core.find_running_games().unwrap();
    is_seen_to(&bench, files);
}

#[test]
fn what_java_wrote_elsewhere_and_the_name_of_the_user_do_not_stay() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let game = folder.join(".minecraft");
    fs::create_dir_all(&game).unwrap();
    let out = crate::Outlet::to(|_| {});
    // Java could not write to the place it was given. The file of another program has the same name.
    let ours = game.join("hs_err_pid4711.log");
    let other = game.join("hs_err_pid4712.log");
    let command = format!(
        "-XX:ErrorFile=x/{RAW_JAVA_CRASH} --accessToken {TOKEN}\r\nUSERNAME=Some One\r\nEND"
    );
    fs::write(&ours, command).unwrap();
    fs::write(&other, "of another program").unwrap();

    super::crash_file::see_to(folder, Some(4711), &out);
    super::crash_file::see_to(folder, Some(4712), &out);

    let left = fs::read_to_string(folder.join(JAVA_CRASH)).unwrap();
    let expected = "-XX:ErrorFile=x/java-crash.raw --accessToken [removed]\nUSERNAME=<user>\nEND";
    assert_eq!(left, expected);
    assert!(!ours.exists());
    assert!(other.exists());

    // Nothing can be kept, and the token goes all the same.
    fs::remove_file(folder.join(JAVA_CRASH)).unwrap();
    fs::create_dir(folder.join(JAVA_CRASH)).unwrap();
    let raw = folder.join(RAW_JAVA_CRASH);
    fs::write(&raw, TOKEN).unwrap();
    super::crash_file::see_to(folder, None, &out);
    assert!(!raw.exists());
}

#[cfg(windows)]
#[test]
fn what_java_wrote_goes_although_another_program_looks_at_it() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    fs::create_dir_all(folder.join(".minecraft")).unwrap();
    let raw = folder.join(RAW_JAVA_CRASH);
    let [ours, _] = super::crash_file::elsewhere(folder, 4711);
    let logged = Arc::new(std::sync::Mutex::new(Vec::new()));
    let lines = Arc::clone(&logged);
    let out = crate::Outlet::to(move |event| {
        if let crate::event::Event::Log(line) = event {
            lines.lock().unwrap().push((line.level, line.text));
        }
    });
    // Nobody else reads it meanwhile, or others may read it and not delete it.
    let read_only = |file: &Path| {
        let mut options = fs::File::options();
        std::os::windows::fs::OpenOptionsExt::share_mode(options.read(true), 1);
        options.open(file).unwrap()
    };
    let last = folder.join(JAVA_CRASH);
    for (file, looked_at, open, ms) in [
        (&raw, &raw, held as fn(&Path) -> fs::File, 80),
        (&ours, &ours, held, 80),
        (&raw, &raw, read_only, 80),
        (&ours, &ours, read_only, 80),
        // On a busy computer it takes longer than a file of the launcher is waited for.
        (&raw, &raw, read_only, 900),
        // What is left of the crash before.
        (&raw, &last, held, 80),
    ] {
        // It lets go after a moment.
        fs::write(file, format!("{RAW_JAVA_CRASH} --accessToken {TOKEN}")).unwrap();
        let open = open(looked_at);
        let scanner = std::thread::spawn(move || {
            sleep(Duration::from_millis(ms));
            drop(open);
        });
        super::crash_file::see_to(folder, Some(4711), &out);
        scanner.join().unwrap();
        assert!(!file.exists());
        let kept = fs::read_to_string(folder.join(JAVA_CRASH)).unwrap();
        assert_eq!(kept, "java-crash.raw --accessToken [removed]");
        fs::remove_file(folder.join(JAVA_CRASH)).unwrap();
    }

    // A folder of that name is not from Java. Nobody waits for it, and it stays.
    let began = std::time::Instant::now();
    let folders = [&raw, &ours];
    for folder in folders {
        fs::create_dir(folder).unwrap();
    }
    super::crash_file::see_to(folder, Some(4711), &out);
    assert!(began.elapsed() < Duration::from_secs(2));
    for folder in folders {
        fs::remove_dir(folder).unwrap();
    }

    // A link does not stay, because Java would write to where it leads. What is there does.
    let elsewhere = folder.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("mine.txt"), "mine").unwrap();
    crate::store::link_to(&elsewhere, &raw);
    super::crash_file::see_to(folder, None, &out);
    assert!(fs::symlink_metadata(&raw).is_err());
    assert_eq!(
        fs::read_to_string(elsewhere.join("mine.txt")).unwrap(),
        "mine"
    );

    // It does not let go. The token stays, and the log says so.
    logged.lock().unwrap().clear();
    let began = std::time::Instant::now();
    fs::write(&ours, format!("{RAW_JAVA_CRASH} --accessToken {TOKEN}")).unwrap();
    fs::write(&raw, "").unwrap();
    let _open = [held(&ours), held(&raw)];
    super::crash_file::see_to(folder, Some(4711), &out);
    // Both share the time.
    assert!(began.elapsed() < Duration::from_secs(6));
    let logged = logged.lock().unwrap();
    for expected in [
        "java-crash.raw is still there",
        "hs_err_pid4711.log cannot be read",
    ] {
        let is_said = |(level, line): &(LogLevel, String)| {
            *level == LogLevel::Error && line.contains(expected)
        };
        assert!(logged.iter().any(is_said), "{logged:?}");
    }
}

/// Nobody can read its settings, and its token does not stay either.
#[test]
fn a_crash_in_an_instance_that_cannot_be_used_is_seen_to() {
    let bench = Bench::with_an_instance();
    fs::write(bench.first().join("instance.json"), "{").unwrap();
    let raw = bench.first().join(RAW_JAVA_CRASH);
    fs::write(&raw, format!("--accessToken {TOKEN}")).unwrap();

    bench.core.find_running_games().unwrap();

    assert!(!raw.exists());
}

#[test]
fn a_percent_sign_in_the_place_of_the_crash_file_is_one_for_java_too() {
    let option = super::crash_file::option(Path::new("50%pvp/java-crash.raw"));
    assert_eq!(option, "-XX:ErrorFile=50%%pvp/java-crash.raw");
}

#[test]
fn what_a_game_writes_can_be_read_while_it_runs_and_has_no_token() {
    let bench = Bench::with_an_instance().signed_in();
    bench.game_does("args\ncomplain It is old\nlog WARN a <strange> pack\nwait\nsay Bye");
    bench.play();
    let read = |after: u32, count: usize| {
        let began = Instant::now();
        loop {
            let log = bench.core.game_log("first", after).unwrap();
            if log.lines.len() >= count {
                return log;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "{log:?}");
            sleep(Duration::from_millis(5));
        }
    };

    let log = read(0, 3);

    let has = |wanted: &str, level: LogLevel| {
        let is_it = |line: &GameLogLine| line.text.contains(wanted) && line.level == level;
        assert!(log.lines.iter().any(is_it), "{wanted}: {log:?}");
    };
    has(" Notch token:[removed]:", LogLevel::Info);
    has("It is old", LogLevel::Warning);
    has("a <strange> pack", LogLevel::Warning);
    assert!(!format!("{log:?}").contains(TOKEN));

    fs::write(bench.first().join(".minecraft/go-on.txt"), "").unwrap();
    bench.until_the_game_has_ended();
    assert_eq!(read(log.next, 1).lines[0].text, "Bye");
    // The next game has a log of its own.
    bench.game_does("say Again");
    bench.play();
    bench.until_the_game_has_ended();
    let next = read(log.next + 1, 1);
    assert_eq!(
        (next.lines[0].text.as_str(), next.first),
        ("Again", log.next + 1)
    );
    assert!(bench.core.game_log("../first", 0).is_err());
}

#[test]
fn the_folder_of_the_logs_is_shown() {
    let mut bench = Bench::with_an_instance();
    let refused = bench.core.show_log_folder("first").unwrap_err();
    assert_eq!(
        refused.message,
        "The folder could not be opened. Try again."
    );

    let shown = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&shown);
    bench.core.show_folder = Box::new(move |folder| {
        seen.lock().unwrap().push(folder.to_owned());
        Ok(())
    });
    bench.core.show_log_folder("first").unwrap();
    fs::create_dir_all(bench.first().join(".minecraft/logs")).unwrap();
    bench.core.show_log_folder("first").unwrap();

    let game = bench.first().join(".minecraft");
    assert_eq!(*shown.lock().unwrap(), [game.clone(), game.join("logs")]);
    shown.lock().unwrap().clear();

    // The folder of an instance of which nothing can be read opens as well.
    fs::write(bench.first().join("instance.json"), "{").unwrap();
    bench.core.show_instance_folder("first").unwrap();
    bench.core.show_launcher_log().unwrap();
    let logs = bench.core.data.root().join("logs");
    assert_eq!(*shown.lock().unwrap(), [bench.first(), logs]);
    for outside in ["", "..", "../logs", "first/.."] {
        let refused = bench.core.show_instance_folder(outside).unwrap_err();
        assert_eq!(refused.code, crate::ErrorCode::InvalidInput, "{outside}");
    }
}

#[cfg(debug_assertions)]
#[test]
fn the_demo_starts_without_an_account_and_asks_nobody() {
    let folder = tempfile::tempdir().unwrap();
    let data = crate::store::DataFolder::open(folder.path()).unwrap();
    let outside = crate::Outside {
        demo: true,
        ..Default::default()
    };
    let core = crate::Core::with_outside(data, outside, |_| {});
    let crate::auth::SignIn::SignedIn { player, .. } = core.sign_in_state() else {
        panic!("{:?}", core.sign_in_state());
    };
    assert_eq!(player.name, "Player");
    assert!(core.auth.has_a_player());

    let mut bench = Bench::with_an_instance();
    bench.core.is_demo = true;
    bench.core.auth.plays_a_demo();
    let (task, launch) = bench.play();

    assert_eq!(task.state, TaskState::Finished);
    assert!(launch.command.unwrap().contains(" --demo"));
    let asked = bench.server.requests();
    assert!(asked.iter().all(|request| request.path != "/token"));
    // An ordinary game is no demo.
    let bench = Bench::with_an_instance().signed_in();
    let (_, launch) = bench.play();
    assert!(!launch.command.unwrap().contains("--demo"));
}

#[test]
fn the_java_settings_of_the_instance_and_of_the_launcher_are_in_the_command() {
    let bench = Bench::with_an_instance().signed_in();
    let instance = bench.first().join("instance.json");
    let mut kept: serde_json::Value =
        serde_json::from_slice(&fs::read(&instance).unwrap()).unwrap();
    kept["java"] = serde_json::json!({
        "memoryMb": 3072,
        "extraArgs": ["-Dmine=1", "-Djava.library.path=C:/mine", "-cp", "Mine"],
        "droppedArgs": ["-Dnobody=1"],
    });
    fs::write(&instance, kept.to_string()).unwrap();
    let everywhere = r#"{ "schema": 1, "java": { "memoryMb": 1024, "gc": "g1",
        "extraArgs": ["-Dall=1", "-Dnobody=1"] } }"#;
    fs::write(bench.folder.path().join("data/launcher.json"), everywhere).unwrap();

    let (_, launch) = bench.play();

    let command = launch.command.unwrap();
    let mine = "java -Xmx3072M -XX:+UseG1GC -Dall=1 -Dmine=1 ";
    assert!(command.starts_with(mine), "{command}");
    assert!(!command.contains("C:/mine") && !command.contains("Mine"));
    assert!(command.contains("natives"), "{command}");
}

/// Writes these Java settings into the file of the instance `first`.
fn has_java(bench: &Bench, java: serde_json::Value) {
    let instance = bench.first().join("instance.json");
    let mut kept: serde_json::Value =
        serde_json::from_slice(&fs::read(&instance).unwrap()).unwrap();
    kept["java"] = java;
    fs::write(&instance, kept.to_string()).unwrap();
}

#[test]
fn a_game_gets_what_its_presets_say_about_java() {
    let bench = Bench::with_an_instance().signed_in();
    let root = bench.core.data().root();
    let preset = |id: &str, java: serde_json::Value| {
        let all =
            json!({ "schema": 1, "name": id, "loader": "fabric", "entries": [], "java": java });
        let folder = root.join(crate::preset::FOLDER);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{id}.json")), all.to_string()).unwrap();
    };
    // The Java of this version has no ZGC, and the last option may be anything.
    let heavy = json!({ "memoryMb": 5120, "gc": "zgc", "extraArgs": ["-server", "-Dstrange=1"] });
    preset("heavy", heavy);
    preset(
        "light",
        json!({ "memoryMb": 1024, "extraArgs": ["-XX:+AlwaysPreTouch"] }),
    );
    let applied = ["heavy", "light", "gone"].map(str::to_owned).to_vec();
    crate::instance::set_presets(root, "first", applied).unwrap();
    let begins = || {
        assert_eq!(bench.play().0.state, TaskState::Finished);
        bench.until_the_game_has_ended();
        let command = bench.command("first").unwrap();
        let shown: Vec<String> = command
            .arguments
            .iter()
            .map(|one| one.shown().to_owned())
            .collect();
        shown[..3].to_vec()
    };

    assert_eq!(begins(), ["-Xmx5120M", "-server", "-XX:+AlwaysPreTouch"]);
    // One that cannot be read says nothing, and the log says why. One that is gone is no fault.
    let heavy_file = root.join(crate::preset::FOLDER).join("heavy.json");
    let heavy = fs::read(&heavy_file).unwrap();
    fs::write(&heavy_file, "{").unwrap();
    bench.log();
    assert_eq!(begins()[0], "-Xmx1024M");
    let log = format!("{:?}", bench.log());
    assert!(
        log.contains("the Java settings of the presets") && log.contains("heavy"),
        "{log}"
    );
    assert!(!log.contains("gone"), "{log}");
    // A screen looks again and again, and the log needs it once, until it is another one.
    let runtime = bench.core.tasks().runtime().unwrap();
    let logged = || {
        runtime.block_on(bench.core.java_options("first")).unwrap();
        format!("{:?}", bench.log()).contains("the Java settings of the presets")
    };
    assert!(!logged());
    fs::write(&heavy_file, &heavy).unwrap();
    assert!(!logged());
    fs::write(&heavy_file, "{").unwrap();
    assert!(logged() && !logged());
    fs::write(&heavy_file, heavy).unwrap();
    // The instance follows them as they change, until it says something itself.
    preset(
        "light",
        json!({ "memoryMb": 6144, "extraArgs": ["-XX:+AlwaysPreTouch"] }),
    );
    assert_eq!(begins(), ["-Xmx6144M", "-server", "-XX:+AlwaysPreTouch"]);
    let change = |change| bench.core.change_instance("first", change).unwrap();
    change(InstanceChange::Memory(Some(2048)));
    change(InstanceChange::DropJavaOption("-server".into()));
    assert_eq!(begins()[..2], ["-Xmx2048M", "-XX:+AlwaysPreTouch"]);
    change(InstanceChange::Memory(None));
    assert_eq!(begins()[..2], ["-Xmx6144M", "-XX:+AlwaysPreTouch"]);

    // One that this Java does not take is said for this instance, and the preset keeps it.
    preset("light", json!({ "extraArgs": ["-XX:+ZGenerational"] }));
    let file = root.join(crate::preset::FOLDER).join("light.json");
    let before = fs::read(&file).unwrap();
    let (task, _) = bench.play();
    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::JavaOptionsRefused);
    assert!(
        refused
            .message
            .contains("Java 8 does not know -XX:+ZGenerational."),
        "{refused:?}"
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    change(InstanceChange::DropJavaOption("-XX:+ZGenerational".into()));
    assert_eq!(begins()[0], "-Xmx5120M");
}

#[test]
fn options_that_java_does_not_take_are_said_before_the_game_and_can_be_left_out_once() {
    let bench = Bench::with_an_instance().signed_in();
    has_java(&bench, json!({ "extraArgs": ["-Da=1", "-XX:+Nonsense"] }));

    // Nothing is forgotten by a second press.
    assert_eq!(failure(&bench.play().0).code, ErrorCode::JavaOptionsRefused);
    let (task, launch) = bench.play();

    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::JavaOptionsRefused);
    let why = "Java 8 does not know -XX:+Nonsense. Check how it is written, or remove it.";
    assert_eq!(*refused.message, *why);
    assert_eq!(states(&launch), ["done", "done", "done", "failed"]);
    assert!(!launch.has_started);

    let before = fs::read(bench.first().join("instance.json")).unwrap();
    let (task, launch) = bench.play_as(WITHOUT_OPTIONS);

    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(launch.wish, WITHOUT_OPTIONS);
    assert_eq!(states(&launch)[3], "noted");
    let said = "Java 8 is ready, this time without your extra options";
    assert_eq!(seen(&launch)[3].2, said);
    let command = launch.command.unwrap();
    assert!(command.contains(" -Xmx"), "{command}");
    assert!(!command.contains("-Da=1") && !command.contains("Nonsense"));
    // Nothing is changed by it but the time, so the next start has them again.
    bench.until_the_game_has_ended();
    let options = |file: &[u8]| {
        let kept: serde_json::Value = serde_json::from_slice(file).unwrap();
        kept["java"].clone()
    };
    let after = fs::read(bench.first().join("instance.json")).unwrap();
    assert_eq!(options(&after), options(&before));
    assert_eq!(failure(&bench.play().0).code, ErrorCode::JavaOptionsRefused);
}

#[test]
fn a_java_that_does_not_start_for_another_reason_offers_no_start_without_the_options() {
    let bench = Bench::with_an_instance().signed_in();
    has_java(
        &bench,
        json!({ "memoryMb": 999999, "extraArgs": ["-Da=1"] }),
    );

    let (task, _) = bench.play();

    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::JavaHasNoMemory);
    assert!(
        refused
            .message
            .contains("cannot give the game that much memory")
    );
    // Java would write who the player is into the folder that they may give to somebody.
    assert!(!bench.first().join(".minecraft/hs_err_pid1.log").exists());
}

/// The stand-in for Java writes down what it was tried with.
#[test]
fn options_are_tried_before_a_launch_when_they_have_changed_since_java_started_with_them() {
    let bench = Bench::with_an_instance().signed_in();
    let extra = |more: &str| {
        let waits = "-agentlib:jdwp=transport=dt_socket,suspend=y";
        let extra = [
            "-Dstand-in.note=tries.txt",
            waits,
            "-Xrunjdwp:transport=dt_socket",
            "-XX:+AlwaysPreTouch",
            more,
        ];
        has_java(&bench, json!({ "extraArgs": extra }));
    };
    let tries = || {
        let file = bench.first().join(".minecraft/tries.txt");
        let lines = fs::read_to_string(file).unwrap_or_default();
        lines.lines().map(String::from).collect::<Vec<_>>()
    };
    let play = || {
        assert_eq!(bench.play().0.state, TaskState::Finished);
        bench.until_the_game_has_ended();
    };
    extra("-Da=1");

    play();
    play();
    assert_eq!(tries().len(), 1);
    let tried = &tries()[0];
    assert!(
        tried.starts_with("-Xmx") && tried.contains(" -Da=1 "),
        "{tried}"
    );
    // Neither what would wait for somebody or fill the memory, nor what only a launch knows.
    for not in ["jdwp", "AlwaysPreTouch", "${", "-cp"] {
        assert!(!tried.contains(not), "{tried}");
    }

    extra("-Da=2");
    play();
    play();
    assert_eq!(tries().len(), 2);
    // The player who presses Test wants to see it tried.
    bench.test_java().unwrap();
    assert_eq!(tries().len(), 3);
}

#[test]
fn the_test_says_what_java_makes_of_the_options_as_they_are_now() {
    let bench = Bench::with_an_instance().signed_in();
    let early = bench.test_java().unwrap_err();
    assert_eq!(early.code, ErrorCode::InvalidInput);
    assert!(early.message.starts_with("The game is not installed yet"));
    bench.play();
    bench.until_the_game_has_ended();
    let test = |java: serde_json::Value| {
        has_java(&bench, java);
        let test = bench.test_java().unwrap();
        assert_eq!(test.is_memory, test.text.contains("the slider"));
        (test.accepts, test.starts_without, test.text.to_string())
    };

    let good = test(json!({ "extraArgs": ["-Da=1"] }));
    assert_eq!(good, (true, true, "Java 8 accepts them.".to_owned()));
    let (accepts, _, text) = test(json!({ "extraArgs": ["-XX:MaxPermSize=1G"] }));
    assert!(
        accepts && text.contains("makes no use of -XX:MaxPermSize=1G"),
        "{text}"
    );
    let (accepts, starts_without, text) = test(json!({ "extraArgs": ["-XX:+Nonsense"] }));
    assert!(!accepts && starts_without && text.contains("does not know -XX:+Nonsense"));
    let (accepts, starts_without, _) = test(json!({ "memoryMb": 999999, "extraArgs": ["-Da=1"] }));
    assert!(!accepts && !starts_without);
    // What Java says goes through the same filter as in a launch.
    let refuses = "-Dstand-in.refuse=The file of token=abc is not there";
    let (accepts, _, text) = test(json!({ "extraArgs": [refuses] }));
    assert!(
        !accepts && text.contains("The file of token=[removed]"),
        "{text}"
    );
}

/// Waits for a Java that says no version, and gives its process.
fn hangs(bench: &Bench) -> u32 {
    let file = bench.first().join(".minecraft/hang.txt");
    let number = || fs::read_to_string(&file).ok()?.parse().ok();
    bench.waits_until(|| number().is_some());
    let process = number().unwrap();
    assert!(Running::look(process).is_some());
    process
}

const HANGS: &str = "-Dstand-in.hang=hang.txt";

#[test]
fn a_launch_that_is_stopped_while_java_is_tried_leaves_no_java_behind() {
    let bench = Bench::with_an_instance().signed_in();
    has_java(&bench, json!({ "extraArgs": [HANGS] }));
    let begun = bench.core.play("first", LaunchWish::default()).unwrap();
    let task = begun.task().unwrap();
    let java = hangs(&bench);

    bench.core.tasks().cancel(task);

    assert_eq!(bench.ended(task).state, TaskState::Cancelled);
    assert_eq!(Running::look(java), None);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(states(&launch), ["done", "done", "done", "stopped"]);
}

#[test]
fn a_test_of_java_ends_when_nobody_waits_for_it_and_before_its_instance_is_deleted() {
    let bench = Bench::with_an_instance().signed_in();
    bench.play();
    bench.until_the_game_has_ended();
    has_java(&bench, json!({ "extraArgs": [HANGS] }));
    let while_it_hangs = |ends_it: &dyn Fn(u32)| {
        std::thread::scope(|scope| {
            let test = scope.spawn(|| bench.test_java());
            let java = hangs(&bench);
            assert!(bench.core.busy.goes_on("first", InstanceWork::TestJava));
            ends_it(java);
            assert_eq!(test.join().unwrap().unwrap_err().code, ErrorCode::Cancelled);
            assert_eq!(Running::look(java), None);
            assert!(!bench.core.busy.goes_on("first", InstanceWork::TestJava));
        });
        let _ = fs::remove_file(bench.first().join(".minecraft/hang.txt"));
    };

    while_it_hangs(&|_| bench.core.stop_java_test());
    // The window closes right after this.
    while_it_hangs(&|java| {
        assert!(bench.core.is_testing_java() && !bench.core.asks_before_the_end());
        bench.core.end();
        assert!(!bench.core.is_testing_java());
        assert_eq!(Running::look(java), None);
    });
    // Its folder is the one that Java runs in, and Windows deletes none that a program is in.
    while_it_hangs(&|_| {
        bench.core.delete_instance("first", "").unwrap();
        assert!(!bench.first().exists());
    });

    // Nor does one begin while the instance is deleted.
    let _held = bench.core.busy.begin("second", InstanceWork::Delete);
    let runtime = bench.core.tasks().runtime().unwrap();
    let refused = runtime.block_on(bench.core.test_java_options("second"));
    assert_eq!(refused.unwrap_err().code, ErrorCode::InstanceBusy);
}

/// Makes the instance `first` one of 1.5.2 with Fabric. Nothing of Fabric is in the store.
fn gets_fabric(bench: &Bench) {
    bench.fabric_supports("1.5.2");
    let instance = json!({ "schema": 1, "name": "First",
        "game": { "version": "1.5.2", "type": "release" },
        "loader": { "kind": "fabric", "version": LOADER } });
    fs::write(bench.first().join("instance.json"), instance.to_string()).unwrap();
}

#[test]
fn play_fetches_fabric_when_it_is_not_there() {
    let bench = Bench::with_an_instance().signed_in();
    gets_fabric(&bench);

    let (task, launch) = bench.play();

    assert_eq!(task.state, TaskState::Finished, "{launch:?}");
    let command = launch.command.unwrap();
    assert!(command.contains("KnotClient"), "{command}");
}

#[test]
fn mods_that_do_not_fit_are_said_before_anything_is_fetched() {
    let bench = Bench::with_an_instance().signed_in();
    gets_fabric(&bench);
    let mods = bench.first().join(".minecraft/mods");
    fs::create_dir_all(&mods).unwrap();
    let iris = json!({ "id": "iris", "name": "Iris", "depends": { "minecraft": "1.21" } });
    fs::write(mods.join("iris.jar"), a_mod(&iris.to_string())).unwrap();

    let (task, launch) = bench.play();

    let error = failure(&task);
    assert_eq!(error.code, ErrorCode::ModsDoNotFit);
    let as_expected = ["done", "done", "failed", "waiting", "waiting"];
    assert_eq!(states(&launch), as_expected);
    assert_eq!(launch.steps[2].part, LaunchPart::Mods);
    assert!(
        !bench
            .server
            .requests()
            .iter()
            .any(|one| one.path.contains("client.jar"))
    );

    // The player knows better.
    let begun = bench.core.play("first", DESPITE_MODS).unwrap();
    let task = bench.ended(begun.task().unwrap());
    assert_eq!(task.state, TaskState::Finished);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(states(&launch), ["done", "done", "noted", "done", "done"]);

    // A mod that is off is not checked.
    let ended = Instant::now();
    while !bench.core.running_games().is_empty() {
        assert!(ended.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(5));
    }
    fs::rename(mods.join("iris.jar"), mods.join("iris.jar.disabled")).unwrap();
    let (task, launch) = bench.play();
    assert_eq!(task.state, TaskState::Finished);
    assert_eq!(states(&launch), ["done"; 5]);
}

#[test]
fn a_world_that_another_version_saved_has_a_backup_before_the_game_starts() {
    let bench = Bench::with_an_instance().signed_in();
    let world = bench.first().join(".minecraft/saves/Oakridge");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), whole("The castle", 1000)).unwrap();
    let backups = || {
        let runtime = bench.core.tasks().runtime().unwrap();
        runtime.block_on(bench.core.world_backups("first")).unwrap()
    };

    // A game that nobody started from here has it open.
    let lock = fs::File::create(world.join("session.lock")).unwrap();
    lock.lock().unwrap();
    let (task, launch) = bench.play();
    let error = failure(&task);
    assert_eq!(error.code, ErrorCode::GameRunning);
    assert!(error.message.starts_with("The castle: "), "{error:?}");
    assert_eq!(states(&launch), ["done", "done", "done", "done", "failed"]);
    assert_eq!(launch.steps[4].part, LaunchPart::Worlds);
    assert!(launch.command.is_none() && backups().is_empty());

    // The player can do without.
    let (task, launch) = bench.play_as(WITHOUT_BACKUP);
    assert_eq!(task.state, TaskState::Finished);
    let step = &seen(&launch)[4];
    let without = "Started with worlds that have no backup";
    assert_eq!(*step, (LaunchPart::Worlds, "noted", without.to_owned()));
    assert!(backups().is_empty());
    bench.until_the_game_has_ended();
    drop(lock);

    bench.launches();
    let (_, launch) = bench.play();
    let step = &seen(&launch)[4];
    let done = "Worlds backed up, in case you want them back as they were";
    assert_eq!(*step, (LaunchPart::Worlds, "done", done.to_owned()));
    let made = backups();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].reason, BackupReason::BeforeOtherVersion);
    assert_eq!(made[0].world.as_deref(), Some("Oakridge"));
    // The game has waited for it.
    let on_the_way = bench.launches();
    let is_backing_up = |one: &&Launch| {
        seen(one)
            .iter()
            .any(|(part, state, _)| (*part, *state) == (LaunchPart::Worlds, "going"))
    };
    let at_the_backup = on_the_way.iter().find(is_backing_up).unwrap();
    assert_eq!(seen(at_the_backup)[5].1, "waiting");

    // The world is as it was, and the next start has nothing to do.
    bench.until_the_game_has_ended();
    let (_, launch) = bench.play();
    assert_eq!(states(&launch), ["done"; 4]);
    assert_eq!(backups().len(), 1);
}

#[test]
fn the_backup_of_a_launch_that_has_fetched_the_game_counts_for_itself() {
    let bench = Bench::with_an_instance().signed_in();
    let world = bench.first().join(".minecraft/saves/Oakridge");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), whole("Oakridge", 1000)).unwrap();

    bench.core.play("first", LaunchWish::default()).unwrap();

    let fetches = |task: &Task| task.total_bytes.is_some() && task.part.is_none();
    bench.until("the game is fetched", fetches);
    let backs_up = bench.until("the backup", |task| task.part.is_some());
    assert_eq!(backs_up.part, Some(InstanceWork::BackUpWorld));
    assert_eq!((backs_up.percent, backs_up.total_bytes), (None, None));
    let counts = bench.until("the backup counts", |task| task.percent.is_some());
    assert_eq!(counts.part, Some(InstanceWork::BackUpWorld));
    assert!(counts.total_bytes.is_none() && counts.percent < Some(100));
    let ended = bench.until("the end", |task| task.ended.is_some());
    assert_eq!((ended.state, ended.part), (TaskState::Finished, None));
}

#[test]
fn worlds_have_a_backup_before_the_game_starts_without_a_mod_that_added_to_them() {
    let bench = Bench::with_an_instance().signed_in();
    gets_fabric(&bench);
    let game = bench.first().join(".minecraft");
    let (world, mods) = (game.join("saves/Oakridge"), game.join("mods"));
    fs::create_dir_all(&world).unwrap();
    fs::create_dir_all(&mods).unwrap();
    // Nobody can say which version saved this one.
    fs::write(world.join("level.dat"), "the first day").unwrap();
    let blocks: [(&str, &[u8]); 1] = [("assets/create/blockstates/gear.json", b"{}")];
    let create = a_mod_with(r#"{"id":"create"}"#, &blocks);
    fs::write(mods.join("create.jar"), create).unwrap();
    fs::write(mods.join("sodium.jar"), a_mod(r#"{"id":"sodium"}"#)).unwrap();
    let play_as = |wish: LaunchWish| {
        let (task, _) = bench.play_as(wish);
        assert_eq!(task.state, TaskState::Finished);
        bench.until_the_game_has_ended();
        let runtime = bench.core.tasks().runtime().unwrap();
        let all = runtime.block_on(bench.core.world_backups("first")).unwrap();
        all.iter().map(|one| one.reason).collect::<Vec<_>>()
    };
    let play = || play_as(LaunchWish::default());
    assert_eq!(play(), []);

    // One that adds nothing can go, and so can a file that another one of the same mod follows.
    fs::remove_file(mods.join("sodium.jar")).unwrap();
    fs::rename(mods.join("create.jar"), mods.join("create-2.jar")).unwrap();
    assert_eq!(play(), []);

    let off = mods.join("create-2.jar.disabled");
    fs::rename(mods.join("create-2.jar"), &off).unwrap();
    // A start without the backup is no reason for the next one to forget the mod.
    assert_eq!(play_as(WITHOUT_BACKUP), []);
    assert_eq!(play(), [BackupReason::BeforeModsGone]);

    // It is not gone a second time, before it was there again.
    fs::write(world.join("level.dat"), "the second day").unwrap();
    assert_eq!(play().len(), 1);
    fs::rename(&off, mods.join("create.jar")).unwrap();
    assert_eq!(play().len(), 1);

    // Without the loader no mod is there.
    let vanilla = InstanceChange::Loader(None);
    bench.core.change_instance("first", vanilla).unwrap();
    assert_eq!(play(), [BackupReason::BeforeModsGone; 2]);
}

#[test]
fn after_a_change_of_the_loader_play_fetches_the_new_one() {
    let bench = Bench::with_an_instance().signed_in();
    gets_fabric(&bench);
    let older = Loader {
        kind: LoaderKind::Fabric,
        version: "0.19.3".to_owned(),
    };
    let changed = bench
        .core
        .change_instance("first", InstanceChange::Loader(Some(older)));
    assert!(!changed.unwrap().installed);
    // Fabric does not have it, and the player reads what helps.
    let (task, _) = bench.play();
    let error = failure(&task);
    let helps = say("fabric.unknown").to_string();
    assert!(error.message.to_string().starts_with(&helps), "{error:?}");

    let usual = Loader {
        kind: LoaderKind::Fabric,
        version: LOADER.to_owned(),
    };
    bench
        .core
        .change_instance("first", InstanceChange::Loader(Some(usual)))
        .unwrap();
    let (task, launch) = bench.play();
    assert_eq!(task.state, TaskState::Finished, "{launch:?}");
    assert!(bench.core.instances().unwrap().all[0].installed);
}

#[test]
fn without_fabric_the_game_starts_as_vanilla() {
    let bench = Bench::with_an_instance().signed_in();
    gets_fabric(&bench);
    assert_eq!(bench.play().0.state, TaskState::Finished);
    // Play leads to a game that still runs, and starts none.
    bench.until_the_game_has_ended();

    let vanilla = InstanceChange::Loader(None);
    bench.core.change_instance("first", vanilla).unwrap();
    let (task, launch) = bench.play();
    assert_eq!(task.state, TaskState::Finished, "{launch:?}");
    let command = launch.command.unwrap();
    assert!(!command.contains("KnotClient"), "{command}");
}

#[test]
fn after_a_wrong_hash_from_fabrics_server_play_works_the_next_time() {
    let bench = Bench::with_an_instance().signed_in();
    gets_fabric(&bench);
    let hash = |content: &[u8]| Answer::status(200).body(sha1_of(content));
    let path = format!("/maven/{LOADER_PATH}.sha1");
    let hashes = [hash(b"another file"), hash(THE_LOADER)];
    bench.server.serve(&path, hashes);

    assert_eq!(failure(&bench.play().0).code, ErrorCode::WrongContent);

    let (task, launch) = bench.play();
    assert_eq!(task.state, TaskState::Finished, "{launch:?}");
}

#[test]
fn a_newer_java_that_is_of_no_use_does_not_keep_the_player_from_a_game_with_fabric() {
    const NEWER: &str = "8u60-newer";
    for answer in [Answer::status(503), Answer::file("something else")] {
        let bench = Bench::with_an_instance().signed_in();
        gets_fabric(&bench);
        assert_eq!(bench.play().0.state, TaskState::Finished);
        fs::remove_file(bench.folder.path().join("data/cache/java-runtimes.json")).unwrap();
        bench.mojang_has_java(&[(OLD_JAVA, NEWER)]);
        let program = format!("/java/{NEWER}/{}", java_files(NEWER)[0].0);
        bench.server.serve(&program, [answer]);

        for _ in 0..2 {
            bench.until_the_game_has_ended();
            let (task, launch) = bench.play();
            assert_eq!(task.state, TaskState::Finished, "{launch:?}");
        }
        assert!(!bench.server.requests_for(&program).is_empty());
    }
}

#[test]
fn a_game_with_fabric_starts_with_fabrics_class_and_says_so_as_its_version() {
    let bench = Bench::with_an_instance();
    let mut game = bench.game("1.5.2");
    game["minecraftArguments"] = json!("--version ${version_name}");
    // The native code of the bench is no archive.
    game["libraries"].as_array_mut().unwrap().truncate(3);
    bench.mojang_describes(&[game]);
    bench.mojang_has_the_files();
    gets_fabric(&bench);
    let begun = bench.core.verify_instance("first").unwrap();
    let ended = bench.ended(begun.task().unwrap());
    assert_eq!(ended.state, TaskState::Finished);

    let command = bench.command("first").unwrap();

    let shown: Vec<&str> = command.arguments.iter().map(|one| one.shown()).collect();
    let class_path = shown.iter().position(|one| *one == "-cp").unwrap() + 1;
    let after = [
        "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "--version",
        "fabric-loader-0.20.1-1.5.2",
    ];
    assert_eq!(shown[class_path + 1..][..3], after);
    // Fabric's libraries come first, and the game itself is Mojang's.
    let files = shown[class_path];
    let places = [
        "tiny-remapper-1.jar",
        "fabric-loader-0.20.1.jar",
        "asm-9.6.jar",
        "1.5.2.jar",
    ];
    let places = places.map(|file| {
        files
            .find(file)
            .unwrap_or_else(|| panic!("{file}: {files}"))
    });
    assert!(places.is_sorted(), "{files}");
}
