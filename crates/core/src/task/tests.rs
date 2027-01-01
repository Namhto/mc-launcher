//! The tasks, with work that the tests make up and with real downloads from the local test server.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use mc_launcher_test_server::{Answer, Server};
use sha1::{Digest, Sha1};
use tempfile::TempDir;

use super::*;
use crate::busy::InstanceWork;
use crate::event::LogLine;
use crate::net::{Download, Expected, Net, Settings};

fn of(instance: &str) -> ForInstance {
    ForInstance {
        id: instance.to_owned(),
        work: InstanceWork::Install,
        project: None,
    }
}

const TOO_LONG: Duration = Duration::from_secs(20);

struct Bench {
    tasks: Tasks,
    busy: Busy,
    events: Receiver<Event>,
    folder: TempDir,
    net: Net,
}

impl Bench {
    fn new() -> Self {
        Self::with_tick(Duration::from_millis(5))
    }

    /// A bench whose tasks are looked at for new numbers this often.
    fn with_tick(tick: Duration) -> Self {
        let (sender, events) = mpsc::channel();
        let out = Arc::new(Outlet::to(move |event| {
            // Nobody listens once the test has ended.
            let _ = sender.send(event);
        }));
        let folder = tempfile::tempdir().unwrap();
        let settings = Settings {
            tries: 2,
            first_pause: Duration::from_millis(10),
            longest_pause: Duration::from_millis(20),
            http_to_this_computer: true,
            ..Settings::default()
        };
        let net = Net::new(folder.path().join("partials"), settings, |_, _| {}).unwrap();
        let busy = Busy::default();
        Self {
            tasks: Tasks::new(out, tick, busy.clone()),
            busy,
            events,
            folder,
            net,
        }
    }

    /// The next event, whatever it is.
    fn next(&self) -> Event {
        self.events.recv_timeout(TOO_LONG).expect("an event comes")
    }

    /// The next state of a task that fits, leaving out the ones before it.
    fn until(&self, what: &str, fits: impl Fn(&Task) -> bool) -> Task {
        let began = Instant::now();
        loop {
            assert!(began.elapsed() < TOO_LONG, "waited too long for: {what}");
            if let Event::Task(task) = self.next()
                && fits(&task)
            {
                return task;
            }
        }
    }

    fn ended(&self, id: u32) -> Task {
        self.until("the task ends", |task| {
            task.id == id && !task.state.is_going()
        })
    }

