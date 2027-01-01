//! Long work runs as tasks. A task says what it is doing and how far it is, can be cancelled, and
//! stays in the list when it has failed, so that it can be tried again.
//!
//! The list lives as long as the launcher runs and is kept in no file. Every change to a task is
//! sent as an event that carries the whole task, so a screen that shows tasks asks for the list
//! once and then follows the events.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use specta::Type;
use tokio::runtime::Runtime;
use tokio::time::MissedTickBehavior;

use crate::Outlet;
use crate::busy::{Begun, Busy, ForInstance, Held, InstanceWork};
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::net::{CancellationToken, Transfer};
use crate::text::{Text, say};

/// How often a running task is looked at for new numbers. The UI gets an event only when they
/// changed.
pub const TICK: Duration = Duration::from_millis(200);

/// How many finished and cancelled tasks the list keeps. The oldest go first. A failed task is
/// never dropped: it waits for the player.
const MOST_ENDED: usize = 50;

/// The threads that tasks run on. A task mostly waits for the network or the disk.
const THREADS: usize = 4;

/// One piece of long work, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u32,
    /// What the task is for, for the player: "Snapshot testing: getting the game".
    #[specta(type = String)]
    pub title: Text,
    /// What the work is for, when it is for one instance.
    pub instance: Option<ForInstance>,
    pub state: TaskState,
    /// What the task is doing now, for the player. Once it has finished: what came of it.
    #[specta(type = String)]
    pub stage: Text,
    /// Work of another kind that goes on as a part of this one: a launch gives worlds a backup. The numbers are about that
    /// alone then.
    pub part: Option<InstanceWork>,
    /// What is not known is `None`.
    pub percent: Option<u8>,
    pub done_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    /// When the task ended, in seconds since 1970.
    pub ended: Option<u64>,
    /// The how-manieth ending of a task this one was, counted over all tasks. Two tasks can end
    /// in the same second, so this is what says which of them ended last.
    pub ending: Option<u64>,
    /// The ID of the instance that came of it: a copy.
    pub made: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "error", rename_all = "camelCase")]
pub enum TaskState {
    Running,
    /// Cancel was asked for, and the task is tidying up.
    Cancelling,
    Finished,
    Cancelled,
    Failed(Error),
}

impl Task {
    fn is_for(&self, instance: &str) -> bool {
        self.instance.as_ref().is_some_and(|one| one.id == instance)
    }

    /// Whether this work takes the place of the task once it has failed. A mod takes that of the same mod, packs of one
    /// kind that of the same kind, and everything else that of everything else.
    fn is_before(&self, next: &ForInstance) -> bool {
        let this = self.instance.as_ref();
        this.is_some_and(|this| {
            this.id == next.id
                && this.project == next.project
                && this.work.is_about_the_same(next.work)
        })
    }

    fn has_failed(&self) -> bool {
        matches!(self.state, TaskState::Failed(_))
    }
}

impl TaskState {
    /// Whether its work still goes on.
    pub fn is_going(&self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }

    /// Ended, and not waiting for the player.
    fn is_over(&self) -> bool {
        matches!(self, Self::Finished | Self::Cancelled)
    }
}

/// What a piece of work gets to report with and to be stopped by. It is handed over anew for
/// every try.
#[derive(Clone)]
pub struct Step {
    id: u32,
    /// Which try of the task this is.
    r#try: u32,
    list: Arc<List>,
    stop: CancellationToken,
    transfer: Arc<Transfer>,
}

impl Step {
    /// Says what the task is doing now, in words for the player.
    pub fn stage(&self, text: impl Into<Text>) {
        let text = self.list.out.clean_text(&text.into());
        self.list.change(self.id, |entry| {
            if entry.hears(self) {
                entry.task.stage = text;
            }
        });
    }

    /// Says how far the task is, for work that is not counted in bytes. Work that downloads hands
    /// `transfer` to the network instead, and the percent follows the bytes.
    pub fn percent(&self, percent: u8) {
        let percent = percent.min(100);
        self.list.change(self.id, |entry| {
            if entry.hears(self) {
                entry.said = Some(percent);
                entry.task.percent = Some(percent);
            }
        });
    }

