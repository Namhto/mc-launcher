//! What goes on for the instances. Whoever begins something for one asks here first, and nobody keeps a list
//! of their own, so that a new kind of work cannot forget one.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde::Serialize;
use specta::Type;

use crate::error::{Error, ErrorCode};
use crate::text::say;

/// Something that goes on for one instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ForInstance {
    /// The ID of the instance.
    pub id: String,
    pub work: InstanceWork,
    /// The project of the mod or the pack that is added or updated, the folder of the world that something is done to, or the
    /// file of the backup that a world comes out of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum InstanceWork {
    /// Its game is fetched.
    Install,
    /// The files of its game are checked.
    Verify,
    /// Its game is started, and fetched first when it is not there.
    Launch,
    /// Its game runs.
    Game,
    /// It is copied. This is the original.
    Copy,
    /// Mods are added to it.
    Mods,
    /// Its mods are updated.
    Update,
    /// Its mods go back to what they were before the last update.
    Undo,
    /// A preset is applied to it, which can take mods away.
    Apply,
    /// Resource packs are added to it.
    Packs,
    /// Newer builds take the place of its resource packs.
    UpdatePacks,
    /// Shader packs are added to it.
    Shaders,
    /// Newer builds take the place of its shader packs.
    UpdateShaders,
    /// One of its worlds gets a backup.
    BackUpWorld,
    /// One of its worlds comes back from a backup.
    RestoreWorld,
    /// One of its worlds gets a backup and is deleted then.
    DeleteWorld,
    /// A backup of a world goes into the recycle bin. That is no task and takes a moment.
    DeleteBackup,
    /// Mods that are there are turned on or off, or removed. That is no task either.
    Change,
    /// Resource packs that are there are turned on or off, removed, or get another place. That is no task either.
    ChangePacks,
    /// The same for shader packs.
    ChangeShaders,
    /// Its Java is tried with its options, without the game. That is no task, and the player waits for it.
    TestJava,
    /// It goes into the recycle bin.
    Delete,
}

/// The two kinds of packs, as far as the works go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OfPacks {
    Resource,
    Shader,
}

/// What came of asking for some work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Begun {
    /// It began, as the task with this number.
    Task(u32),
    /// Nothing began, because this goes on for the instance.
    InTheWay(InstanceWork),
}

impl Begun {
    /// The number of the task that began.
    pub fn task(self) -> Option<u32> {
        match self {
            Self::Task(id) => Some(id),
            Self::InTheWay(_) => None,
        }
    }
}

impl InstanceWork {
    /// Whether both are about the same kind of packs, or neither is about packs.
    pub(crate) fn is_about_the_same(self, other: Self) -> bool {
        self.packs() == other.packs()
    }

    /// The kind of the packs that it is about, if any. Each new work has to say it.
    fn packs(self) -> Option<OfPacks> {
        match self {
            Self::Packs | Self::UpdatePacks | Self::ChangePacks => Some(OfPacks::Resource),
            Self::Shaders | Self::UpdateShaders | Self::ChangeShaders => Some(OfPacks::Shader),
            Self::Install
            | Self::Verify
            | Self::Launch
            | Self::Game
            | Self::Copy
            | Self::Mods
            | Self::Update
            | Self::Undo
            | Self::Apply
            | Self::BackUpWorld
            | Self::RestoreWorld
            | Self::DeleteWorld
            | Self::DeleteBackup
            | Self::Change
            | Self::TestJava
            | Self::Delete => None,
        }
    }

