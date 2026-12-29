//! Which mods of a folder Fabric Loader takes, and what is wrong with them then.
//!
//! Each ID of a file in the folder, its own or one that it stands for, has to come from exactly one mod. That can be
//! another file, or one that is packed into a file that is taken. The loader takes any choice in which nothing is
//! wrong, and stops when there is none. The table in the tests has what the real one does.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::super::about::{About, LOADER, LONGEST_ID, Packed};
use super::super::version::{Version, allows};
use super::There;

/// The game is there without a file in the folder, as the loader is and what comes with it.
const GAME: &str = "minecraft";
/// The Java of a version is chosen by the launcher.
const NOT_CHECKED: [&str; 2] = ["java", "mixinextras"];

/// How many of the things that a mod asks for are looked at. The mods with the most ask for some 60.
pub(super) const MOST_ASKED: usize = 500;

/// How many steps are tried to find a choice in which nothing is wrong. Without files that share an ID there is one.
const MOST_STEPS: usize = 500;

/// How long they are tried in all. The player waits for the game meanwhile.
pub(super) const LONGEST_SEARCH: Duration = Duration::from_secs(3);

/// How much a search may still do.
struct Search {
    steps: usize,
    until: Option<Instant>,
    /// Whether it ended before it had tried everything.
    is_given_up: bool,
}

impl Search {
    /// Takes one step, unless there is none left.
    fn goes_on(&mut self) -> bool {
        let is_late = self.until.is_some_and(|until| Instant::now() >= until);
        self.is_given_up |= is_late || self.steps == 0;
        self.steps = self.steps.saturating_sub(1);
        !self.is_given_up
    }
}

/// What becomes of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// This one or another.
    Open,
    Taken,
    Out,
}

/// What a mod is called, and its file unless it is packed into another one.
type Host<'a, 'b> = (&'b str, Option<&'a There>);

/// What is wrong with a mod.
pub(super) enum Wrong<'a> {
    Game,
    Loader,
    /// None of the mods with this ID is there.
    Lacks(&'a str),
    /// None of those with this ID has a version that will do. Then the name of one of them, and its file unless it is
    /// packed into another one.
    Build(&'a str, String, Option<&'a There>),
    Together(&'a There),
    /// Both have the same ID, and each has another that nothing else has.
    SameId(&'a There),
}

impl Wrong<'_> {
    /// Whether it can be different when more mods are known.
    pub fn is_about_mods(&self) -> bool {
        !matches!(self, Self::Game | Self::Loader)
    }
}

/// A mod that the loader takes, as far as it can be told.
pub(super) struct Taken<'a> {
    pub this: &'a There,
    /// When it has nothing wrong, the game starts with it.
    pub wrongs: Vec<Wrong<'a>>,
    /// The files that the loader leaves out for this one.
    pub others: Vec<Double<'a>>,
}

/// Two files of which the loader takes one.
pub(super) struct Double<'a> {
    pub worse: &'a There,
    pub better: &'a There,
    /// Whether nobody can tell which of the two is the better one.
    pub is_equal: bool,
    /// Whether it is the same version of the same mod twice.
    is_a_copy: bool,
}

/// A mod that is packed into a file.
struct Inner {
    /// The file.
    host: usize,
    about: Packed,
}

/// The mods, and what they are held against.
pub(super) struct Among<'a> {
    game: Option<Version>,
    loader: Option<Version>,
    on: &'a [There],
    servers: &'a [There],
    /// The files that have an ID.
    by_id: HashMap<&'a str, Vec<usize>>,
    packed: Vec<Inner>,
    /// Those that are packed into a file and have an ID.
    packed_by_id: HashMap<String, Vec<usize>>,
}

impl<'a> Among<'a> {
    /// The mods that are on, those for servers only, and the versions of the game and the loader.
    pub fn of(on: &'a [There], servers: &'a [There], [game, loader]: [Option<Version>; 2]) -> Self {
        let mut by_id: HashMap<&str, Vec<usize>> = HashMap::new();
        for (at, one) in on.iter().enumerate() {
            for id in &one.ids {
                by_id.entry(id).or_default().push(at);
            }
        }
        Self {
            game,
            loader,
            on,
            servers,
            by_id,
            packed: Vec::new(),
            packed_by_id: HashMap::new(),
        }
    }

