//! Finds the mods that do not fit, most of which stop the game at its start: what each says about itself is held against
//! the others, the version of the game and the loader. A launch asks before the game starts, and so can anybody
//! else. What a mod says in a way that nobody knows is no finding.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use specta::Type;

use super::about::{About, Packed, Unreadable, shown};
use super::add::Adder;
use super::change::ModChange;
use super::folder;
use super::lock::{Lock, Waiting};
use super::plan::projects_needed;
use super::version::{Version, allows};
use crate::instance::{self, Instance};
use crate::meta::versions::Kind;
use crate::net::sha512_of;
use crate::signs::on_one_line;
use crate::store::on_the_disk;

/// What is there without a file in the folder: the game, and what comes with the loader.
const GAME: &str = "minecraft";
const LOADER: &str = "fabricloader";
/// The Java of a version is chosen by the launcher.
const NOT_CHECKED: [&str; 2] = ["java", "mixinextras"];

/// The library that nearly every mod needs. Mods name it, or one of the many parts that are packed into it.
const FABRIC_API: &str = "fabric-api";
const FABRIC_API_NAME: &str = "Fabric API";
const FABRIC_API_PROJECT: &str = "P7dR8mSH";

/// How many of the things that a mod asks for are looked at, and how many findings there are. The mods with the most
/// ask for some 60.
const MOST_ASKED: usize = 500;
const MOST_FOUND: usize = 100;

/// Something about the mods of an instance that does not fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModFinding {
    pub problem: ModFault,
    /// What the mod does not have or does not run with: the name of a mod, or a version of the game or the loader.
    pub other: String,
    /// The ID of what is missing, as the mods write it. Unlike `other` it stays when the source has answered.
    pub needs: String,
    /// The mods that it is about. The first is the one to turn off or to remove.
    pub mods: Vec<FaultyMod>,
    /// Whether any of them would do as well, because nobody can tell which one the player wants.
    pub is_either: bool,
    /// The file of the mod that is missing, when it is there and off.
    pub off: Option<String>,
    /// The project of the mod that is missing, when the launcher knows where it is.
    pub project: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ModFault {
    /// All of `mods` need `other`, which is not there or off.
    Missing,
    /// The mod needs another version of `other`, which is there.
    OtherBuild,
    /// The mod does not run together with `other`, which is the second of `mods`.
    Together,
    /// The mod is for another version of the game than `other`.
    OtherGame,
    /// The mod is for another version of the loader than `other`.
    OtherLoader,
    /// Two files of the same mod. The game takes one of them, and starts.
    Twice,
    /// Two mods of which one stands for the other. The game takes one of them, and starts when that one fits.
    SameId,
}

impl ModFault {
    /// Whether the game stops at its start because of it.
    pub(crate) fn stops_the_game(self) -> bool {
        !matches!(self, Self::Twice | Self::SameId)
    }
}

impl ModFinding {
    fn of(problem: ModFault, other: &str, mods: Vec<FaultyMod>) -> Self {
        Self {
            problem,
            other: other.to_owned(),
            needs: String::new(),
            mods,
            is_either: false,
            off: None,
            project: None,
        }
    }