    /// Every rule about two things at the same instance is here: whether this one, which goes on, keeps
    /// `next` from beginning. One that `is_ending` was cancelled and only tidies up.
    fn keeps_out(self, next: Self, is_ending: bool) -> bool {
        use InstanceWork::*;
        match (self, next) {
            (Delete, _) => true,
            // Java only says its version. A delete ends it, and the trial of a launch is one of its own.
            (TestJava, _) | (_, TestJava) => false,
            // Each pack comes whole and is no part of anything else. A delete ends this itself.
            (Packs | Shaders, _) | (_, Packs | Shaders) => false,
            // The world may come out of it, and a copy has the list of all files.
            (Copy | RestoreWorld, DeleteBackup) | (DeleteBackup, Copy | RestoreWorld) => true,
            (DeleteBackup, _) | (_, DeleteBackup) => false,
            // The game has the world open, and a copy would get a part of it. A delete ends this itself.
            (
                Copy | Game | BackUpWorld | RestoreWorld | DeleteWorld,
                BackUpWorld | RestoreWorld | DeleteWorld,
            ) => true,
            (BackUpWorld | RestoreWorld | DeleteWorld, Copy) => true,
            (Launch, BackUpWorld | RestoreWorld | DeleteWorld) => !is_ending,
            (BackUpWorld | RestoreWorld | DeleteWorld, Launch) => !is_ending,
            (BackUpWorld | RestoreWorld | DeleteWorld, _)
            | (_, BackUpWorld | RestoreWorld | DeleteWorld) => false,
            // The game has its packs open, and one that starts reads which are on.
            (Copy | Game, UpdatePacks | UpdateShaders) => true,
            (UpdatePacks | UpdateShaders, Copy) => true,
            (Launch, UpdatePacks | UpdateShaders) => !is_ending,
            (UpdatePacks | UpdateShaders, Launch) => !is_ending,
            // The game reads which are on as it starts. An update gives them other names.
            (Copy | UpdatePacks, ChangePacks) | (Copy | UpdateShaders, ChangeShaders) => true,
            (ChangePacks | ChangeShaders, Copy) => true,
            (Launch, ChangePacks | ChangeShaders) => !is_ending,
            (ChangePacks | ChangeShaders, _) | (_, ChangePacks | ChangeShaders) => false,
            (UpdatePacks | UpdateShaders, _) | (_, UpdatePacks | UpdateShaders) => false,
            // They have the folder of the instance open.
            (Copy | Game, Delete) => true,
            // A copy would get half of what belongs together.
            (Copy, Mods | Update | Undo | Apply) | (Mods | Update | Undo | Apply, Copy) => true,
            // They look at the mods and write down what is there. A change waits for its own turn, and is over
            // before they look.
            (Mods | Update | Undo | Apply | Copy, Change) | (Change, Copy) => true,
            // The mods of a game that runs are changed when it has ended. One that starts reads them.
            (Launch, Change) => !is_ending,
            (Install | Verify | Game, Change) => false,
            (Change, _) => false,
            // The game has the files open that an update takes away.
            (Game, Update | Undo | Apply) => true,
            (Launch, Update | Undo | Apply) | (Update | Undo | Apply, Launch) => !is_ending,
            (
                Update | Undo | Apply,
                Install | Verify | Game | Mods | Update | Undo | Apply | Delete,
            ) => false,
            (Install | Verify | Mods, Update | Undo | Apply) => false,
            // They come one after another by themselves. The game reads them when it starts, and what a mod
            // needs is there before the mod.
            (Mods, Install | Verify | Launch | Game | Mods | Delete) => false,
            (Install | Verify | Launch | Game, Mods) => false,
            // One at a time.
            (Install | Verify | Launch, Install | Verify | Launch) => !is_ending,
            (Game, Launch | Game) => true,
            // A delete ends these itself, and a launch goes on until its game runs.
            (Install | Verify | Launch, Delete | Game) => false,
            // The game itself is shared by all instances, and its files are replaced whole.
            (Game, Install | Verify) => false,
            // A copy only reads.
            (Copy, Install | Verify | Launch | Game | Copy) => false,
            (Install | Verify | Launch | Game, Copy) => false,
        }
    }

    /// For whoever cannot go on because of this.
    pub(crate) fn is_in_the_way(self, id: &str) -> Error {
        let detail = format!("{self:?} goes on for {id:?}");
        match self {
            Self::Game => Error::new(
                ErrorCode::GameRunning,
                say("launch.running.already"),
                detail,
            ),
            _ => Error::new(ErrorCode::InstanceBusy, say("instance.busy"), detail),
        }
    }
}

/// The one list.
#[derive(Clone, Default)]
pub(crate) struct Busy(Arc<(Mutex<All>, Condvar)>);

#[derive(Default)]
struct All {
    last: u64,
    /// Nobody knows yet which games run, because the launcher still looks for them.
    is_looking_for_games: bool,
    held: Vec<Entry>,
}