    /// Every event that has come so far.
    fn so_far(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    /// A download of this content from this path of the server, as a task.
    fn fetch(&self, server: &Server, path: &str, content: &[u8]) -> (u32, PathBuf) {
        let file = Download {
            url: server.url(path),
            target: self.folder.path().join("files").join(&path[1..]),
            expected: Expected::sha1(content.len() as u64, &sha1_of(content)).unwrap(),
        };
        let target = file.target.clone();
        let net = self.net.clone();
        let id = self.tasks.start(format!("Getting {path}"), move |step| {
            let (net, file) = (net.clone(), file.clone());
            async move {
                step.stage("Downloading");
                net.download(&file, step.transfer(), step.stop()).await?;
                Ok("Downloaded and checked".into())
            }
        });
        (id.unwrap(), target)
    }

    fn partials(&self) -> Vec<String> {
        names_in(&self.folder.path().join("partials"))
    }
}

fn sha1_of(content: &[u8]) -> String {
    Sha1::digest(content)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn some_bytes(length: usize, seed: u8) -> Vec<u8> {
    (0..length)
        .map(|place| (place as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

/// Work that goes on until it is stopped, and then says that it was.
async fn until_stopped(step: Step) -> Result<Text> {
    step.stop().cancelled().await;
    Err(cancelled())
}

/// Every event up to the one that says that a task has ended.
fn up_to_the_end(bench: &Bench) -> Vec<Event> {
    let mut events = Vec::new();
    loop {
        let event = bench.next();
        let ended = matches!(&event, Event::Task(task) if task.ended.is_some());
        events.push(event);
        if ended {
            return events;
        }
    }
}

fn cancelled() -> Error {
    Error::new(ErrorCode::Cancelled, "The work was cancelled.", "by a test")
}

#[test]
fn a_task_says_what_it_is_doing_how_far_it_is_and_what_came_of_it() {
    let bench = Bench::new();

    let id = bench
        .tasks
        .start("Backup of Oakridge", |step| async move {
            step.stage("Copying the world");
            step.percent(40);
            step.stage("Packing");
            step.percent(250);
            Ok("1.4 GB, kept in the instance".into())
        })
        .unwrap();
    let last = bench.ended(id);

    assert_eq!(id, 1);
    assert_eq!(last.title, "Backup of Oakridge");
    assert_eq!(last.state, TaskState::Finished);
    assert_eq!(last.stage, "1.4 GB, kept in the instance");
    assert_eq!(last.percent, Some(100));
    assert!(last.ended.is_some_and(|ended| ended > 1_700_000_000));
    assert_eq!(bench.tasks.list(), [last]);
}

#[test]
fn every_change_of_a_task_is_an_event_with_the_whole_task_in_order() {
    let (sender, events) = mpsc::channel();
    let tasks = Tasks::new(
        Arc::new(Outlet::to(move |event| {
            let _ = sender.send(event);
        })),
        // No tick comes in between.
        Duration::from_secs(3600),
        Busy::default(),
    );

    tasks
        .start("Backup", |step| async move {
            step.stage("Copying");
            step.percent(40);
            // Saying the same again is no change.
            step.stage("Copying");
            step.percent(40);
            Ok("Done".into())
        })
        .unwrap();
    let mut seen = Vec::new();
    loop {
        let Event::Task(task) = events.recv_timeout(TOO_LONG).unwrap() else {
            panic!("only the task has something to say");
        };
        let ended = task.ended.is_some();
        seen.push((task.state, task.stage, task.percent));
        if ended {
            break;
        }
    }

    let running = TaskState::Running;
    assert_eq!(
        seen,
        [
            (running.clone(), "".into(), None),
            (running.clone(), "Copying".into(), None),
            (running, "Copying".into(), Some(40)),
            (TaskState::Finished, "Done".into(), Some(100)),
        ]
    );
}

#[test]
fn a_download_reports_its_bytes_and_cancel_leaves_no_file_behind() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(200_000, 1);
    server.serve(
        "/game.jar",
        [Answer::file(content.clone()).stall_after(80_000)],
    );

    let (id, target) = bench.fetch(&server, "/game.jar", &content);
    let halfway = bench.until("80 000 bytes are there", |task| {
        task.done_bytes == Some(80_000)
    });

    assert_eq!(halfway.state, TaskState::Running);
    assert_eq!(halfway.stage, "Downloading");
    assert_eq!(halfway.total_bytes, Some(200_000));
    assert_eq!(halfway.percent, Some(40));
    assert_eq!(bench.partials().len(), 1);

    bench.tasks.cancel(id);
    let mut after = Vec::new();
    while after.last().is_none_or(|task: &Task| task.ended.is_none()) {
        if let Event::Task(task) = bench.next() {
            after.push(task);
        }
    }

    // One event says that the task is being cancelled, and one that it is.
    let last = after.pop().unwrap();
    assert_eq!(
        after,
        [Task {
            state: TaskState::Cancelling,
            ..halfway
        }]
    );
    assert_eq!(last.state, TaskState::Cancelled);
    assert_eq!(last.stage, "");
    assert_eq!(
        (last.percent, last.done_bytes, last.total_bytes),
        (None, None, None)
    );
    assert!(last.ended.is_some());
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert!(!target.exists());
    assert_eq!(bench.tasks.list(), [last]);
}

#[test]
fn the_bytes_of_a_task_are_not_read_while_it_is_being_cancelled() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(200_000, 1);
    server.serve(
        "/game.jar",
        [Answer::file(content.clone()).stall_after(80_000)],
    );
    let file = Download {
        url: server.url("/game.jar"),
        target: bench.folder.path().join("files/game.jar"),
        expected: Expected::sha1(200_000, &sha1_of(&content)).unwrap(),
    };
    let net = bench.net.clone();

    let id = bench
        .tasks
        .start("Getting the game", move |step| {
            let (net, file) = (net.clone(), file.clone());
            async move {
                let fetched = net.download(&file, step.transfer(), step.stop()).await;
                // The unfinished file is gone and its bytes are counted back. The work takes a
                // while longer, in which many ticks come.
                tokio::time::sleep(Duration::from_millis(100)).await;
                fetched.map(|()| Text::default())
            }
        })
        .unwrap();
    bench.until("80 000 bytes are there", |task| {
        task.done_bytes == Some(80_000)
    });
    bench.tasks.cancel(id);
    let events = up_to_the_end(&bench);

    // Nothing was said in between: the numbers going back to nothing are no news for the player.
    let said: Vec<_> = events
        .iter()
        .map(|event| match event {
            Event::Task(task) => (&task.state, task.done_bytes),
            other => panic!("only the task has something to say: {other:?}"),
        })
        .collect();
    assert_eq!(
        said,
        [
            (&TaskState::Cancelling, Some(80_000)),
            (&TaskState::Cancelled, None)
        ]
    );
}

#[test]
fn a_task_that_is_being_cancelled_hears_no_stage_and_no_percent() {
    let bench = Bench::new();
    let id = bench
        .tasks
        .start("Backup", |step| async move {
            step.stage("Copying the world");
            step.percent(40);
            step.stop().cancelled().await;
            step.stage("Removing the copy");
            step.percent(90);
            Err(cancelled())
        })
        .unwrap();
    let copying = bench.until("it copies", |task| task.percent == Some(40));
    bench.tasks.cancel(id);

    let events = up_to_the_end(&bench);

    let Event::Task(cancelling) = &events[0] else {
        panic!("only the task has something to say: {events:?}");
    };
    let expected = Task {
        state: TaskState::Cancelling,
        ..copying
    };
    assert_eq!(*cancelling, expected);
    // The next one is its end.
    assert_eq!(events.len(), 2, "{events:?}");
}

#[test]
fn an_instance_has_one_task_at_a_time_and_a_new_try_replaces_a_failed_one() {
    let bench = Bench::new();
    let (go_on, asked) = mpsc::channel::<bool>();
    let asked = Arc::new(Mutex::new(asked));
    let begin = |instance: &str| {
        let asked = Arc::clone(&asked);
        let work = move |_| {
            let asked = Arc::clone(&asked);
            async move {
                let works = crate::store::apart(move || asked.lock().unwrap().recv().unwrap());
                if works.await.unwrap() {
                    return Ok(Text::default());
                }
                Err(Error::new(ErrorCode::Network, "no answer", ""))
            }
        };
        bench
            .tasks
            .start_for(of(instance), "Download", work)
            .unwrap()
    };

    let first = begin("survival").task().unwrap();
    assert_eq!(begin("survival"), Begun::InTheWay(InstanceWork::Install));
    assert_eq!(bench.tasks.list()[0].instance, Some(of("survival")));
    let other = begin("pvp").task().unwrap();
    assert_ne!(other, first);
    go_on.send(false).unwrap();
    go_on.send(false).unwrap();
    bench.ended(first);
    let left = || {
        bench
            .tasks
            .list()
            .iter()
            .map(|task| task.id)
            .collect::<Vec<_>>()
    };
    let began = Instant::now();
    while bench.tasks.list().iter().any(|task| task.ended.is_none()) {
        assert!(began.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2));
    }

    let second = begin("survival").task().unwrap();
    assert_eq!(left(), [other, second]);
    go_on.send(true).unwrap();
    bench.ended(second);
    // One that finished stays in the list, and a retry keeps the instance.
    let third = begin("survival").task().unwrap();
    assert_eq!(left(), [other, second, third]);
    go_on.send(true).unwrap();
    bench.ended(third);
    bench.tasks.retry(other).unwrap();
    assert_eq!(bench.tasks.list()[0].instance, Some(of("pvp")));
    assert_eq!(begin("pvp"), Begun::InTheWay(InstanceWork::Install));
    go_on.send(true).unwrap();
}

#[test]
fn resource_packs_and_the_game_leave_what_failed_of_the_other() {
    let bench = Bench::new();
    let fail = |work| {
        let fails = |_| async { Err(Error::new(ErrorCode::Network, "no answer", "")) };
        let of = ForInstance {
            work,
            ..of("survival")
        };
        let begun = bench.tasks.start_for(of, "Work", fails).unwrap();
        let id = begun.task().unwrap();
        bench.ended(id);
        id
    };
    let left = || {
        let left = bench.tasks.list();
        left.iter().map(|task| task.id).collect::<Vec<_>>()
    };

    let install = fail(InstanceWork::Install);
    let packs = fail(InstanceWork::Packs);
    assert_eq!(left(), [install, packs]);
    let update = fail(InstanceWork::UpdatePacks);
    assert_eq!(left(), [install, update]);
    let again = fail(InstanceWork::Packs);
    assert_eq!(left(), [install, again]);
    let launch = fail(InstanceWork::Launch);
    assert_eq!(left(), [again, launch]);
    // Shader packs take the place of shader packs.
    let shaders = fail(InstanceWork::Shaders);
    assert_eq!(left(), [again, launch, shaders]);
    let update = fail(InstanceWork::UpdateShaders);
    assert_eq!(left(), [again, launch, update]);
}

#[test]
fn nothing_goes_on_for_an_instance_that_is_gone() {
    let bench = Bench::new();
    let waits = |step: Step| async move {
        step.stop().cancelled().await;
        Err(Error::cancelled())
    };
    let fails = |_| async { Err(Error::new(ErrorCode::Network, "no answer", "")) };
    let begin = |instance: &str| {
        bench
            .tasks
            .start_for(of(instance), "Download", waits)
            .unwrap()
            .task()
            .unwrap()
    };
    let failed = bench
        .tasks
        .start_for(of("creative"), "Download", fails)
        .unwrap()
        .task()
        .unwrap();
    bench.ended(failed);
    let (gone, stays) = (begin("survival"), begin("pvp"));

    bench.tasks.end_for("survival");
    bench.tasks.end_for("creative");

    bench.ended(gone);
    let left: Vec<_> = bench
        .tasks
        .list()
        .iter()
        .map(|task| (task.id, task.state.clone()))
        .collect();
    assert_eq!(
        left,
        [(gone, TaskState::Cancelled), (stays, TaskState::Running)]
    );
}

#[test]
fn the_end_waits_until_every_task_has_come_to_rest() {
    let bench = Bench::new();
    assert!(!bench.tasks.are_going());
    let tidied = Arc::new(AtomicU32::new(0));
    for _ in 0..2 {
        let tidied = Arc::clone(&tidied);
        let work = move |step: Step| {
            let tidied = Arc::clone(&tidied);
            async move {
                step.stop().cancelled().await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                tidied.fetch_add(1, Ordering::SeqCst);
                Err(Error::cancelled())
            }
        };
        bench.tasks.start("Download", work).unwrap();
    }
    assert!(bench.tasks.are_going());

    bench.tasks.end_all(TOO_LONG);

    assert_eq!(tidied.load(Ordering::SeqCst), 2);
    assert!(!bench.tasks.are_going());

    // One that does not end holds up nobody for good.
    bench
        .tasks
        .start("Stuck", |_| std::future::pending())
        .unwrap();
    bench.tasks.end_all(Duration::from_millis(50));
    assert_eq!(bench.tasks.list()[2].state, TaskState::Cancelling);
}

#[test]
fn cancel_is_shown_at_once_and_the_task_ends_when_its_work_has() {
    let bench = Bench::new();
    let (may_end, asked) = mpsc::channel::<()>();
    let asked = Arc::new(Mutex::new(asked));

    let id = bench
        .tasks
        .start("Backup", move |step| {
            let asked = Arc::clone(&asked);
            async move {
                step.stop().cancelled().await;
                // Tidying up takes as long as the test says.
                crate::store::apart(move || asked.lock().unwrap().recv())
                    .await
                    .unwrap()
                    .unwrap();
                Err(cancelled())
            }
        })
        .unwrap();
    bench.until("it runs", |task| task.state == TaskState::Running);
    bench.tasks.cancel(id);
    bench.tasks.cancel(id);

    assert_eq!(bench.tasks.list()[0].state, TaskState::Cancelling);
    may_end.send(()).unwrap();
    let mut seen = Vec::new();
    while seen.last() != Some(&TaskState::Cancelled) {
        if let Event::Task(task) = bench.next() {
            seen.push(task.state);
        }
    }

    // Cancelling was said once, though it was asked for twice.
    assert_eq!(seen, [TaskState::Cancelling, TaskState::Cancelled]);
    assert_eq!(bench.tasks.list()[0].id, id);
}

#[test]
fn a_failed_task_says_what_failed_and_can_be_tried_again() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(5_000, 1);
    server.serve(
        "/mod.jar",
        [Answer::status(404), Answer::file(content.clone())],
    );

    let (id, target) = bench.fetch(&server, "/mod.jar", &content);
    let failed = bench.ended(id);

    let TaskState::Failed(error) = &failed.state else {
        panic!("it failed: {failed:?}");
    };
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert_eq!(
        error.message,
        "A file that MC Launcher needs is not available from the download server."
    );
    assert_eq!(failed.stage, "Downloading");
    assert!(failed.ended.is_some());
    assert!(!target.exists());

    bench.tasks.retry(id).unwrap();
    let again = bench.until("it runs again", |task| task.id == id);

    assert_eq!(again.state, TaskState::Running);
    assert_eq!(
        (again.percent, again.ended, again.ending),
        (None, None, None)
    );
    let last = bench.ended(id);
    assert_eq!(last.state, TaskState::Finished);
    assert_eq!(last.stage, "Downloaded and checked");
    assert_eq!(fs::read(target).unwrap(), content);
    assert_eq!(bench.tasks.list(), [last]);
}

#[test]
fn the_detail_of_a_failure_goes_to_the_log_and_not_to_the_ui() {
    let bench = Bench::new();

    let id = bench
        .tasks
        .start("Update of Jade", |_| async {
            Err(Error::new(
                ErrorCode::Network,
                "Modrinth has a problem. Try again later.",
                "status 500, after 5 tries",
            ))
        })
        .unwrap();
    let mut logged = Vec::new();
    let failed = loop {
        match bench.next() {
            Event::Log(line) => logged.push(line),
            Event::Task(task) if task.ended.is_some() => break task,
            _ => {}
        }
    };

    assert_eq!(
        logged,
        [LogLine {
            level: LogLevel::Error,
            text: "Task \"Update of Jade\": Network: Modrinth has a problem. Try again later. \
                   (status 500, after 5 tries)"
                .to_owned(),
        }]
    );
    let sent = serde_json::to_value(Event::Task(failed)).unwrap();
    assert_eq!(
        sent["data"]["state"],
        serde_json::json!({ "type": "failed", "error": {
            "code": "network", "message": "Modrinth has a problem. Try again later." } })
    );
    assert_eq!(id, 1);
}

#[test]
fn a_cancelled_task_is_not_logged_as_a_failure() {
    let bench = Bench::new();

    let id = bench.tasks.start("Backup", until_stopped).unwrap();
    bench.tasks.cancel(id);
    let events = up_to_the_end(&bench);

    let states: Vec<&TaskState> = events
        .iter()
        .map(|event| match event {
            Event::Task(task) => &task.state,
            other => panic!("only the task has something to say: {other:?}"),
        })
        .collect();
    assert_eq!(
        states,
        [
            &TaskState::Running,
            &TaskState::Cancelling,
            &TaskState::Cancelled
        ]
    );
    assert_eq!(bench.so_far(), []);
}

#[test]
fn a_task_is_not_tried_again_while_something_is_in_its_way() {
    let bench = Bench::new();
    let fails = |_| async { Err(Error::new(ErrorCode::Network, "no answer", "")) };
    let begun = bench.tasks.start_for(of("survival"), "Download", fails);
    let id = begun.unwrap().task().unwrap();
    bench.ended(id);
    let delete = bench.busy.begin("survival", InstanceWork::Delete).unwrap();

    let error = bench.tasks.retry(id).unwrap_err();

    assert_eq!(error.code, ErrorCode::InstanceBusy);
    assert!(bench.tasks.list()[0].has_failed());
    drop(delete);
    bench.tasks.retry(id).unwrap();
}

#[test]
fn work_that_fails_while_it_is_cancelled_ends_as_cancelled_and_the_log_says_why() {
    let bench = Bench::new();

    let id = bench
        .tasks
        .start("Backup", |step| async move {
            step.stop().cancelled().await;
            Err(Error::new(ErrorCode::Storage, "No.", "by a test"))
        })
        .unwrap();
    bench.tasks.cancel(id);
    let events = up_to_the_end(&bench);

    let [.., Event::Log(line), Event::Task(last)] = &events[..] else {
        panic!("a line of the log and then the end: {events:?}");
    };
    assert_eq!(line.level, LogLevel::Warning);
    assert_eq!(
        line.text,
        "Task \"Backup\" failed while it was being cancelled: Storage: No. (by a test)"
    );
    // The player stopped it, so it does not wait for the player.
    assert_eq!(last.state, TaskState::Cancelled);
}

#[test]
fn work_that_says_it_was_cancelled_when_nobody_asked_has_failed() {
    let bench = Bench::new();

    bench
        .tasks
        .start("Backup", |_| async { Err(cancelled()) })
        .unwrap();
    let events = up_to_the_end(&bench);

    let [.., Event::Log(line), Event::Task(last)] = &events[..] else {
        panic!("a line of the log and then the end: {events:?}");
    };
    assert_eq!(line.level, LogLevel::Error);
    assert!(
        matches!(&last.state, TaskState::Failed(error) if error.code == ErrorCode::Cancelled),
        "{last:?}"
    );
}

#[test]
fn work_that_gets_done_while_it_is_cancelled_has_finished() {
    let bench = Bench::new();

    let id = bench
        .tasks
        .start("Backup", |step| async move {
            step.stop().cancelled().await;
            Ok("Done after all".into())
        })
        .unwrap();
    bench.tasks.cancel(id);
    let last = bench.ended(id);

    assert_eq!(last.state, TaskState::Finished);
    assert_eq!(last.stage, "Done after all");
}

#[test]
fn a_percent_above_a_hundred_is_a_hundred() {
    let bench = Bench::new();

    let id = bench
        .tasks
        .start("Backup", |step| async move {
            step.percent(250);
            until_stopped(step).await
        })
        .unwrap();
    let said = bench.until("the work says its percent", |task| task.percent.is_some());

    assert_eq!(said.state, TaskState::Running);
    assert_eq!(said.percent, Some(100));
    bench.tasks.cancel(id);
}

#[test]
fn a_task_that_ends_late_is_kept_before_the_ones_that_ended_earlier() {
    let bench = Bench::new();
    let (may_end, asked) = mpsc::channel::<()>();
    let asked = Arc::new(Mutex::new(asked));

    let long = bench
        .tasks
        .start("Long", move |_| {
            let asked = Arc::clone(&asked);
            async move {
                crate::store::apart(move || asked.lock().unwrap().recv())
                    .await
                    .unwrap()
                    .unwrap();
                Ok("Done".into())
            }
        })
        .unwrap();
    for number in 0..MOST_ENDED {
        let id = bench
            .tasks
            .start(format!("Quick {number}"), |_| async { Ok(Text::default()) })
            .unwrap();
        bench.ended(id);
    }
    may_end.send(()).unwrap();
    bench.ended(long);

    // The first of the quick ones ended longest ago, so it is the one that goes.
    assert_eq!(bench.next(), Event::TasksGone(vec![long + 1]));
    let list = bench.tasks.list();
    assert_eq!(list.len(), MOST_ENDED);
    assert_eq!(list[0].id, long);
    assert_eq!(list[0].state, TaskState::Finished);
    // Every ending has its number, and the one that came last has the highest.
    assert_eq!(list[0].ending, Some(MOST_ENDED as u64 + 1));
    assert_eq!(list[1].ending, Some(2));
}

#[test]
fn a_second_try_forgets_the_percent_that_the_first_one_said() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(10_000, 1);
    server.serve("/file", [Answer::file(content.clone()).stall_after(4_000)]);
    let file = Download {
        url: server.url("/file"),
        target: bench.folder.path().join("files/file"),
        expected: Expected::sha1(10_000, &sha1_of(&content)).unwrap(),
    };
    let net = bench.net.clone();

