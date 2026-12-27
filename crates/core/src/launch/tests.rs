use std::fs;
use std::path::Path;
use std::process::id;
use std::time::Duration;

use mc_launcher_test_server::Answer;
use serde_json::json;

use super::running::Running;
use super::*;
use crate::error::ErrorCode;
use crate::install::tests::{BROKEN_BUILD, Bench, CLIENT, LOST_BUILD, OLD_JAVA, failure};
use crate::instance::{InstanceChange, InstanceCopy};
use crate::task::{InstanceWork, Task, TaskState};

const ID: &str = "069a79f444e94726a5befca90e38aaf5";
const TOKEN: &str = "a-token-that-nobody-reads";

const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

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

fn states(launch: &Launch) -> Vec<&'static str> {
    seen(launch).iter().map(|(_, state, _)| *state).collect()
}

impl Bench {
    fn signed_in(self) -> Self {
        self.core.auth.takes_in(ID, "Notch", TOKEN, A_DAY);
        self
    }

    /// Presses Play and waits for what comes of it.
    fn play(&self) -> (Task, Launch) {
        self.core.play("first").unwrap();
        let task = self.core.tasks().list().pop().unwrap();
        let ended = match task.ended {
            Some(_) => task,
            None => self.ended(task.id),
        };
        (ended, self.core.launch_of("first").unwrap())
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
        runtime.block_on(launcher.command(id, &player))
    }
}

#[test]
fn play_checks_everything_and_fetches_the_game_first() {
    let bench = Bench::with_an_instance().signed_in();
    let slow = Answer::file(CLIENT).after(Duration::from_millis(200));
    bench.server.serve("/client.jar", [slow]);

    bench.core.play("first").unwrap();
    // A second press while it goes on begins nothing.
    bench.core.play("first").unwrap();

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
        done(
            LaunchPart::Game,
            "The game is ready. Starting it comes with a later version of MC Launcher.",
        ),
    ];
    assert_eq!(seen(&launch), expected);

    // The screen follows each step, and nothing it gets has the token.
    let on_the_way = bench.launches();
    assert_eq!(states(&on_the_way[0]), ["waiting"; 5]);
    let texts = |launch: &Launch| seen(launch).into_iter().map(|(.., text)| text);
    let ahead: Vec<String> = texts(&on_the_way[0]).collect();
    let questions = [
        "Checking whether the game is running",
        "Checking your sign-in",
        "Checking the game files",
        "Checking Java",
        "Getting the game ready to start",
    ];
    assert_eq!(ahead, questions);
    let at_the_files = ["done", "done", "going", "waiting", "waiting"];
    assert!(on_the_way.iter().any(|one| states(one) == at_the_files));
    assert_eq!(on_the_way.last(), Some(&launch));
    assert!(!format!("{on_the_way:?}{:?}", bench.log()).contains(TOKEN));
    let command = launch.command.unwrap();
    assert!(command.starts_with("java "), "{command}");
    assert!(command.contains(" -cp ... net.minecraft.client.main.Main Notch token:[secret]:"));

    // The next time everything is there.
    let (_, launch) = bench.play();
    let files = "Game files checked, nothing was missing";
    assert_eq!(seen(&launch)[2], done(LaunchPart::Files, files));
}