struct Entry {
    number: u64,
    what: ForInstance,
    is_ending: bool,
}

/// Says until it is dropped that the launcher looks for games of an earlier one that still run.
pub struct LookForGames(Busy);

impl Drop for LookForGames {
    fn drop(&mut self) {
        self.0.all().is_looking_for_games = false;
        self.0.0.1.notify_all();
    }
}

/// Says until it is dropped that something goes on for an instance.
pub(crate) struct Held {
    busy: Busy,
    number: u64,
}

impl Busy {
    /// From here on, whoever begins something waits until the games are found that still run.
    pub fn look_for_games(&self) -> LookForGames {
        self.all().is_looking_for_games = true;
        LookForGames(self.clone())
    }

    /// Waits until it is known which games run. Whoever takes a lock that the look needs as well calls this before.
    /// It blocks for a moment, and only just after the start of the launcher.
    pub fn knows_the_games(&self) {
        let is_looking = |all: &mut All| all.is_looking_for_games;
        let waited = self.0.1.wait_while(self.all(), is_looking);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    /// Begins something, or says what is in the way.
    pub fn begin(&self, id: &str, work: InstanceWork) -> Result<Held, InstanceWork> {
        // The look itself says of a game that it runs.
        if work != InstanceWork::Game {
            self.knows_the_games();
        }
        let mut all = self.all();
        let in_the_way = all
            .held
            .iter()
            .filter(|one| one.what.id == id)
            .find(|one| one.what.work.keeps_out(work, one.is_ending));
        if let Some(one) = in_the_way {
            return Err(one.what.work);
        }
        all.last += 1;
        let number = all.last;
        let id = id.to_owned();
        all.held.push(Entry {
            number,
            what: ForInstance {
                id,
                work,
                project: None,
            },
            is_ending: false,
        });
        Ok(Held {
            busy: self.clone(),
            number,
        })
    }

    /// Waits until nothing goes on for an instance but what `held` stands for, and says whether that came
    /// about in time. It blocks.
    pub fn is_at_rest(&self, id: &str, held: &Held, patience: Duration) -> bool {
        let began = Instant::now();
        let goes_on = |one: &Entry| one.what.id == id && one.number != held.number;
        while self.all().held.iter().any(goes_on) {
            if began.elapsed() >= patience {
                return false;
            }
            sleep(Duration::from_millis(10));
        }
        true
    }

    pub fn goes_on(&self, id: &str, work: InstanceWork) -> bool {
        let what = |one: &Entry| one.what.id == id && one.what.work == work;
        self.all().held.iter().any(what)
    }

    /// The same for any of them.
    pub fn goes_on_somewhere(&self, work: InstanceWork) -> bool {
        self.all().held.iter().any(|one| one.what.work == work)
    }

    fn all(&self) -> MutexGuard<'_, All> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Held {
    /// It was cancelled and only tidies up.
    pub fn is_ending(&self) {
        let mut all = self.busy.all();
        let mut held = all.held.iter_mut();
        if let Some(this) = held.find(|one| one.number == self.number) {
            this.is_ending = true;
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut all = self.busy.all();
        all.held.retain(|one| one.number != self.number);
    }
}

#[cfg(test)]
mod tests {
    use super::InstanceWork::*;
    use super::*;

    const ALL: [InstanceWork; 15] = [
        Install,
        Verify,
        Launch,
        Game,
        Copy,
        Mods,
        Update,
        Undo,
        Apply,
        Packs,
        UpdatePacks,
        ChangePacks,
        Change,
        TestJava,
        Delete,
    ];

    #[test]
    fn whatever_a_player_begins_waits_until_the_games_are_found() {
        let busy = Busy::default();
        let look = busy.look_for_games();
        // The look itself says so.
        let game = busy.begin("one", Game).ok().unwrap();
        let (begun, answers) = std::sync::mpsc::channel();
        for id in ["one", "two"] {
            let (busy, begun) = (busy.clone(), begun.clone());
            std::thread::spawn(move || {
                let answer = busy.begin(id, Delete).err();
                begun.send((id, answer)).unwrap();
            });
        }
        let early = answers.recv_timeout(Duration::from_millis(50));
        assert!(early.is_err(), "{early:?} did not wait");

        drop(look);

        let patience = Duration::from_secs(20);
        let mut all = [(); 2].map(|()| answers.recv_timeout(patience).unwrap());
        all.sort_by_key(|(id, _)| *id);
        assert_eq!(all, [("one", Some(Game)), ("two", None)]);
        drop(game);
    }

    /// What may begin while `goes_on` does.
    fn beside(goes_on: InstanceWork, is_ending: bool) -> Vec<InstanceWork> {
        let busy = Busy::default();
        let held = busy.begin("one", goes_on).ok().unwrap();
        if is_ending {
            held.is_ending();
        }
        let begins = |work: &InstanceWork| match busy.begin("one", *work) {
            Ok(_) => true,
            Err(in_the_way) => {
                assert_eq!(in_the_way, goes_on);
                false
            }
        };
        ALL.into_iter().filter(begins).collect()
    }

    /// Shader packs have works of their own, so that work with one kind of packs is not in the way of the other.
    #[test]
    fn shader_packs_have_the_rules_of_resource_packs() {
        let pairs = [
            (Packs, Shaders),
            (UpdatePacks, UpdateShaders),
            (ChangePacks, ChangeShaders),
        ];
        let others = ALL
            .into_iter()
            .filter(|work| pairs.iter().all(|(pack, _)| pack != work));
        for (work, is_ending) in others.flat_map(|work| [(work, false), (work, true)]) {
            for (pack, shader) in pairs {
                let both = [pack, shader].map(|one| {
                    (
                        one.keeps_out(work, is_ending),
                        work.keeps_out(one, is_ending),
                    )
                });
                assert_eq!(both[0], both[1], "{pack:?} and {work:?}");
            }
        }
        for ((pack, shader), (next, next_shader)) in pairs
            .into_iter()
            .flat_map(|one| pairs.map(|next| (one, next)))
        {
            let alike = pack.keeps_out(next, false);
            assert_eq!(shader.keeps_out(next_shader, false), alike);
            assert!(!pack.keeps_out(next_shader, false) && !shader.keeps_out(next, false));
        }
    }

    /// They are no part of the list above, because they are alike.
    #[test]
    fn what_is_done_to_a_world_waits_for_the_game_a_copy_and_each_other() {
        let worlds = [BackUpWorld, RestoreWorld, DeleteWorld];
        for world in worlds {
            for (work, is_ending) in ALL
                .into_iter()
                .flat_map(|work| [(work, false), (work, true)])
            {
                let keeps_it_out = match work {
                    Copy | Game | Delete => true,
                    Launch => !is_ending,
                    _ => false,
                };
                let begins = may_begin(work, world, is_ending);
                assert_eq!(begins, !keeps_it_out, "{world:?} beside {work:?}");
                let is_kept_out = match work {
                    Copy => true,
                    Launch => !is_ending,
                    _ => false,
                };
                let begins = may_begin(world, work, is_ending);
                assert_eq!(begins, !is_kept_out, "{work:?} beside {world:?}");
            }
            for other in worlds {
                assert!(!may_begin(world, other, true));
            }
        }
    }

    #[test]
    fn a_backup_goes_while_nothing_reads_it() {
        let all = ALL
            .into_iter()
            .chain([BackUpWorld, RestoreWorld, DeleteWorld]);
        for work in all {
            let reads = matches!(work, Copy | RestoreWorld);
            let begins = may_begin(work, DeleteBackup, false);
            assert_eq!(begins, !reads && work != Delete, "beside {work:?}");
            assert_eq!(may_begin(DeleteBackup, work, false), !reads, "{work:?}");
        }
    }

    fn may_begin(goes_on: InstanceWork, next: InstanceWork, is_ending: bool) -> bool {
        !goes_on.keeps_out(next, is_ending)
    }

    #[test]
    fn works_with_packs_are_about_their_kind_and_all_others_about_none() {
        let shaders = [Shaders, UpdateShaders, ChangeShaders];
        let groups = [[Packs, UpdatePacks, ChangePacks], shaders];
        let all = ALL.into_iter().chain(shaders);
        let group_of = |work| groups.iter().position(|group| group.contains(&work));
        for one in all.clone() {
            for other in all.clone() {
                let is_same = group_of(one) == group_of(other);
                assert_eq!(
                    one.is_about_the_same(other),
                    is_same,
                    "{one:?} and {other:?}"
                );
            }
        }
    }

    #[test]
    fn what_goes_on_says_what_may_begin_beside_it() {
        for work in [Install, Verify] {
            let expected = [
                Game,
                Copy,
                Mods,
                Update,
                Undo,
                Apply,
                Packs,
                UpdatePacks,
                ChangePacks,
                Change,
                TestJava,
                Delete,
            ];
            assert_eq!(beside(work, false), expected, "{work:?}");
            assert_eq!(beside(work, true), ALL, "{work:?}");
        }
        assert_eq!(
            beside(Launch, false),
            [Game, Copy, Mods, Packs, TestJava, Delete]
        );
        assert_eq!(beside(Launch, true), ALL);
        assert_eq!(
            beside(Game, false),
            [
                Install,
                Verify,
                Copy,
                Mods,
                Packs,
                ChangePacks,
                Change,
                TestJava
            ]
        );
        let all_but_a_copy = [
            Install,
            Verify,
            Launch,
            Game,
            Mods,
            Update,
            Undo,
            Apply,
            Packs,
            UpdatePacks,
            ChangePacks,
            TestJava,
            Delete,
        ];
        assert_eq!(beside(Mods, false), all_but_a_copy);
        let without_a_launch = [
            Install,
            Verify,
            Game,
            Mods,
            Update,
            Undo,
            Apply,
            Packs,
            UpdatePacks,
            ChangePacks,
            TestJava,
            Delete,
        ];
        assert_eq!(beside(Update, false), without_a_launch);
        assert_eq!(beside(Undo, false), without_a_launch);
        let but_change = beside(UpdatePacks, false);
        let but_change = but_change.into_iter().filter(|work| *work != Change);
        let without_a_launch = without_a_launch.into_iter();
        let nor_a_change = without_a_launch.filter(|work| *work != ChangePacks);
        assert_eq!(
            but_change.collect::<Vec<_>>(),
            nor_a_change.collect::<Vec<_>>()
        );
        let free = ALL.into_iter();
        let free = free.filter(|work| !matches!(work, Copy | ChangePacks));
        assert_eq!(beside(UpdatePacks, true), free.collect::<Vec<_>>());
        let all_but_a_copy = ALL.into_iter().filter(|work| *work != Copy);
        let all_but_a_copy: Vec<InstanceWork> = all_but_a_copy.collect();
        assert_eq!(beside(Change, false), all_but_a_copy);
        assert_eq!(beside(ChangePacks, false), all_but_a_copy);
        assert_eq!(
            beside(Copy, false),
            [Install, Verify, Launch, Game, Copy, Packs, TestJava]
        );
        assert_eq!(beside(TestJava, false), ALL);
        assert_eq!(beside(Packs, false), ALL);
        assert_eq!(beside(Delete, false), []);
    }

    #[test]
    fn another_instance_is_free_and_so_is_one_whose_work_is_over() {
        let busy = Busy::default();
        let held = busy.begin("one", Delete).ok().unwrap();
        assert!(busy.begin("two", Delete).is_ok());
        assert_eq!(busy.begin("one", Launch).err(), Some(Delete));

        drop(held);
        assert!(busy.begin("one", Launch).is_ok());
    }

    #[test]
    fn a_delete_waits_for_everything_else() {
        let busy = Busy::default();
        let launch = busy.begin("one", Launch).ok().unwrap();
        let _other = busy.begin("two", Launch).ok().unwrap();
        let delete = busy.begin("one", Delete).ok().unwrap();
        // Also for what was cancelled and is not over.
        launch.is_ending();
        assert!(!busy.is_at_rest("one", &delete, Duration::from_millis(30)));

        std::thread::scope(|scope| {
            scope.spawn(|| {
                sleep(Duration::from_millis(30));
                drop(launch);
            });
            assert!(busy.is_at_rest("one", &delete, Duration::from_secs(20)));
        });
    }
}