    fn adds(&mut self, mods: Vec<FaultyMod>) {
        for one in mods {
            if !self.mods.contains(&one) {
                self.mods.push(one);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FaultyMod {
    /// The name of its file as it is now.
    pub file: String,
    pub name: String,
    /// In whatever form its authors write one. It can be empty.
    pub version: String,
}

/// A mod of the folder.
struct There {
    path: PathBuf,
    about: About,
    version: Option<Version>,
    this: FaultyMod,
}

impl There {
    /// Nothing for a file that is no mod for Fabric.
    fn read(path: PathBuf) -> Option<Result<Self, Unreadable>> {
        let about = match About::look(&path)? {
            Ok(about) => about,
            Err(unreadable) => return Some(Err(unreadable)),
        };
        let this = FaultyMod {
            file: path.file_name()?.to_string_lossy().into_owned(),
            name: about.name_in(&path),
            version: about.version(),
        };
        Some(Ok(Self {
            version: Version::read(&this.version),
            path,
            about,
            this,
        }))
    }

    fn has(&self, id: &str) -> bool {
        self.about.ids().any(|own| own == id)
    }
}

/// Looks at the mods of an instance as they will be at the next start of its game: `waiting` is what happens to
/// them when a game that runs has ended. Without a loader nothing reads them. It blocks.
///
/// Of all mods with the same ID the loader takes one, whichever fits, also one that is packed into another. So a
/// mod lacks something only when none of them will do. The table in the tests has what the real one does.
pub(crate) fn look(folder: &Path, instance: &Instance, waiting: &[Waiting]) -> Vec<ModFinding> {
    let Some(loader) = &instance.loader else {
        return Vec::new();
    };
    let files = files_in(folder, waiting);
    let (mut on, mut off, mut is_all) = (Vec::new(), Vec::new(), true);
    for (path, is_on) in files {
        match There::read(path) {
            Some(Ok(one)) if is_on => on.push(one),
            Some(Ok(one)) => off.push(one),
            // It has IDs that nobody knows.
            Some(Err(Unreadable)) => is_all &= !is_on,
            None => {}
        }
    }
    on.sort_by_cached_key(|one| (one.this.name.to_lowercase(), one.this.file.clone()));
    // The loader reads a mod for servers and does not load it: what it asks for does not matter.
    let (servers, on): (Vec<There>, Vec<There>) =
        on.into_iter().partition(|one| one.about.is_for_a_server());
    let mut among = Among {
        // The versions of a snapshot have an order that only the loader knows.
        game: (instance.game.kind == Kind::Release)
            .then(|| Version::read(&instance.game.version))
            .flatten(),
        loader: Version::read(&loader.version),
        on: &on,
        servers: &servers,
        packed: Vec::new(),
    };
    let mut judged = among.judge();
    // To look into the mods takes longer, and is of use only when something is not there otherwise.
    if judged.iter().any(|taken| !taken.wrongs.is_empty()) {
        for one in &on {
            let inside = one.about.inside(&one.path, &|about| among.runs_here(about));
            is_all &= inside.is_all;
            if !is_all {
                break;
            }
            among.packed.extend(inside.mods);
        }
        judged = among.judge();
        if !is_all {
            // What is not there can be in what cannot be read.
            for taken in &mut judged {
                taken.wrongs.retain(|wrong| !wrong.is_about_mods());
            }
        }
    }
    let versions = [&instance.game.version, &loader.version];
    in_words(&judged, &on, &off, versions)
}

/// The mods in the folder, and whether each will be on.
fn files_in(folder: &Path, waiting: &[Waiting]) -> Vec<(PathBuf, bool)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let files = files
        .map(|entry| entry.path())
        .filter(|path| path.is_file());
    let files = files.filter_map(|path| {
        let (_, is_on) = folder::mod_name(&path)?;
        let name = path.file_name()?.to_string_lossy();
        // Another file with that name is left alone.
        let mut waiting = waiting.iter().filter(|one| one.file == name);
        let waits = waiting.find(|one| sha512_of(&path).is_ok_and(|sha512| sha512 == one.sha512));
        match waits.map(|one| one.change) {
            Some(ModChange::Remove) => None,
            Some(ModChange::TurnOn) => Some((path, true)),
            Some(ModChange::TurnOff) => Some((path, false)),
            Some(ModChange::Keep) | None => Some((path, is_on)),
        }
    });
    files.collect()
}

/// What the loader can do with a mod, as far as the IDs say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// It takes this one, or another with the same ID.
    Open,
    /// Nothing else has the ID of this mod, so it has to take it.
    Needed,
    /// It shares an ID with one that is needed, and another has its own ID.
    Out,
}

/// The loader takes at most one mod for each ID, and wants one for the own ID of every file in the folder. An ID that
/// a mod only stands for does not have to be there.
fn fates_of(on: &[There], packed: &[Packed]) -> Vec<Fate> {
    let packed: HashSet<&str> = packed
        .iter()
        .flat_map(|one| one.ids.iter().map(String::as_str))
        .collect();
    let mut by_id: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, one) in on.iter().enumerate() {
        for id in one.about.ids() {
            by_id.entry(id).or_default().push(at);
        }
    }
    let is_alone = |at: usize, fates: &[Fate]| {
        let own = on[at].about.own_id();
        let mut all = by_id.get(own).into_iter().flatten();
        !packed.contains(own) && all.all(|other| *other == at || fates[*other] == Fate::Out)
    };
    let mut fates = vec![Fate::Open; on.len()];
    // Each that is needed can leave another one alone.
    while let Some(at) = (0..on.len()).find(|at| fates[*at] == Fate::Open && is_alone(*at, &fates))
    {
        fates[at] = Fate::Needed;
        for other in on[at].about.ids().flat_map(|id| &by_id[id]) {
            if fates[*other] == Fate::Open && !is_alone(*other, &fates) {
                fates[*other] = Fate::Out;
            }
        }
    }
    fates
}

/// What is wrong with a mod.
enum Wrong<'a> {
    Game,
    Loader,
    /// None of the mods with this ID is there.
    Lacks(&'a str),
    /// None of them has a version that will do. This is one of them.
    Build(String),
    Together(&'a There),
}

impl Wrong<'_> {
    /// Whether it can be different when more mods are known.
    fn is_about_mods(&self) -> bool {
        !matches!(self, Self::Game | Self::Loader)
    }
}

/// A mod that the loader takes, as far as it can be told.
struct Taken<'a> {
    this: &'a There,
    /// When it has nothing wrong, the game starts with it.
    wrongs: Vec<Wrong<'a>>,
    /// The files that it leaves out for this one.
    others: Vec<Double<'a>>,
}