    let id = bench
        .tasks
        .start("Two tries", move |step| {
            let (net, file) = (net.clone(), file.clone());
            async move {
                if step.r#try == 0 {
                    step.percent(80);
                    return Err(Error::new(ErrorCode::Storage, "No.", "by a test"));
                }
                net.download(&file, step.transfer(), step.stop()).await?;
                Ok("Done".into())
            }
        })
        .unwrap();
    assert_eq!(bench.ended(id).percent, Some(80));
    bench.tasks.retry(id).unwrap();
    let fetching = bench.until("4 000 bytes are there", |task| {
        task.done_bytes == Some(4_000)
    });

    // The percent follows the bytes again.
    assert_eq!(fetching.percent, Some(40));
    bench.tasks.cancel(id);
    assert_eq!(bench.ended(id).state, TaskState::Cancelled);
}

#[test]
fn a_second_try_that_is_cancelled_at_once_takes_the_file_of_the_first_one_with_it() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(100_000, 1);
    server.serve(
        "/game.jar",
        [
            Answer::file(content.clone()).cut_after(30_000),
            Answer::status(404),
            Answer::file(content.clone()).stall_after(1),
        ],
    );

    let (id, target) = bench.fetch(&server, "/game.jar", &content);
    bench.ended(id);
    assert_eq!(bench.partials().len(), 1);

    bench.tasks.retry(id).unwrap();
    bench.tasks.cancel(id);
    let last = bench.ended(id);

    assert_eq!(last.state, TaskState::Cancelled);
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert!(!target.exists());
}