    /// Begins work of another kind as a part of the task, or ends it. Each has numbers of its own.
    pub(crate) fn part(&self, part: Option<InstanceWork>) {
        self.list.change(self.id, |entry| {
            if entry.hears(self) {
                entry.said = None;
                entry.task.part = part;
                entry.task.percent = None;
                entry.task.done_bytes = None;
                entry.task.total_bytes = None;
                entry.read_bytes();
            }
        });
    }

    /// Says which instance came of the task.
    pub(crate) fn made(&self, id: String) {
        self.list.change(self.id, |entry| {
            if entry.hears(self) {
                entry.task.made = Some(id);
            }
        });
    }

    /// Whether another task goes on.
    pub(crate) fn is_beside_others(&self) -> bool {
        let entries = self.list.entries();
        let mut tasks = entries.all.iter().map(|entry| &entry.task);
        tasks.any(|task| task.id != self.id && task.state.is_going())
    }

    /// Counts the bytes of this task. The network takes it with every download.
    pub fn transfer(&self) -> &Arc<Transfer> {
        &self.transfer
    }

    /// Waits for work that has no stop signal of its own, and gives it up with the code `cancelled` when
    /// the player stops the task.
    pub(crate) async fn unless_stopped<T>(
        &self,
        work: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        tokio::select! {
            biased;
            () = self.stop.cancelled() => Err(Error::cancelled()),
            done = work => done,
        }
    }

    /// Is cancelled when the player stops the task. The work then ends as soon as it can, removes
    /// what it had begun, and answers with the code `cancelled`. It is cancelled as well when the
    /// try has ended, so that nothing the work started goes on by itself.
    pub fn stop(&self) -> &CancellationToken {
        &self.stop
    }
}

type Working = Pin<Box<dyn Future<Output = Result<Text>> + Send>>;
type Work = Arc<dyn Fn(Step) -> Working + Send + Sync>;

struct Entry {
    task: Task,
    work: Work,
    stop: CancellationToken,
    transfer: Arc<Transfer>,
    /// The percent the work said itself. It counts before the one that follows from the bytes.
    said: Option<u8>,
    /// How often the work was started again.
    r#try: u32,
    /// Says that the work goes on, for work on an instance.
    held: Option<Held>,
}

impl Entry {
    /// Whether the task still listens to this step: the try it belongs to is the one that runs.
    /// Work that left something running behind cannot change a task that has ended, or the next
    /// try of it. A task that is being cancelled does not listen either: it tidies up, and how far
    /// it had come is no news any more.
    fn hears(&self, step: &Step) -> bool {
        self.r#try == step.r#try && self.task.state == TaskState::Running
    }

    /// Takes the bytes of the task from its counter, and the percent that follows from them.
    fn read_bytes(&mut self) {
        let (done, total) = (self.transfer.done(), self.transfer.total());
        if total == 0 || self.task.part.is_some() {
            return;
        }
        self.task.done_bytes = Some(done);
        self.task.total_bytes = Some(total);
        let of_bytes = (done.min(total).saturating_mul(100) / total) as u8;
        self.task.percent = Some(self.said.unwrap_or(of_bytes));
    }
}

/// The tasks and where their events go. A text is filtered as it enters the list, because the UI
/// also asks for the list itself, which does not pass the outlet.
struct List {
    out: Arc<Outlet>,
    entries: Mutex<Entries>,
}

#[derive(Default)]
struct Entries {
    last: u32,
    /// How many times a task has ended.
    endings: u64,
    all: Vec<Entry>,
}

impl List {
    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes a task and tells the UI when that made a difference. The event is sent while the
    /// list is held, so that the events of a task arrive in the order of its changes. Whoever
    /// takes the events may therefore not ask the tasks for anything while it does.
    fn change(&self, id: u32, change: impl FnOnce(&mut Entry)) {
        let mut entries = self.entries();
        let Some(entry) = entries.all.iter_mut().find(|entry| entry.task.id == id) else {
            return;
        };
        let before = entry.task.clone();
        change(entry);
        if entry.task != before {
            self.out.send(Event::Task(entry.task.clone()));
        }
    }