    /// Looks into the files as well, and says whether all could be read.
    pub fn look_inside(&mut self) -> bool {
        for (host, one) in self.on.iter().enumerate() {
            let inside = one.about.inside(&one.path, &|about| self.runs_here(about));
            if !inside.is_all {
                return false;
            }
            for about in inside.mods {
                for id in &about.ids {
                    let all = self.packed_by_id.entry(id.clone()).or_default();
                    all.push(self.packed.len());
                }
                self.packed.push(Inner { host, about });
            }
        }
        true
    }

    /// Whether a mod with this ID is there, as far as was looked.
    pub fn has(&self, id: &str) -> bool {
        self.by_id.contains_key(id) || self.packed_by_id.contains_key(id)
    }

    /// The mods that the loader takes. When something is wrong with every choice, it is one with little wrong. A
    /// search that is not done at the given moment is given up, and then only what is wrong in every choice counts.
    pub fn judge(&self, until: Instant) -> Vec<Taken<'a>> {
        // One without an ID stands beside all others.
        let begin = self.on.iter().map(|one| match one.ids.is_empty() {
            true => Fate::Taken,
            false => Fate::Open,
        });
        let mut begin: Vec<Fate> = begin.collect();
        self.take_what_is_alone(&mut begin);
        // What is wrong with these is wrong in every choice.
        let mut known: HashSet<usize> = self.with_wrongs(&begin).collect();
        known.extend(self.without_a_fitting_one(&begin));
        let mut search = Search {
            steps: MOST_STEPS,
            until: Some(until),
            is_given_up: false,
        };
        let fates = self.choose(begin.clone(), Some(&known), &mut search);
        let is_solved = fates.is_some();
        // This one takes the first choice there is, and does not go back.
        let mut any = Search {
            steps: usize::MAX,
            until: None,
            is_given_up: false,
        };
        let fates = fates.or_else(|| self.choose(begin.clone(), None, &mut any));
        let fates = fates.unwrap_or_else(|| begin.clone());
        let mut wrongs: HashMap<usize, Vec<Wrong>> = HashMap::new();
        for at in self.with(&fates, Fate::Taken) {
            // The choice that was taken then says nothing about the others.
            let fates = if search.is_given_up { &begin } else { &fates };
            let counts = !search.is_given_up || known.contains(&at);
            let all = counts.then(|| self.wrongs_of(at, fates));
            wrongs.insert(at, all.unwrap_or_default());
        }
        if !is_solved && !search.is_given_up && wrongs.values().all(Vec::is_empty) {
            for (at, other) in self.lost(&fates) {
                wrongs.entry(at).or_default().push(Wrong::SameId(other));
            }
        }