/// Two files of which the loader takes one.
struct Double<'a> {
    worse: &'a There,
    better: &'a There,
    /// Whether nobody can tell which of the two is the better one.
    is_equal: bool,
}

/// What the mods are held against.
struct Among<'a> {
    game: Option<Version>,
    loader: Option<Version>,
    on: &'a [There],
    servers: &'a [There],
    packed: Vec<Packed>,
}

impl<'a> Among<'a> {
    fn judge(&self) -> Vec<Taken<'a>> {
        let fates = fates_of(self.on, &self.packed);
        let mut all: Vec<_> = self.on.iter().zip(&fates).enumerate().collect();
        let mut wrongs: Vec<_> = all
            .iter()
            .map(|(_, (one, _))| self.wrongs_of(one, &fates))
            .collect();
        // What is needed comes first, then one that fits before one that does not, and then the newer one.
        all.sort_by_key(|(at, (one, fate))| {
            (
                **fate != Fate::Needed,
                !wrongs[*at].is_empty(),
                Reverse(&one.version),
                &one.this.file,
            )
        });
        let mut ids: HashSet<&str> = HashSet::new();
        let mut taken: Vec<usize> = Vec::new();
        for is_last in [false, true] {
            for (at, (one, fate)) in &all {
                let is_there = ids.contains(one.about.own_id());
                let is_free = is_last || !one.about.ids().any(|id| ids.contains(id));
                let is_new = !taken.contains(at);
                if is_new && (**fate == Fate::Needed || (!is_there && is_free)) {
                    taken.push(*at);
                    ids.extend(one.about.ids());
                }
            }
        }
        taken.sort_unstable();
        let mut doubles: HashMap<usize, Vec<Double>> = HashMap::new();
        for (at, one) in self.on.iter().enumerate() {
            let own = one.about.own_id();
            let mut better = taken.iter().filter(|_| !taken.contains(&at));
            if let Some(by) = better.find(|by| self.on[**by].has(own)) {
                let fits = [at, *by].map(|at| wrongs[at].is_empty());
                let double = double_of([one, &self.on[*by]], fits);
                doubles.entry(*by).or_default().push(double);
            }
        }
        let needed = taken.iter().filter(|at| fates[**at] == Fate::Needed);
        let needed: Vec<usize> = needed.copied().collect();
        let taken = taken.into_iter().map(|at| {
            let this = &self.on[at];
            let mut its = std::mem::take(&mut wrongs[at]);
            if self.is_packed(this.about.own_id()) {
                // The loader takes that one then.
                its.clear();
            }
            if fates[at] == Fate::Needed {
                let others = needed.iter().filter(|other| **other > at);
                let others = others.map(|other| &self.on[*other]);
                let clash = others.filter(|other| other.about.ids().any(|id| this.has(id)));
                its.extend(clash.map(Wrong::Together));
            }
            Taken {
                this,
                wrongs: its,
                others: doubles.remove(&at).unwrap_or_default(),
            }
        });
        taken.collect()
    }

    fn is_packed(&self, id: &str) -> bool {
        let mut ids = self.packed.iter().flat_map(|one| &one.ids);
        ids.any(|own| own == id)
    }

    /// Whether a mod is made for this version of the game and the loader. The loader leaves out one that is packed
    /// into another when it is not.
    fn runs_here(&self, about: &About) -> bool {
        [GAME, LOADER].iter().all(|here| {
            let version = self.version_of(here);
            let is_asked = about.depends.get(*here);
            let mut broken = about.breaks().filter(|(id, _)| id == here);
            !is_asked.is_some_and(|asked| is_wrong(asked, version))
                && !broken.any(|(_, asked)| is_broken(asked, version))
        })
    }

    /// The version of the game or of the loader.
    fn version_of(&self, id: &str) -> Option<&Version> {
        match id {
            GAME => self.game.as_ref(),
            _ => self.loader.as_ref(),
        }
    }

    fn wrongs_of(&self, one: &'a There, fates: &[Fate]) -> Vec<Wrong<'a>> {
        let depends = one.about.depends.iter().take(MOST_ASKED);
        let depends = depends.filter_map(|(id, asked)| self.lacks(id, asked, fates));
        let breaks = one.about.breaks().take(MOST_ASKED);
        let breaks = breaks.filter_map(|(id, asked)| self.breaks(one, id, asked, fates));
        depends.chain(breaks).collect()
    }

    /// The files with this ID that the loader can take.
    fn files(&self, id: &str, fates: &[Fate]) -> Vec<&'a There> {
        let files = self.on.iter().zip(fates);
        let files = files.filter(|(one, fate)| **fate != Fate::Out && one.has(id));
        files.map(|(one, _)| one).collect()
    }

    /// The versions of everything with this ID, and the name of one that the player has put there.
    fn those(&self, id: &str, fates: &[Fate]) -> (Vec<Option<&Version>>, Option<String>) {
        let mut files = self.files(id, fates);
        files.extend(self.servers.iter().filter(|one| one.has(id)));
        let packed = self
            .packed
            .iter()
            .filter(|one| one.ids.iter().any(|own| own == id));
        let packed: Vec<&Packed> = packed.collect();
        let name = files.first().map(|one| one.this.name.clone());
        let name = name.or_else(|| Some(packed.first()?.name.clone()));
        let versions = files.iter().map(|one| one.version.as_ref());
        let versions = versions.chain(packed.iter().map(|one| one.version.as_ref()));
        (versions.collect(), name)
    }

    fn lacks(&self, id: &'a str, asked: &Value, fates: &[Fate]) -> Option<Wrong<'a>> {
        if NOT_CHECKED.contains(&id) {
            return None;
        }
        if id == GAME {
            return is_wrong(asked, self.version_of(id)).then_some(Wrong::Game);
        }
        if id == LOADER {
            return is_wrong(asked, self.version_of(id)).then_some(Wrong::Loader);
        }
        let (versions, name) = self.those(id, fates);
        let Some(name) = name else {
            return Some(Wrong::Lacks(id));
        };
        versions
            .into_iter()
            .all(|version| is_wrong(asked, version))
            .then_some(Wrong::Build(name))
    }

    fn breaks(&self, one: &'a There, id: &str, asked: &Value, fates: &[Fate]) -> Option<Wrong<'a>> {
        if id == GAME {
            return is_broken(asked, self.version_of(id)).then_some(Wrong::Game);
        }
        if id == LOADER {
            return is_broken(asked, self.version_of(id)).then_some(Wrong::Loader);
        }
        // The loader leaves out one that is only packed into another.
        let other = *self.files(id, fates).first()?;
        let is_itself = other.path == one.path;
        let (versions, _) = self.those(id, fates);
        let is_all = versions
            .into_iter()
            .all(|version| is_broken(asked, version));
        (!is_itself && is_all).then_some(Wrong::Together(other))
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
    let is_same = one.about.is_the_same_as(&taken.about);
    let is_a_copy = is_same && one.this.version == taken.this.version;
    let (worse, better) = match fits {
        // It is taken because nothing else has its ID.
        [true, false] => (taken, one),
        _ => (one, taken),
    };
    Double {
        worse,
        better,
        // The versions of two mods say nothing about each other.
        is_equal: is_as_good && !(is_same && is_older) && !is_a_copy,
    }
}

/// What the player gets to know.
fn in_words(
    judged: &[Taken],
    on: &[There],
    off: &[There],
    [game, loader]: [&String; 2],
) -> Vec<ModFinding> {
    let mut all: Vec<ModFinding> = Vec::new();
    let mut pairs = HashSet::new();
    for taken in judged {
        for double in &taken.others {
            let Double { worse, better, .. } = double;
            let problem = match worse.about.is_the_same_as(&better.about) {
                true => ModFault::Twice,
                false => ModFault::SameId,
            };
            let mods = vec![worse.this.clone(), better.this.clone()];
            let mut finding = ModFinding::of(problem, &better.this.name, mods);
            finding.is_either = double.is_equal;
            put(&mut all, finding);
        }
        let best = taken.this;
        let one = || vec![best.this.clone()];
        for wrong in &taken.wrongs {
            match wrong {
                Wrong::Game => put(&mut all, ModFinding::of(ModFault::OtherGame, game, one())),
                Wrong::Loader => {
                    put(
                        &mut all,
                        ModFinding::of(ModFault::OtherLoader, loader, one()),
                    );
                }
                Wrong::Build(name) => {
                    put(&mut all, ModFinding::of(ModFault::OtherBuild, name, one()));
                }
                Wrong::Together(other) => {
                    // Each can say it of the other.
                    let mut pair = [&best.path, &other.path];
                    pair.sort();
                    if pairs.insert(pair) {
                        let mods = vec![best.this.clone(), other.this.clone()];
                        let mut finding =
                            ModFinding::of(ModFault::Together, &other.this.name, mods);
                        finding.is_either = true;
                        put(&mut all, finding);
                    }
                }
                Wrong::Lacks(id) => {
                    put(&mut all, missing(id, best, on, off));
                }
            }
        }
    }
    all
}

/// Adds a finding, unless it is there. All mods that lack the same are one.
fn put(all: &mut Vec<ModFinding>, finding: ModFinding) {
    let is_missing = finding.problem == ModFault::Missing;
    let same = |other: &&mut ModFinding| match is_missing {
        true => other.problem == ModFault::Missing && other.needs == finding.needs,
        false => **other == finding,
    };
    let is_full = all.len() >= MOST_FOUND;
    match all.iter_mut().find(same) {
        Some(same) => same.adds(finding.mods),
        // Nobody reads more of them, and a mod can ask for whatever it likes.
        None if is_full => {}
        None => all.push(finding),
    }
}

/// What a mod lacks.
fn missing(id: &str, one: &There, on: &[There], off: &[There]) -> ModFinding {
    let is_of_the_api = is_of_the_api(id);
    let whole = if is_of_the_api { FABRIC_API } else { id };
    let mods = vec![one.this.clone()];
    if let Some(host) = on.iter().find(|host| is_of_the_api && host.has(whole)) {
        // It is there, and is too old or too new to have this part.
        return ModFinding::of(ModFault::OtherBuild, &host.this.name, mods);
    }
    let turned_off = off.iter().find(|host| host.has(whole));
    let name = match (turned_off, is_of_the_api) {
        (Some(host), _) => host.this.name.clone(),
        (None, true) => FABRIC_API_NAME.to_owned(),
        (None, false) => shown(id),
    };
    let mut finding = ModFinding::of(ModFault::Missing, &name, mods);
    finding.needs = whole.to_owned();
    match turned_off {
        Some(host) => finding.off = Some(host.this.file.clone()),
        None if is_of_the_api => finding.project = Some(FABRIC_API_PROJECT.to_owned()),
        None => {}
    }
    finding
}

/// Whether an ID is Fabric API or one of its parts: "fabric-rendering-v1".
fn is_of_the_api(id: &str) -> bool {
    let is_numbered = |id: &str| {
        let end = id.rsplit_once("-v").map(|(_, number)| number);
        end.is_some_and(|number| {
            !number.is_empty() && number.bytes().all(|sign| sign.is_ascii_digit())
        })
    };
    // That one is by somebody else.
    let is_other = id == "fabric-permissions-api-v0";
    ["fabric", FABRIC_API, "fabric-api-base"].contains(&id)
        || (id.starts_with("fabric-") && is_numbered(id) && !is_other)
}

/// The letters and digits of a name, by which an ID and the name of a project can be the same.
fn plain(name: &str) -> String {
    let signs = name.chars().filter(|sign| sign.is_alphanumeric());
    signs.flat_map(char::to_lowercase).collect()
}

impl Adder {
    /// What about the mods of an instance does not fit. `with_projects` asks the source as well which mods can be
    /// installed against it.
    pub async fn findings(
        &self,
        id: &str,
        with_projects: bool,
    ) -> crate::error::Result<Vec<ModFinding>> {
        let this = id.to_owned();
        let look = move |root: &Path| {
            let instance = instance::one(root, &this)?;
            // With a lockfile that is damaged nothing waits.
            let lock = Lock::read(&instance::folder_of(root, &this)?).unwrap_or_default();
            Ok(look(
                &instance::mods_of(root, &this)?,
                &instance,
                &lock.waiting,
            ))
        };
        let mut found = on_the_disk(&self.root, look).await?;
        if with_projects {
            self.look_for_projects(id, &mut found).await?;
        }
        let mut all: Vec<ModFinding> = Vec::new();
        for finding in found {
            let is_same = |other: &&mut ModFinding| {
                finding.project.is_some() && other.project == finding.project
            };
            // Two IDs can be in one file.
            match all.iter_mut().find(is_same) {
                Some(same) => same.adds(finding.mods),
                None => all.push(finding),
            }
        }
        Ok(all)
    }

    /// Finds the projects of what is missing. Only one that the authors of the mod name on its page counts:
    /// anybody can give a project the ID of another mod as its name.
    async fn look_for_projects(
        &self,
        id: &str,
        found: &mut [ModFinding],
    ) -> crate::error::Result<()> {
        let is_open = |finding: &ModFinding| {
            finding.problem == ModFault::Missing
                && finding.off.is_none()
                && finding.project.is_none()
        };
        let open: Vec<&ModFinding> = found.iter().filter(|one| is_open(one)).collect();
        if open.is_empty() {
            return Ok(());
        }
        // How many a mod lacks, by its file.
        let mut lacks: HashMap<String, usize> = HashMap::new();
        for file in open.iter().flat_map(|one| &one.mods) {
            *lacks.entry(file.file.clone()).or_default() += 1;
        }
        let names: Vec<String> = lacks.keys().cloned().collect();
        let folder = instance::mods_of(&self.root, id)?;
        let hashes: HashMap<String, String> = on_the_disk(&folder, move |folder| {
            let files = names.into_iter();
            let files = files.filter_map(|name| Some((folder::one(folder, &name).ok()??, name)));
            Ok(files.map(|(file, name)| (name, file.sha512)).collect())
        })
        .await?;
        let asked: Vec<String> = hashes.values().cloned().collect();
        let builds = self.source.builds_of(&asked).await?;
        let there = self.there(id).await?;
        // The projects that each file needs and that are not there.
        let mut candidates: HashMap<&str, BTreeSet<String>> = HashMap::new();
        for (file, sha512) in &hashes {
            if let Some(build) = builds.get(sha512) {
                let needed = projects_needed(build, builds.values()).flatten();
                let needed = needed.filter(|one| !there.contains(one) && one != FABRIC_API_PROJECT);
                candidates.insert(file, needed.collect());
            }
        }
        let projects: BTreeSet<String> = candidates.values().flatten().cloned().collect();
        let mut known = HashMap::new();
        for project in projects {
            if let Some(details) = self.source.project(&project).await? {
                known.insert(project, details.project);
            }
        }
        for one in found.iter_mut().filter(|one| is_open(one)) {
            let wanted = plain(&one.needs);
            let project = one.mods.iter().find_map(|needing| {
                let all = candidates.get(needing.file.as_str())?;
                let is_it = |project: &&String| {
                    let known = known.get(*project);
                    known.is_some_and(|it| {
                        [&it.slug, &it.name]
                            .map(|name| plain(name))
                            .contains(&wanted)
                    })
                };
                let is_only = all.len() == 1 && lacks.get(&needing.file) == Some(&1);
                let by_name = all.iter().find(is_it);
                by_name.or_else(|| all.first().filter(|_| is_only))
            });
            if let Some(project) = project.and_then(|project| known.get(project)) {
                one.other = on_one_line(&project.name);
                one.project = Some(project.id.clone());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