    /// Reads the bytes of a running task. A task that is being cancelled is left alone: what it
    /// had fetched is being removed, and those numbers say nothing to the player.
    fn measure(&self, id: u32) {
        self.change(id, |entry| {
            if entry.task.state == TaskState::Running {
                entry.read_bytes();
            }
        });
    }

    /// Ends a task with what its work answered. Once Cancel was asked for, the task ends as
    /// cancelled whatever error the work answers with: the player stopped it, so it does not ask
    /// for the player under "Needs you". Without that, every error is a failure, also one that
    /// says "cancelled".
    fn end(&self, id: u32, result: Result<Text>) {
        let mut entries = self.entries();
        entries.endings += 1;
        let ending = entries.endings;
        let Some(entry) = entries.all.iter_mut().find(|entry| entry.task.id == id) else {
            return;
        };
        let stopped = entry.task.state == TaskState::Cancelling;
        // Whatever the work has left running is told to stop.
        entry.stop.cancel();
        // Before anyone hears of the end, because they may begin the next work at once.
        entry.held = None;
        entry.task.part = None;
        entry.task.ended = Some(now());
        entry.task.ending = Some(ending);
        // The event leaves the detail of an error out, so it is logged here.
        let title = &entry.task.title;
        match result {
            Ok(came_of_it) => {
                entry.read_bytes();
                entry.task.state = TaskState::Finished;
                entry.task.stage = self.out.clean_text(&came_of_it);
                entry.task.percent = Some(100);
            }
            Err(error) if stopped => {
                if error.code != ErrorCode::Cancelled {
                    self.out.log(
                        LogLevel::Warning,
                        format!("Task {title:?} failed while it was being cancelled: {error}"),
                    );
                }
                // A cancelled task shows no numbers: its work has removed what it had begun.
                entry.task.state = TaskState::Cancelled;
                entry.task.stage = Text::default();
                entry.task.percent = None;
                entry.task.done_bytes = None;
                entry.task.total_bytes = None;
            }
            Err(error) => {
                self.out
                    .log(LogLevel::Error, format!("Task {title:?}: {error}"));
                // The numbers of a failed task say where it stopped.
                entry.read_bytes();
                entry.task.state = TaskState::Failed(self.out.clean_error(error));
            }
        }
        self.out.send(Event::Task(entry.task.clone()));
        self.forget_the_oldest(&mut entries);
    }

    /// Keeps the finished and cancelled tasks that ended last.
    fn forget_the_oldest(&self, entries: &mut Entries) {
        let mut ended: Vec<(u64, u32)> = entries
            .all
            .iter()
            .filter(|entry| entry.task.state.is_over())
            .map(|entry| (entry.task.ending.unwrap_or_default(), entry.task.id))
            .collect();
        ended.sort_unstable();
        let too_many = ended.len().saturating_sub(MOST_ENDED);
        let gone: Vec<u32> = ended[..too_many].iter().map(|(_, id)| *id).collect();
        self.remove(entries, &gone);
    }

    fn remove(&self, entries: &mut Entries, gone: &[u32]) {
        if gone.is_empty() {
            return;
        }
        entries.all.retain(|entry| !gone.contains(&entry.task.id));
        self.out.send(Event::TasksGone(gone.to_vec()));
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The tasks of the running launcher.
pub struct Tasks {
    list: Arc<List>,
    busy: Busy,
    tick: Duration,
    /// Where the work runs. It is made with the first task.
    runtime: OnceLock<Result<Runtime>>,
}

impl Tasks {
    pub(crate) fn new(out: Arc<Outlet>, tick: Duration, busy: Busy) -> Self {
        Self {
            busy,
            list: Arc::new(List {
                out,
                entries: Mutex::default(),
            }),
            tick,
            runtime: OnceLock::new(),
        }
    }

    /// Where work goes on in the background. The sign-in, which is no task of the tray, runs here too.
    pub(crate) fn runtime(&self) -> Result<&Runtime> {
        self.runtime_with(THREADS)
    }

    /// The runtime, which gets this many threads if there is none yet. A test takes one thread, on which
    /// work that blocks holds up everything else.
    pub(crate) fn runtime_with(&self, threads: usize) -> Result<&Runtime> {
        let runtime = self.runtime.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(threads)
                .thread_name("task")
                .enable_all()
                .build()
                .map_err(|error| {
                    Error::new(
                        ErrorCode::Internal,
                        say("task.no-runtime"),
                        format!("the runtime for tasks could not be made: {error}"),
                    )
                })
        });
        runtime.as_ref().map_err(Error::clone)
    }