#[test]
fn a_try_again_goes_on_from_what_was_fetched() {
    // No tick comes in between, so the numbers are the ones that are read when a try ends.
    let bench = Bench::with_tick(Duration::from_secs(3600));
    let server = Server::start();
    let content = some_bytes(100_000, 1);
    server.serve(
        "/game.jar",
        [
            Answer::file(content.clone()).cut_after(30_000),
            Answer::status(404),
            Answer::file(content.clone()),
        ],
    );

    let (id, target) = bench.fetch(&server, "/game.jar", &content);
    let failed = bench.ended(id);

    assert!(matches!(failed.state, TaskState::Failed(_)), "{failed:?}");
    assert_eq!(failed.done_bytes, Some(30_000));
    assert_eq!(failed.percent, Some(30));
    assert_eq!(bench.partials().len(), 1);

    bench.tasks.retry(id).unwrap();
    let last = bench.ended(id);

    assert_eq!(last.state, TaskState::Finished);
    assert_eq!(
        (last.done_bytes, last.total_bytes),
        (Some(100_000), Some(100_000))
    );
    assert_eq!(fs::read(target).unwrap(), content);
    let asked = server.requests();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[2].header("range"), Some("bytes=30000-"));
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[test]
fn work_that_breaks_down_ends_as_a_failed_task() {
    let bench = Bench::new();

    let id = bench
        .tasks
        .start("Backup", |step| async move {
            step.stage("Copying");
            // A place that is not there, as a mistake in the launcher would ask for it.
            let places: Vec<Text> = Vec::new();
            Ok(places[step.transfer().total() as usize].clone())
        })
        .unwrap();
    let last = bench.ended(id);

    let TaskState::Failed(error) = last.state else {
        panic!("it failed");
    };
    assert_eq!(error.code, ErrorCode::Internal);
    assert_eq!(
        error.message,
        "Something went wrong inside MC Launcher. Try again."
    );
}