#[test]
fn only_an_instance_that_is_there_can_be_played() {
    let bench = Bench::with_an_instance().signed_in();

    for gone in ["second", "../instances/first", ""] {
        let error = bench.core.play(gone).unwrap_err();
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
    assert_eq!(
        states(&launch),
        ["failed", "waiting", "waiting", "waiting", "waiting"]
    );
    assert_eq!(seen(&launch)[0].2, *refused.message);
    assert_eq!(launch.command, None);
    assert_eq!(bench.server.requests().len(), 0);

    // Retry looks again.
    fs::remove_file(bench.first().join(RUNNING)).unwrap();
    bench.core.tasks().retry(task.id).unwrap();
    assert_eq!(bench.ended(task.id).state, TaskState::Finished);
    assert_eq!(states(&bench.core.launch_of("first").unwrap()), ["done"; 5]);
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
    assert_eq!(states(&launch), ["done", "noted", "done", "done", "done"]);
    assert_eq!(seen(&launch)[1].2, notice);

    // The player signs out between the press and the check.
    auth.sign_out().unwrap();
    bench.core.play_signed_in("first").unwrap();
    let task = bench.core.tasks().list().pop().unwrap();
    let task = bench.ended(task.id);

    assert_eq!(failure(&task).code, ErrorCode::SignIn);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(
        states(&launch),
        ["done", "failed", "waiting", "waiting", "waiting"]
    );
}

#[test]
fn files_that_do_not_come_and_a_java_that_does_not_start_are_named() {
    let bench = Bench::with_an_instance().signed_in();
    bench.server.serve("/client.jar", [Answer::status(404)]);

    let (task, launch) = bench.play();

    assert_eq!(failure(&task).code, ErrorCode::Unavailable);
    assert_eq!(
        states(&launch),
        ["done", "done", "failed", "waiting", "waiting"]
    );

    bench.server.serve("/client.jar", [Answer::file(CLIENT)]);
    fs::remove_file(bench.folder.path().join("data/cache/java-runtimes.json")).unwrap();
    bench.mojang_has_java(&[(OLD_JAVA, BROKEN_BUILD)]);
    bench.log();

    let (task, launch) = bench.play();

    let refused = failure(&task);
    assert_eq!(refused.code, ErrorCode::JavaDoesNotStart);
    assert_eq!(
        states(&launch),
        ["done", "done", "done", "failed", "waiting"]
    );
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
    assert_eq!(states(&launch)[3..], ["failed", "waiting"]);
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

#[test]
fn a_launch_that_is_stopped_says_where_and_the_next_one_begins_anew() {
    let bench = Bench::with_an_instance().signed_in();
    let never = Answer::file(CLIENT).stall_after(4);
    bench.server.serve("/client.jar", [never]);
    bench.core.play("first").unwrap();
    let task = bench.core.tasks().list()[0].id;
    let at_the_files = |launch: &Launch| states(launch)[2] == "going";
    while !bench.launches().iter().any(at_the_files) {
        std::thread::sleep(Duration::from_millis(5));
    }

    bench.core.tasks().cancel(task);

    assert_eq!(bench.ended(task).state, TaskState::Cancelled);
    let launch = bench.core.launch_of("first").unwrap();
    assert_eq!(
        states(&launch),
        ["done", "done", "stopped", "waiting", "waiting"]
    );

    bench.server.serve("/client.jar", [Answer::file(CLIENT)]);
    assert_eq!(states(&bench.play().1), ["done"; 5]);
}

#[test]
fn a_launch_goes_with_its_instance_and_not_into_a_copy() {
    let bench = Bench::with_an_instance().signed_in();
    bench.play();
    let this = Running::look(id()).unwrap();
    this.keep(&bench.first()).unwrap();

    let wanted = InstanceCopy {
        name: "Second".to_owned(),
        worlds: true,
    };
    let copy = bench.core.duplicate_instance("first", wanted).unwrap();
    assert_eq!(bench.ended(copy).state, TaskState::Finished);
    let second = bench.first().with_file_name("second");
    assert!(second.join("instance.json").is_file());
    assert_eq!(Running::of(&second), None);

    bench.core.delete_instance("second", "").unwrap();
    assert!(bench.core.launch_of("first").is_some());
    fs::remove_file(bench.first().join(RUNNING)).unwrap();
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

    assert_eq!(states(&launch), ["done", "done", "done", "done", "failed"]);
    let LaunchStepState::Failed(error) = &launch.steps[4].state else {
        unreachable!();
    };
    assert_eq!(error.code, ErrorCode::Storage);
    assert_eq!(error.message, failure(&task).message);
    assert_eq!(launch.command, None);

    fs::remove_file(in_the_way).unwrap();
    assert_eq!(states(&bench.play().1), ["done"; 5]);
}

#[test]
fn an_instance_starts_with_its_own_folder_and_its_own_window() {
    let bench = Bench::with_an_instance().signed_in();
    bench.play();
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
    let gone = bench.command("second").unwrap_err();
    assert_eq!(gone.code, ErrorCode::InvalidInput);
}

#[test]
fn a_command_has_what_the_version_suggests_and_the_window_of_the_launcher() {
    let bench = Bench::with_an_instance().signed_in();
    let mut game = bench.game("1.5.2");
    game["arguments"] = json!({ "default-user-jvm": [{ "value": ["-Xss3M", "-XX:+UseZGC"] }] });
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
    assert_eq!(shown[..2], ["-Xss3M", "-XX:+UseZGC"]);
    assert_eq!(*shown.last().unwrap(), "--fullscreen");
}