    /// Starts a piece of long work and gives its number. `work` is called once for every try, and
    /// what it answers with is the line that says what came of the task: "Downloaded and
    /// checked". It reports and is stopped through the `Step` it gets.
    pub fn start<W, F>(&self, title: impl Into<Text>, work: W) -> Result<u32>
    where
        W: Fn(Step) -> F + Send + Sync + 'static,
        F: Future<Output = Result<Text>> + Send + 'static,
    {
        self.begin(None, title.into(), work)
    }

    /// The same for the work on one instance. It only begins when nothing is in the way there, which
    /// `Busy` says. What failed before goes out of the list, because this is the next try.
    pub fn start_for<W, F>(
        &self,
        instance: ForInstance,
        title: impl Into<Text>,
        work: W,
    ) -> Result<Begun>
    where
        W: Fn(Step) -> F + Send + Sync + 'static,
        F: Future<Output = Result<Text>> + Send + 'static,
    {
        // Before there is a hold on the instance, because nobody would take it back.
        self.runtime()?;
        match self.busy.begin(&instance.id, instance.work) {
            Ok(held) => self
                .begin(Some((instance, held)), title.into(), work)
                .map(Begun::Task),
            Err(in_the_way) => Ok(Begun::InTheWay(in_the_way)),
        }
    }

    fn begin<W, F>(
        &self,
        instance: Option<(ForInstance, Held)>,
        title: Text,
        work: W,
    ) -> Result<u32>
    where
        W: Fn(Step) -> F + Send + Sync + 'static,
        F: Future<Output = Result<Text>> + Send + 'static,
    {
        self.runtime()?;
        let work: Work = Arc::new(move |step| Box::pin(work(step)));
        let (instance, held) = instance.unzip();
        let id = {
            let mut entries = self.list.entries();
            if let Some(this) = &instance {
                let failed = entries.all.iter().map(|entry| &entry.task);
                let failed = failed.filter(|task| task.has_failed() && task.is_before(this));
                let failed: Vec<u32> = failed.map(|task| task.id).collect();
                self.list.remove(&mut entries, &failed);
            }
            entries.last += 1;
            let task = Task {
                id: entries.last,
                title: self.list.out.clean_text(&title),
                instance,
                state: TaskState::Running,
                stage: Text::default(),
                part: None,
                percent: None,
                done_bytes: None,
                total_bytes: None,
                ended: None,
                ending: None,
                made: None,
            };
            self.list.out.send(Event::Task(task.clone()));
            entries.all.push(Entry {
                task,
                work,
                stop: CancellationToken::new(),
                transfer: Arc::new(Transfer::new()),
                said: None,
                r#try: 0,
                held,
            });
            entries.last
        };
        self.run(id)?;
        Ok(id)
    }

    fn run(&self, id: u32) -> Result<()> {
        let runtime = self.runtime()?;
        let (work, step) = {
            let entries = self.list.entries();
            let Some(entry) = entries.all.iter().find(|entry| entry.task.id == id) else {
                return Ok(());
            };
            let step = Step {
                id,
                r#try: entry.r#try,
                list: Arc::clone(&self.list),
                stop: entry.stop.clone(),
                transfer: Arc::clone(&entry.transfer),
            };
            (Arc::clone(&entry.work), step)
        };
        let (list, tick) = (Arc::clone(&self.list), self.tick);
        runtime.spawn(async move {
            // A task of its own, so that work that panics ends as a failed task and not as one
            // that runs for ever.
            let mut working = tokio::spawn(async move { work(step).await });
            let mut tick = tokio::time::interval(tick);
            tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
            let ended = loop {
                tokio::select! {
                    ended = &mut working => break ended,
                    _ = tick.tick() => list.measure(id),
                }
            };
            let result = ended.unwrap_or_else(|panic| {
                Err(Error::new(
                    ErrorCode::Internal,
                    say("task.broken"),
                    format!("the work of the task ended by itself: {panic}"),
                ))
            });
            list.end(id, result);
        });
        Ok(())
    }