#[test]
fn work_that_breaks_down_before_it_begins_ends_as_a_failed_task_too() {
    let bench = Bench::new();
    fn begin(step: Step) -> std::future::Ready<Result<Text>> {
        // A place that is not there, asked for before there is anything to wait for.
        let places: Vec<Text> = Vec::new();
        std::future::ready(Ok(places[step.transfer().total() as usize].clone()))
    }

    let id = bench.tasks.start("Backup", begin).unwrap();
    let last = bench.ended(id);

    assert!(
        matches!(&last.state, TaskState::Failed(error) if error.code == ErrorCode::Internal),
        "{last:?}"
    );
}

#[test]
fn what_an_earlier_try_left_running_cannot_change_the_task() {
    let bench = Bench::new();
    let (hand_over, steps) = mpsc::channel();
    let hand_over = Mutex::new(hand_over);

    let id = bench
        .tasks
        .start("Backup", move |step| {
            let first = step.r#try == 0;
            hand_over.lock().unwrap().send(step.clone()).unwrap();
            async move {
                if first {
                    return Err(Error::new(ErrorCode::Storage, "No.", "by a test"));
                }
                step.stage("Second try");
                step.stop().cancelled().await;
                Err(cancelled())
            }
        })
        .unwrap();
    let failed = bench.ended(id);
    let first = steps.recv_timeout(TOO_LONG).unwrap();

    // The task has ended, and what its work may have left running is told to stop.
    assert!(first.stop().is_cancelled());
    first.stage("Too late");
    first.percent(99);
    assert_eq!(bench.tasks.list(), [failed]);

    bench.tasks.retry(id).unwrap();
    let running = bench.until("the second try speaks", |task| task.stage == "Second try");
    let second = steps.recv_timeout(TOO_LONG).unwrap();

    // The task runs again with a stop signal of its own, and it is the second try that it
    // listens to.
    assert!(!second.stop().is_cancelled());
    first.stage("From the first try");
    first.percent(99);
    assert_eq!(bench.tasks.list(), [running]);
    second.percent(7);
    assert_eq!(bench.tasks.list()[0].percent, Some(7));

    bench.tasks.cancel(id);
    assert_eq!(bench.ended(id).state, TaskState::Cancelled);
}