        let mut others: HashMap<usize, Vec<Double>> = HashMap::new();
        for at in self.with(&fates, Fate::Out) {
            // None when the one that is taken is packed into another. There is nothing to do about that.
            let own = self.on[at].ids.first();
            let by = own.and_then(|own| self.files(own, &fates).first().copied());
            if let Some(by) = by {
                let fits = [at, by].map(|at| self.wrongs_of(at, &fates).is_empty());
                let mut double = double_of([&self.on[at], &self.on[by]], fits);
                double.is_equal |= search.is_given_up && !double.is_a_copy;
                others.entry(by).or_default().push(double);
            }
        }
        let taken = self.with(&fates, Fate::Taken).map(|at| Taken {
            this: &self.on[at],
            wrongs: wrongs.remove(&at).unwrap_or_default(),
            others: others.remove(&at).unwrap_or_default(),
        });
        taken.collect()
    }

    fn with(&self, fates: &[Fate], fate: Fate) -> impl Iterator<Item = usize> {
        let all = 0..self.on.len();
        all.filter(move |at| fates[*at] == fate)
    }

    fn with_wrongs(&self, fates: &[Fate]) -> impl Iterator<Item = usize> {
        let taken = self.with(fates, Fate::Taken);
        taken.filter(|at| !self.wrongs_of(*at, fates).is_empty())
    }

    /// The files that are open, have something wrong in every choice, and share an ID with none that is better. One of
    /// them is always taken.
    fn without_a_fitting_one(&self, begin: &[Fate]) -> HashSet<usize> {
        let open = self.with(begin, Fate::Open);
        let wrong: HashSet<usize> = open
            .filter(|at| !self.wrongs_of(*at, begin).is_empty())
            .collect();
        let ids = self.by_id.keys().filter(|id| {
            let mut files = self.files(id, begin).into_iter();
            files.all(|at| wrong.contains(&at)) && self.packed(id, begin).next().is_none()
        });
        ids.flat_map(|id| self.files(id, begin)).collect()
    }

    /// The files that are left out although nothing else has one of their IDs, each behind the one that is in its way.
    fn lost(&self, fates: &[Fate]) -> Vec<(usize, &'a There)> {
        let out = self.with(fates, Fate::Out);
        let lost = out.filter(|at| self.is_the_last(*at, fates));
        let pairs = lost.filter_map(|at| {
            // What could have stood for it is packed into a file. It shares an ID with one that is taken, or the
            // file does.
            let packed = self.on[at].ids.iter();
            let packed = packed.flat_map(|id| self.packed_by_id.get(id).into_iter().flatten());
            let packed = packed.map(|inner| &self.packed[*inner]);
            let mut ids = packed.flat_map(|one| one.about.ids.iter().chain(&self.on[one.host].ids));
            let rival = ids.find_map(|id| {
                let mut files = self.by_id.get(&**id)?.iter();
                files.find(|other| fates[**other] == Fate::Taken)
            });
            Some((*rival?, &self.on[at]))
        });
        pairs.collect()
    }

    /// Decides about the files that are open, one ID after the other. With `known` nothing may be wrong but with
    /// those, and there is no answer when that cannot be.
    fn choose(
        &self,
        fates: Vec<Fate>,
        known: Option<&HashSet<usize>>,
        search: &mut Search,
    ) -> Option<Vec<Fate>> {
        if !search.goes_on() {
            return None;
        }
        if let Some(known) = known {
            let is_there = |id: &&str| !self.those(id, &fates).0.is_empty();
            if self.with_wrongs(&fates).any(|at| !known.contains(&at))
                || !self.by_id.keys().all(is_there)
            {
                return None;
            }
        }
        let Some(open) = self.with(&fates, Fate::Open).next() else {
            return Some(fates);
        };
        let id = self.on[open].ids.first()?;
        // One that fits comes before one that does not, and then the newer one. In between is a packed one.
        let mut files = self.files(id, &fates);
        files.sort_by_cached_key(|at| {
            let one = &self.on[*at];
            let is_wrong = !self.wrongs_of(*at, &fates).is_empty();
            (is_wrong, Reverse(one.version.clone()), &one.this.file)
        });
        let fitting = files
            .iter()
            .position(|at| !self.wrongs_of(*at, &fates).is_empty());
        let mut ways: Vec<Option<usize>> = files.into_iter().map(Some).collect();
        if self.packed(id, &fates).next().is_some() {
            ways.insert(fitting.unwrap_or(ways.len()), None);
        }
        ways.into_iter().find_map(|way| {
            if search.is_given_up {
                return None;
            }
            let mut next = fates.clone();
            match way {
                Some(at) => self.take(at, &mut next),
                None => {
                    for at in self.files(id, &fates) {
                        if self.is_the_last(at, &next) {
                            return None;
                        }
                        next[at] = Fate::Out;
                    }
                    self.packed(id, &next).next()?;
                }
            }
            self.take_what_is_alone(&mut next);
            self.choose(next, known, search)
        })
    }

    /// Takes each file that has an ID which nothing else can have any more.
    fn take_what_is_alone(&self, fates: &mut [Fate]) {
        let mut is_done = false;
        while !is_done {
            is_done = true;
            for at in 0..fates.len() {
                if fates[at] == Fate::Open && self.is_the_last(at, fates) {
                    self.take(at, fates);
                    is_done = false;
                }
            }
        }
    }

    /// Takes a file, and leaves out those that share an ID with it and that nothing else asks for.
    fn take(&self, at: usize, fates: &mut [Fate]) {
        fates[at] = Fate::Taken;
        for other in self.on[at].ids.iter().flat_map(|id| &self.by_id[&**id]) {
            if fates[*other] == Fate::Open && !self.is_the_last(*other, fates) {
                fates[*other] = Fate::Out;
            }
        }
    }

    /// Whether a file has an ID that no other mod can have.
    fn is_the_last(&self, at: usize, fates: &[Fate]) -> bool {
        self.on[at].ids.iter().any(|id| {
            let mut files = self.by_id[&**id].iter();
            files.all(|other| *other == at || fates[*other] == Fate::Out)
                && !self.packed(id, fates).any(|one| one.host != at)
        })
    }

    /// The files that can have an ID. One that is taken is the one.
    fn files(&self, id: &str, fates: &[Fate]) -> Vec<usize> {
        let all = self.by_id.get(id).into_iter().flatten().copied();
        let mut all: Vec<usize> = all.filter(|at| fates[*at] != Fate::Out).collect();
        if all.iter().any(|at| fates[*at] == Fate::Taken) {
            all.retain(|at| fates[*at] == Fate::Taken);
        }
        all
    }

    /// The mods with an ID that are packed into a file which can be taken.
    fn packed(&self, id: &str, fates: &[Fate]) -> impl Iterator<Item = &Inner> {
        let all = self.packed_by_id.get(id).into_iter().flatten();
        let all = all.map(|at| &self.packed[*at]);
        all.filter(|one| fates[one.host] != Fate::Out && self.is_free(&one.about.ids, fates))
    }

    /// Whether no file that is taken has one of these IDs.
    fn is_free(&self, ids: &[String], fates: &[Fate]) -> bool {
        let files = ids.iter().filter_map(|id| self.by_id.get(&**id));
        !files.flatten().any(|at| fates[*at] == Fate::Taken)
    }

    /// The versions that an ID can have, and the name of one of the mods.
    fn those(&self, id: &str, fates: &[Fate]) -> (Vec<Option<&Version>>, Option<Host<'a, '_>>) {
        let files = self.files(id, fates);
        let is_taken = files.iter().any(|at| fates[*at] == Fate::Taken);
        let files = files.into_iter().map(|at| (&self.on[at], true));
        let servers = self.servers.iter();
        let servers = servers.filter(|one| one.ids.iter().any(|own| own == id));
        // Nobody needs another version of one that the loader does not load.
        let files = files.chain(servers.map(|one| (one, false)));
        let mut all: Vec<(_, Host)> = files
            .map(|(one, is_loaded)| {
                let host = (one.this.name.as_str(), is_loaded.then_some(one));
                (one.version.as_ref(), host)
            })
            .collect();
        if !is_taken {
            let packed = self.packed(id, fates);
            all.extend(packed.map(|one| {
                let host = (one.about.name.as_str(), None);
                (one.about.version.as_ref(), host)
            }));
        }
        let host = all.first().map(|(_, host)| *host);
        (all.into_iter().map(|(version, _)| version).collect(), host)
    }

    fn wrongs_of(&self, at: usize, fates: &[Fate]) -> Vec<Wrong<'a>> {
        let one = &self.on[at];
        let is_short = |id: &str| id.len() <= LONGEST_ID;
        let depends = one.about.depends.iter().filter(|(id, _)| is_short(id));
        let depends = depends.take(MOST_ASKED);
        let depends = depends.filter_map(|(id, asked)| self.lacks(id, asked, fates));
        let breaks = one.about.breaks().filter(|(id, _)| is_short(id));
        let breaks = breaks.take(MOST_ASKED);
        let breaks = breaks.filter_map(|(id, asked)| self.breaks(at, id, asked, fates));
        let mut same = Vec::new();
        if fates[at] == Fate::Taken {
            // One that is left out counts when nothing else has one of its IDs.
            same.extend(one.ids.iter().flat_map(|id| &self.by_id[&**id]).copied());
            same.retain(|other| {
                *other != at && (fates[*other] == Fate::Taken || self.is_the_last(*other, fates))
            });
            same.sort_unstable();
            same.dedup();
        }
        let same = same.into_iter().map(|other| Wrong::SameId(&self.on[other]));
        same.chain(depends).chain(breaks).collect()
    }

    fn lacks(&self, id: &'a str, asked: &Value, fates: &[Fate]) -> Option<Wrong<'a>> {
        if NOT_CHECKED.contains(&id) {
            return None;
        }
        if let Some((version, wrong)) = self.comes_with_it(id) {
            return is_wrong(asked, version).then_some(wrong);
        }
        let (versions, host) = self.those(id, fates);
        let Some((name, file)) = host else {
            return Some(Wrong::Lacks(id));
        };
        let mut versions = versions.into_iter();
        let is_none = versions.all(|version| is_wrong(asked, version));
        is_none.then(|| Wrong::Build(id, name.to_owned(), file))
    }

    fn breaks(&self, at: usize, id: &str, asked: &Value, fates: &[Fate]) -> Option<Wrong<'a>> {
        if let Some((version, wrong)) = self.comes_with_it(id) {
            return is_broken(asked, version).then_some(wrong);
        }
        // The loader leaves out one that is only packed into another, unless a file in the folder has the ID too.
        // A mod that names itself never runs, so nobody has published one.
        let all = self.by_id.get(id)?;
        let files = self.files(id, fates);
        let other = *files.first().or(all.first())?;
        let (versions, _) = self.those(id, fates);
        let mut versions = versions.into_iter();
        let is_broken = versions.all(|version| is_broken(asked, version));
        (other != at && is_broken).then(|| Wrong::Together(&self.on[other]))
    }

    /// The version of the game or of the loader, and what is wrong when it is another one.
    fn comes_with_it(&self, id: &str) -> Option<(Option<&Version>, Wrong<'a>)> {
        match id {
            GAME => Some((self.game.as_ref(), Wrong::Game)),
            LOADER => Some((self.loader.as_ref(), Wrong::Loader)),
            _ => None,
        }
    }

    /// Whether a mod is made for this version of the game and the loader. The loader leaves out one that is packed
    /// into another when it is not.
    fn runs_here(&self, about: &About) -> bool {
        let version = |id: &str| self.comes_with_it(id).map(|(version, _)| version);
        let mut depends = about.depends.iter();
        let mut breaks = about.breaks();
        !depends.any(|(id, asked)| version(id).is_some_and(|version| is_wrong(asked, version)))
            && !breaks
                .any(|(id, asked)| version(id).is_some_and(|version| is_broken(asked, version)))
    }
}

/// Whether a version is another one than a mod asks for. Without one that can be read nobody can tell.
fn is_wrong(asked: &Value, version: Option<&Version>) -> bool {
    version.and_then(|version| allows(asked, version)) == Some(false)
}

/// Whether a version is one that a mod does not run with.
fn is_broken(asked: &Value, version: Option<&Version>) -> bool {
    asked.as_str() == Some("*") || version.and_then(|version| allows(asked, version)) == Some(true)
}

/// A file that is left out, and the one that the loader takes for it. `fits` says of each whether nothing is wrong
/// with it.
fn double_of<'a>([one, taken]: [&'a There; 2], fits: [bool; 2]) -> Double<'a> {
    let is_as_good = fits[0] == fits[1];
    let is_older = one.version.is_some() && one.version < taken.version;
    let is_same = one.is_the_same_as(taken);
    let is_a_copy = is_same && one.this.version == taken.this.version;
    let (worse, better) = match fits {
        // It is taken because nothing else has one of its IDs.
        [true, false] => (taken, one),
        _ => (one, taken),
    };
    Double {
        worse,
        better,
        // The versions of two mods say nothing about each other.
        is_equal: is_as_good && !(is_same && is_older) && !is_a_copy,
        is_a_copy,
    }
}