    /// The tasks as they are now, in the order they were started.
    pub fn list(&self) -> Vec<Task> {
        self.list
            .entries()
            .all
            .iter()
            .map(|entry| entry.task.clone())
            .collect()
    }

    /// Stops a running task. The task ends as cancelled once its work has removed what it had
    /// begun. A task that has ended meanwhile is left as it is.
    pub fn cancel(&self, id: u32) {
        self.list.change(id, |entry| {
            if entry.task.state == TaskState::Running {
                entry.task.state = TaskState::Cancelling;
                entry.stop.cancel();
                if let Some(held) = &entry.held {
                    held.is_ending();
                }
            }
        });
    }

    /// Runs a failed task again. What it had fetched so far counts, where the work can go on.
    pub fn retry(&self, id: u32) -> Result<()> {
        self.runtime()?;
        let mut again = Ok(false);
        self.list.change(id, |entry| {
            if !entry.task.has_failed() {
                return;
            }
            if let Some(ForInstance { id, work, .. }) = &entry.task.instance {
                match self.busy.begin(id, *work) {
                    Ok(held) => entry.held = Some(held),
                    Err(in_the_way) => {
                        again = Err(in_the_way.is_in_the_way(id));
                        return;
                    }
                }
            }
            again = Ok(true);
            entry.r#try += 1;
            // The signal of the try before was set when that try ended.
            entry.stop = CancellationToken::new();
            entry.transfer = Arc::new(Transfer::new());
            entry.said = None;
            entry.task = Task {
                id,
                title: std::mem::take(&mut entry.task.title),
                instance: entry.task.instance.take(),
                state: TaskState::Running,
                stage: Text::default(),
                part: None,
                percent: None,
                done_bytes: None,
                total_bytes: None,
                ended: None,
                ending: None,
                made: None,
            };
        });
        if again? { self.run(id) } else { Ok(()) }
    }

    /// Takes a task that has ended out of the list.
    pub fn dismiss(&self, id: u32) {
        self.leave(|task| task.id == id);
    }

    /// Ends everything for an instance that is gone. What runs is cancelled, and nobody has to look at what
    /// failed.
    pub fn end_for(&self, instance: &str) {
        let of_it = |task: &Task| task.is_for(instance);
        for task in self.list().iter().filter(|task| of_it(task)) {
            self.cancel(task.id);
        }
        self.leave(|task| of_it(task) && task.has_failed());
    }

    /// Whether something runs, or is still tidying up.
    pub fn are_going(&self) -> bool {
        self.list().iter().any(|task| task.state.is_going())
    }

    /// Cancels everything and waits until all of it has come to rest, `patience` at most. It blocks.
    pub fn end_all(&self, patience: Duration) {
        let began = Instant::now();
        for task in self.list() {
            self.cancel(task.id);
        }
        while self.are_going() && began.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn leave(&self, is_meant: impl Fn(&Task) -> bool) {
        let mut entries = self.list.entries();
        let tasks = entries.all.iter().map(|entry| &entry.task);
        let gone = tasks.filter(|task| is_meant(task) && !task.state.is_going());
        let gone: Vec<u32> = gone.map(|task| task.id).collect();
        self.list.remove(&mut entries, &gone);
    }

    /// Takes the finished and the cancelled tasks out of the list. Failed ones stay.
    pub fn clear_finished(&self) {
        let mut entries = self.list.entries();
        let gone: Vec<u32> = entries
            .all
            .iter()
            .filter(|entry| entry.task.state.is_over())
            .map(|entry| entry.task.id)
            .collect();
        self.list.remove(&mut entries, &gone);
    }
}

impl Drop for Tasks {
    fn drop(&mut self) {
        // A runtime may not be dropped where async code runs, as in a test. Its threads are left
        // to end by themselves: what a task was fetching stays in the cache for the next run.
        if let Some(Ok(runtime)) = self.runtime.take() {
            // A test removes its folder next, and nobody may write into it then.
            #[cfg(test)]
            if tokio::runtime::Handle::try_current().is_err() {
                return runtime.shutdown_timeout(Duration::from_secs(10));
            }
            runtime.shutdown_background();
        }
    }
}

#[cfg(test)]
mod tests;