#[test]
fn the_percent_that_the_work_says_counts_before_the_bytes() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(10_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = Download {
        url: server.url("/file"),
        target: bench.folder.path().join("files/file"),
        expected: Expected::sha1(10_000, &sha1_of(&content)).unwrap(),
    };
    let net = bench.net.clone();
    let (may_end, asked) = mpsc::channel::<()>();
    let asked = Arc::new(Mutex::new(asked));

    let id = bench
        .tasks
        .start("Two steps", move |step| {
            let (net, file, asked) = (net.clone(), file.clone(), Arc::clone(&asked));
            async move {
                step.percent(10);
                net.download(&file, step.transfer(), step.stop()).await?;
                crate::store::apart(move || asked.lock().unwrap().recv())
                    .await
                    .unwrap()
                    .unwrap();
                Ok("Done".into())
            }
        })
        .unwrap();
    let fetched = bench.until("the file is there", |task| task.done_bytes == Some(10_000));

    assert_eq!(fetched.percent, Some(10));
    assert_eq!(fetched.total_bytes, Some(10_000));
    may_end.send(()).unwrap();
    assert_eq!(bench.ended(id).percent, Some(100));
}

#[test]
fn a_part_of_a_task_has_numbers_of_its_own() {
    let bench = Bench::new();
    let server = Server::start();
    let content = some_bytes(10_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = Download {
        url: server.url("/file"),
        target: bench.folder.path().join("files/file"),
        expected: Expected::sha1(10_000, &sha1_of(&content)).unwrap(),
    };
    let net = bench.net.clone();
    let (go_on, asked) = mpsc::channel::<()>();
    let asked = Arc::new(Mutex::new(asked));

    let id = bench
        .tasks
        .start("A launch", move |step| {
            let (net, file, asked) = (net.clone(), file.clone(), Arc::clone(&asked));
            let wait = move || {
                let asked = Arc::clone(&asked);
                async move {
                    let wait = move || asked.lock().unwrap().recv();
                    crate::store::apart(wait).await.unwrap().unwrap();
                }
            };
            async move {
                net.download(&file, step.transfer(), step.stop()).await?;
                wait().await;
                step.part(Some(InstanceWork::BackUpWorld));
                step.percent(7);
                // Many ticks come meanwhile.
                tokio::time::sleep(Duration::from_millis(100)).await;
                step.stage("Packing");
                wait().await;
                step.part(None);
                wait().await;
                Ok("Done".into())
            }
        })
        .unwrap();
    let numbers = |task: &Task| (task.part, task.percent, task.done_bytes, task.total_bytes);
    let of_bytes = (None, Some(100), Some(10_000), Some(10_000));
    bench.until("the file is there", |task| numbers(task) == of_bytes);

    go_on.send(()).unwrap();
    let packs = bench.until("the part goes on", |task| task.stage == "Packing");
    assert_eq!(
        numbers(&packs),
        (Some(InstanceWork::BackUpWorld), Some(7), None, None)
    );
    go_on.send(()).unwrap();
    let after = bench.until("the part is over", |task| task.part.is_none());
    assert_eq!(numbers(&after), of_bytes);
    go_on.send(()).unwrap();
    assert_eq!(bench.ended(id).part, None);
}

#[test]
fn only_a_running_task_is_cancelled_and_only_a_failed_one_is_tried_again() {
    let bench = Bench::new();
    let runs = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&runs);

    let finished = bench
        .tasks
        .start("Backup", move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            async { Ok("Done".into()) }
        })
        .unwrap();
    let last = bench.ended(finished);
    bench.tasks.cancel(finished);
    bench.tasks.retry(finished).unwrap();
    bench.tasks.cancel(99);
    bench.tasks.retry(99).unwrap();
    bench.tasks.dismiss(99);

    assert_eq!(bench.tasks.list(), [last]);
    assert_eq!(bench.so_far(), []);
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[test]
fn a_task_that_has_ended_can_be_taken_out_of_the_list_and_a_running_one_cannot() {
    let bench = Bench::new();
    let work = |fails: bool| {
        move |step: Step| async move {
            if fails {
                return Err(Error::new(ErrorCode::Storage, "No.", "by a test"));
            }
            step.stop().cancelled().await;
            Err(cancelled())
        }
    };

    let failed = bench.tasks.start("One", work(true)).unwrap();
    let running = bench.tasks.start("Two", work(false)).unwrap();
    bench.ended(failed);
    bench.tasks.dismiss(running);
    bench.tasks.dismiss(failed);

    let left: Vec<u32> = bench.tasks.list().iter().map(|task| task.id).collect();
    assert_eq!(left, [running]);
    let gone: Vec<Event> = bench
        .so_far()
        .into_iter()
        .filter(|event| matches!(event, Event::TasksGone(_)))
        .collect();
    assert_eq!(gone, [Event::TasksGone(vec![failed])]);
}

#[test]
fn clearing_takes_the_finished_and_the_cancelled_and_leaves_what_runs_or_failed() {
    let bench = Bench::new();
    let ends = |result: Result<Text>| move |_: Step| std::future::ready(result.clone());

    let finished = bench.tasks.start("One", ends(Ok("Done".into()))).unwrap();
    let failed = bench
        .tasks
        .start(
            "Two",
            ends(Err(Error::new(ErrorCode::Storage, "No.", "by a test"))),
        )
        .unwrap();
    let cancelled = bench.tasks.start("Three", until_stopped).unwrap();
    bench.tasks.cancel(cancelled);
    let running = bench.tasks.start("Four", until_stopped).unwrap();
    let began = Instant::now();
    for id in [finished, failed, cancelled] {
        // The three end in any order.
        while bench.tasks.list()[id as usize - 1].state.is_going() {
            assert!(began.elapsed() < TOO_LONG, "task {id} does not end");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    bench.so_far();
    bench.tasks.clear_finished();
    bench.tasks.clear_finished();

    let left: Vec<u32> = bench.tasks.list().iter().map(|task| task.id).collect();
    assert_eq!(left, [failed, running]);
    assert_eq!(
        bench.so_far(),
        [Event::TasksGone(vec![finished, cancelled])]
    );
}

#[test]
fn the_list_keeps_the_newest_finished_tasks_and_every_failed_one() {
    let bench = Bench::new();
    let failed = bench
        .tasks
        .start("Fails", |_| async {
            Err(Error::new(ErrorCode::Storage, "No.", "by a test"))
        })
        .unwrap();
    bench.ended(failed);

    // The events are left alone here, so that the test can read all of them at the end.
    let began = Instant::now();
    let wait_until = |fits: &dyn Fn(&[Task]) -> bool| {
        while !fits(&bench.tasks.list()) {
            assert!(began.elapsed() < TOO_LONG);
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    for number in 0..MOST_ENDED + 2 {
        bench
            .tasks
            .start(format!("Task {number}"), |_| async { Ok(Text::default()) })
            .unwrap();
        wait_until(&|list| list.iter().all(|task| !task.state.is_going()));
    }
    // The oldest is dropped a moment after the newest has ended.
    wait_until(&|list| list.len() == MOST_ENDED + 1);
    let list = bench.tasks.list();
    assert_eq!(list.len(), MOST_ENDED + 1);
    assert_eq!(list[0].id, failed);
    assert_eq!(list[1].title, "Task 2");
    let gone: Vec<Event> = bench
        .so_far()
        .into_iter()
        .filter(|event| matches!(event, Event::TasksGone(_)))
        .collect();
    assert_eq!(gone, [Event::TasksGone(vec![2]), Event::TasksGone(vec![3])]);
}

#[test]
fn tasks_run_side_by_side_and_keep_the_order_they_were_started_in() {
    let bench = Bench::new();
    let waits = |step: Step| async move {
        step.stop().cancelled().await;
        Err(cancelled())
    };

    let first = bench.tasks.start("One", waits).unwrap();
    let second = bench.tasks.start("Two", waits).unwrap();
    let third = bench
        .tasks
        .start("Three", |_| async { Ok("Done".into()) })
        .unwrap();
    bench.ended(third);

    let list = bench.tasks.list();
    assert_eq!(
        list.iter().map(|task| task.id).collect::<Vec<_>>(),
        [first, second, third]
    );
    assert_eq!(
        list.iter().map(|task| &task.state).collect::<Vec<_>>(),
        [
            &TaskState::Running,
            &TaskState::Running,
            &TaskState::Finished
        ]
    );
    bench.tasks.cancel(second);
    assert_eq!(bench.ended(second).state, TaskState::Cancelled);
    assert_eq!(bench.tasks.list()[0].state, TaskState::Running);
}

#[tokio::test]
async fn the_tasks_can_be_dropped_where_async_code_runs() {
    let bench = Bench::new();
    let id = bench
        .tasks
        .start("Backup", |_| async { Ok(Text::default()) })
        .unwrap();
    while bench.tasks.list()[0].state.is_going() {
        tokio::time::sleep(Duration::from_millis(2)).await;
    }

    drop(bench);

    assert_eq!(id, 1);
}

/// The list of tasks is asked for by a command of its own, so its texts do not pass the outlet.
#[test]
fn no_text_of_a_task_holds_a_secret_in_the_list_or_in_an_event() {
    let bench = Bench::new();
    let home = std::env::home_dir().unwrap().display().to_string();
    let secret = format!("access_token=s3cret in {home}");

    let given = secret.clone();
    let fails = bench.tasks.start(format!("Fails {secret}"), move |step| {
        let given = given.clone();
        async move {
            step.stage(format!("Stage {given}"));
            Err(Error::new(ErrorCode::Internal, given.clone(), given))
        }
    });
    let failed = bench.ended(fails.unwrap());
    let given = secret.clone();
    let panics = bench.tasks.start("Panics", move |_| {
        let given = given.clone();
        async move { panic!("{given}") }
    });
    let id = panics.unwrap();
    let mut events = up_to_the_end(&bench);
    let given = secret.clone();
    let works = bench.tasks.start("Works", move |_| {
        let given = given.clone();
        async move { Ok(given.into()) }
    });
    let worked = bench.ended(works.unwrap());

    let clean = "access_token=[removed] in ~";
    assert_eq!(*failed.title, format!("Fails {clean}"));
    assert_eq!(*failed.stage, format!("Stage {clean}"));
    let error = Error::new(ErrorCode::Internal, clean, clean);
    assert_eq!(failed.state, TaskState::Failed(error));
    assert_eq!(worked.stage, clean);
    let list = bench.tasks.list();
    assert_eq!(list[0], failed);
    assert_eq!(list[2], worked);
    // The text of a panic is in the log line about the task.
    events.retain(|event| matches!(event, Event::Log(_)));
    let Some(Event::Log(LogLine { text, .. })) = events.pop() else {
        panic!("the end of task {id} is logged");
    };
    assert!(text.contains("ended by itself"), "{text}");
    assert!(text.contains(clean), "{text}");
}

#[test]
fn work_that_is_being_cancelled_is_not_in_the_way_of_the_next() {
    let bench = Bench::new();
    let (may_end, asked) = mpsc::channel::<()>();
    let asked = Arc::new(Mutex::new(asked));
    let begin = || {
        let asked = Arc::clone(&asked);
        let work = move |step: Step| {
            let asked = Arc::clone(&asked);
            async move {
                step.stop().cancelled().await;
                let wait = move || asked.lock().unwrap().recv();
                crate::store::apart(wait).await.unwrap().unwrap();
                Ok(Text::default())
            }
        };
        bench
            .tasks
            .start_for(of("survival"), "Download", work)
            .unwrap()
            .task()
            .unwrap()
    };

    let first = begin();
    bench.tasks.cancel(first);
    assert_eq!(bench.tasks.list()[0].state, TaskState::Cancelling);
    let second = begin();

    assert_ne!(second, first);
    bench.tasks.cancel(second);
    // Both wait for the same word, so either can be the first one to end.
    let mut going = vec![first, second];
    while !going.is_empty() {
        may_end.send(()).unwrap();
        let ended = bench.until("a task ends", |task| !task.state.is_going());
        going.retain(|id| *id != ended.id);
    }
}
