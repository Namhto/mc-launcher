//! The instances: one folder for each version of the game that the player has set up. Everything that
//! belongs to one is in `instances/<id>/`, so the player can find, copy and delete it by hand. The folder
//! itself says that there is an instance, and its name is the ID: nothing is kept about it elsewhere, so
//! the list is right whatever was done to the folders meanwhile.

mod colour;
mod copy;

use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use specta::Type;

pub use colour::Colour;
use colour::KeptColour;

use crate::content::folder::mod_name;
use crate::content::packs::made_for::is_chosen_in_game;
use crate::content::packs::{self, PackKind};
use crate::error::{Error, ErrorCode, Result};
use crate::ids::{self, LONGEST_ID};
use crate::install;
use crate::java::{self, Collector, JavaSettings, KeptJava};
use crate::loader::demand::{self, LoaderTooOld};
use crate::loader::{Loader, Played};
use crate::meta::Kind;
use crate::meta::description::is_device;
use crate::settings::GameWindow;
use crate::signs::is_unseen;
use crate::store::{self, Document, patiently};
use crate::text::{Text, fill, say};
use crate::world;

pub use copy::InstanceCopy;
pub(crate) use copy::duplicate;

/// Puts a folder into the recycle bin of the system.
pub type Recycler = Box<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

/// Where the instances are, inside the data folder.
pub(crate) const FOLDER: &str = "instances";

/// Where the game keeps the worlds and looks for resource packs, where a mod loader looks for mods, and Iris for shader
/// packs, below the folder of the game.
const WORLDS: &str = "saves";
const MODS: &str = "mods";
const PACKS: &str = "resourcepacks";
const SHADERS: &str = "shaderpacks";

/// The backups of the worlds, inside the folder of an instance.
const BACKUPS: &str = "backups";

/// What makes a folder an instance.
const FILE: &str = "instance.json";

/// The folder that the game runs in. It has the name of the one that every guide for players speaks of.
pub(crate) const GAME: &str = ".minecraft";

/// How many letters a player can give a name.
pub const LONGEST_NAME: usize = 60;

/// The last second that a date with a year of four digits can hold. A file that names a later one is damaged.
const LAST_SECOND: i64 = 253_402_300_799;

/// The ID of an instance whose name has nothing that could go into one.
const UNNAMED: &str = "instance";

/// Where `instance.json` names the modpack that the instance was made from.
const PACK: &str = "pack";

/// The content of `instance.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    name: String,
    game: Game,
    /// Without one the game runs as Mojang ships it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    loader: Option<Loader>,
    /// When the game was started last from here, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_played: Option<i64>,
    /// The IDs of the mods that added something to worlds when the game was started last from here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    world_mods: Vec<String>,
    /// Without one the game has the window that the settings of the launcher say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<GameWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    java: Option<KeptJava>,
    /// An instance from before has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour: Option<KeptColour>,
    /// The IDs of the presets that were applied to it, in that order. One can be gone meanwhile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    presets: Vec<String>,
    /// What this launcher does not know, such as the settings of a later one. A change leaves it alone.
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

impl Document for Kept {
    const SCHEMA: u32 = 1;
}

/// The version of the game that an instance plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Game {
    /// The ID of the version, such as "26.4.1".
    pub version: String,
    #[serde(rename = "type")]
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    /// The name of its folder.
    pub id: String,
    /// What the player calls it.
    pub name: String,
    pub game: Game,
    /// Without one it is Vanilla.
    pub loader: Option<Loader>,
    /// How many worlds, mods, resource packs and shader packs are in its folder.
    pub worlds: u32,
    pub mods: u32,
    pub resource_packs: u32,
    pub shader_packs: u32,
    /// Its resource pack is chosen in the game alone, because this version keeps that in a way of its own.
    pub pack_in_game: bool,
    /// When it was played last, in seconds since 1970.
    pub last_played: Option<i64>,
    /// The window of the game. Without one it is the usual one of the launcher.
    pub window: Option<GameWindow>,
    /// What it says itself about its Java. The rest comes from its presets and from the launcher.
    pub java: JavaSettings,
    /// Whether everything that the game needs is there.
    pub installed: bool,
    /// The colour of its picture.
    pub colour: Colour,
    /// The IDs of the presets that were applied to it, in that order. One can be gone meanwhile.
    pub presets: Vec<String>,
    /// Whether it was made from a modpack.
    pub modpack: bool,
}

/// What the player chose for a new instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NewInstance {
    pub name: String,
    pub game: Game,
    /// Without one it is Vanilla.
    pub loader: Option<Loader>,
    /// The name of its folder, when the player wants a certain one.
    pub folder: Option<String>,
    /// The memory for the game, in megabytes, when the player wants a certain one.
    pub memory_mb: Option<u32>,
}

/// One setting of an instance and its new value. Unless it says something else, the name of each kind is
/// the name of its field in [`Instance`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum InstanceChange {
    Name(String),
    Window(Option<GameWindow>),
    /// The memory for the game, in megabytes, which is a part of [`Instance::java`].
    Memory(Option<u32>),
    /// How Java frees memory. Nothing to do as the presets and the launcher say.
    Collector(Option<Collector>),
    /// Further options of Java, as the player typed or pasted them in one line. They come behind those that are there.
    AddJavaOptions(String),
    /// Takes one of its own further options away.
    RemoveJavaOption(String),
    /// Does without an option of a preset or of the launcher.
    DropJavaOption(String),
    /// Takes such an option back.
    UseJavaOption(String),
    /// Another version of the loader, or none, which makes it Vanilla. The next launch brings what it needs.
    /// The mods stay as they are: without a loader nothing loads them, and with one they are back.
    Loader(Option<Loader>),
}

/// A folder with an `instance.json` that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct UnusableInstance {
    /// The name of its folder, which is all that is known about it.
    pub id: String,
    /// How many worlds are in it, which nobody should lose with it.
    pub worlds: u32,
    pub problem: Error,
}

/// What a look at the folders found. The one played last comes first, and those that were never played come
/// last, in the order of their names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct Instances {
    pub all: Vec<Instance>,
    pub unusable: Vec<UnusableInstance>,
    /// The ID of the one that was made for the first start, also when it is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
}

/// Looks at every folder of the instances. It changes nothing. What is no instance is passed over: a file,
/// or a folder without an `instance.json`. `root` is the data folder.
pub(crate) fn find(root: &Path) -> Result<Instances> {
    let folder = &root.join(FOLDER);
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Instances::default()),
        Err(error) => return Err(unreadable(folder, &error)),
    };
    let mut found = Instances::default();
    for entry in entries {
        let entry = entry.map_err(|error| unreadable(folder, &error))?;
        let path = entry.path();
        // The ID goes to the UI and comes back, so it has to be a text.
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        if !path.is_dir() {
            continue;
        }
        match store::read::<Kept>(&path.join(FILE)) {
            Ok(Some(kept)) => found.all.push(seen(root, id, kept)),
            Ok(None) => {}
            Err(error) => found.unusable.push(UnusableInstance {
                worlds: worlds_in(&path),
                id,
                problem: error.with_state(say("instance.left-alone")),
            }),
        }
    }
    found.all.sort_by_cached_key(|one| {
        let played = Reverse(one.last_played);
        (played, one.name.to_lowercase(), one.id.clone())
    });
    found.unusable.sort_by(|one, other| one.id.cmp(&other.id));
    Ok(found)
}

impl Instance {
    /// What its game starts with.
    pub(crate) fn played(&self) -> Played {
        played(&self.game, self.loader.as_ref())
    }
}

fn played(game: &Game, loader: Option<&Loader>) -> Played {
    Played {
        game: game.version.clone(),
        loader: loader.cloned(),
    }
}

/// An instance as it is now: what its file says, and what is in its folder.
fn seen(root: &Path, id: String, kept: Kept) -> Instance {
    let folder = root.join(FOLDER).join(&id);
    // A mod that is turned off has another ending, and is one of them all the same.
    let is_mod = |entry: &fs::DirEntry| {
        let path = entry.path();
        mod_name(&path).is_some() && path.is_file()
    };
    // Only a file that was changed by hand has no name, or a longer one than a player can give.
    let is_named = !kept.name.trim().is_empty();
    let name = kept.name.trim().chars().take(LONGEST_NAME).collect();
    Instance {
        colour: kept
            .colour
            .and_then(|colour| colour.known())
            .unwrap_or_else(|| Colour::of_folder(&id)),
        name: if is_named { name } else { id.clone() },
        id,
        worlds: worlds_in(&folder),
        mods: count(&folder.join(GAME).join(MODS), is_mod),
        resource_packs: packs::count(&folder.join(GAME).join(PACKS), PackKind::Resource),
        shader_packs: packs::count(&folder.join(GAME).join(SHADERS), PackKind::Shader),
        pack_in_game: is_chosen_in_game(&kept.game.version),
        installed: install::is_whole(root, &played(&kept.game, kept.loader.as_ref()).id()),
        game: kept.game,
        loader: kept.loader,
        last_played: kept.last_played.filter(|at| (0..=LAST_SECOND).contains(at)),
        window: kept.window,
        java: kept.java.unwrap_or_default().settings,
        presets: kept.presets,
        modpack: kept.rest.get(PACK).is_some_and(|pack| !pack.is_null()),
    }
}

/// The colour for one more instance. When nobody can see the others, any will do.
fn next_colour(root: &Path) -> Colour {
    let others = find(root).map(|found| found.all).unwrap_or_default();
    let used: Vec<Colour> = others.iter().map(|one| one.colour).collect();
    Colour::least_used(&used)
}

/// How many worlds are in the folder of an instance.
fn worlds_in(folder: &Path) -> u32 {
    world::count(&folder.join(GAME).join(WORLDS))
}

/// The worlds of one instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct WorldNames {
    /// The ID of the instance.
    pub instance: String,
    /// In the order of the alphabet.
    pub names: Vec<String>,
}

/// The worlds of every instance that has some.
pub(crate) fn world_names(root: &Path) -> Result<Vec<WorldNames>> {
    let with_worlds = find(root)?.all.into_iter().filter(|one| one.worlds > 0);
    Ok(with_worlds
        .map(|one| WorldNames {
            names: world::names(&root.join(FOLDER).join(&one.id).join(GAME).join(WORLDS)),
            instance: one.id,
        })
        .collect())
}

/// How many entries of a folder are what is looked for. A folder that is not there or cannot be read has
/// none.
fn count(folder: &Path, is_one: impl Fn(&fs::DirEntry) -> bool) -> u32 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    u32::try_from(entries.filter(is_one).count()).unwrap_or(u32::MAX)
}

/// Saves one setting of an instance and leaves the others. The folder keeps its name.
pub(crate) fn change(root: &Path, id: &str, change: InstanceChange) -> Result<Instance> {
    edit(root, id, |kept| {
        match change {
            InstanceChange::Name(name) => kept.name = checked(&name)?,
            InstanceChange::Window(window) => kept.window = window,
            InstanceChange::Memory(memory) => {
                KeptJava::change(&mut kept.java, |java| java.memory_mb = memory);
            }
            InstanceChange::Collector(gc) => {
                KeptJava::change(&mut kept.java, |java| java.gc = gc);
            }
            InstanceChange::AddJavaOptions(line) => {
                let new = java::rows(&line);
                if new.is_empty() {
                    // What was typed can have a token in it.
                    let detail = "no option of Java in the line";
                    let message = say("java.no-option");
                    return Err(Error::new(ErrorCode::InvalidInput, message, detail));
                }
                KeptJava::change(&mut kept.java, |java| {
                    // Java listens to the last one, and that is the one that was typed last.
                    java.extra_args
                        .retain(|one| !new.iter().any(|new| new == one.trim()));
                    for option in new {
                        if !java.extra_args.contains(&option) {
                            java.extra_args.push(option);
                        }
                    }
                });
            }
            InstanceChange::RemoveJavaOption(option) => {
                KeptJava::change(&mut kept.java, |java| {
                    without(&mut java.extra_args, &option)
                });
            }
            InstanceChange::DropJavaOption(option) => {
                KeptJava::change(&mut kept.java, |java| {
                    without(&mut java.dropped_args, &option);
                    java.dropped_args.push(option);
                });
            }
            InstanceChange::UseJavaOption(option) => {
                KeptJava::change(&mut kept.java, |java| {
                    without(&mut java.dropped_args, &option)
                });
            }
            InstanceChange::Loader(loader) => kept.loader = loader,
        }
        Ok(())
    })
}

/// Notes which presets were applied to an instance, in this order. It blocks.
pub(crate) fn set_presets(root: &Path, id: &str, presets: Vec<String>) -> Result<()> {
    edit(root, id, |kept| {
        kept.presets = presets;
        Ok(())
    })
    .map(drop)
}

/// Gives a mod loader to an instance and does something with it, both or none. One that has a loader by now keeps
/// it, because the player has chosen it. The work hears whether this one was given. It blocks.
pub(crate) fn with_loader(
    root: &Path,
    id: &str,
    gets: Option<Loader>,
    work: impl FnOnce(bool) -> Result<()>,
) -> Result<()> {
    let Some(gets) = gets else {
        return work(false);
    };
    let mut is_given = false;
    edit(root, id, |kept| {
        is_given = kept.loader.is_none();
        kept.loader.get_or_insert_with(|| gets.clone());
        Ok(())
    })?;
    work(is_given).inspect_err(|_| {
        let _ = edit(root, id, |kept| {
            if is_given && kept.loader.as_ref() == Some(&gets) {
                kept.loader = None;
            }
            Ok(())
        });
    })
}

/// The mods of an instance that ask for a newer loader than this version. It opens each of them.
pub(crate) fn loader_too_old(root: &Path, id: &str, loader: &str) -> Result<Option<LoaderTooOld>> {
    Ok(demand::too_old(&mods_of(root, id)?, loader))
}

/// The folder that the loader of an instance reads its mods from. It may not be there.
pub(crate) fn mods_of(root: &Path, id: &str) -> Result<PathBuf> {
    Ok(folder_of(root, id)?.join(GAME).join(MODS))
}

/// The folder with the packs of a kind of an instance. It may not be there.
pub(crate) fn packs_of(root: &Path, id: &str, kind: PackKind) -> Result<PathBuf> {
    let folder = kind.pick(PACKS, SHADERS);
    Ok(folder_of(root, id)?.join(GAME).join(folder))
}

/// The folder with the backups of the worlds of an instance. It may not be there.
pub(crate) fn backups_of(root: &Path, id: &str) -> Result<PathBuf> {
    Ok(folder_of(root, id)?.join(BACKUPS))
}

/// The folder with the worlds of an instance. It may not be there.
pub(crate) fn worlds_of(root: &Path, id: &str) -> Result<PathBuf> {
    Ok(folder_of(root, id)?.join(GAME).join(WORLDS))
}

/// The IDs of the mods that added something to the worlds of an instance when its game was started last. It blocks.
pub(crate) fn world_mods(root: &Path, id: &str) -> Result<Vec<String>> {
    let kept: Option<Kept> = store::read(&folder_of(root, id)?.join(FILE))?;
    Ok(kept.map(|kept| kept.world_mods).unwrap_or_default())
}

/// Notes that the game of an instance has started now, with these mods that add something to worlds.
pub(crate) fn is_played(root: &Path, id: &str, world_mods: Vec<String>) -> Result<Instance> {
    edit(root, id, |kept| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        kept.last_played = now.ok().and_then(|now| i64::try_from(now.as_secs()).ok());
        kept.world_mods = world_mods;
        Ok(())
    })
}

/// Takes an option away, however much space somebody has written around it.
fn without(options: &mut Vec<String>, option: &str) {
    options.retain(|one| one.trim() != option.trim());
}

fn edit(root: &Path, id: &str, change: impl FnOnce(&mut Kept) -> Result<()>) -> Result<Instance> {
    // A change reads the file and writes it again, and nothing may come in between.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let file = folder_of(root, id)?.join(FILE);
    let mut kept: Kept = store::read(&file)?.ok_or_else(|| gone(id))?;
    change(&mut kept)?;
    store::write(&file, &kept)?;
    Ok(seen(root, id.to_owned(), kept))
}

/// One instance, by its ID.
pub(crate) fn one(root: &Path, id: &str) -> Result<Instance> {
    let kept = store::read(&folder_of(root, id)?.join(FILE))?;
    Ok(seen(root, id.to_owned(), kept.ok_or_else(|| gone(id))?))
}

/// Whether an instance may be deleted, also when its file cannot be used. The answer is its folder. While
/// there are worlds in it, `typed` has to be its name, or the one of the folder when nobody can read the
/// name.
pub(crate) fn to_delete(root: &Path, id: &str, typed: &str) -> Result<PathBuf> {
    let folder = folder_of(root, id)?;
    let name = match store::read::<Kept>(&folder.join(FILE)) {
        Ok(Some(kept)) => seen(root, id.to_owned(), kept).name,
        Ok(None) => return Err(gone(id)),
        Err(_) => id.to_owned(),
    };
    // A screen shows one space where there are more.
    let words =
        |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_owned).collect() };
    if worlds_in(&folder) > 0 && words(typed) != words(&name) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            say("delete.other-name"),
            format!("{id:?} has worlds, and another name was typed"),
        ));
    }
    Ok(folder)
}

/// Puts the folder of an instance into the recycle bin.
pub(crate) fn delete(folder: &Path, recycle: &Recycler) -> Result<()> {
    recycle(folder).map_err(|error| {
        let detail = format!("{}: {error}", folder.display());
        Error::new(ErrorCode::Storage, say("delete.not-done"), detail)
    })
}

/// The folder of an instance. The ID comes from outside, so it has to be the name of one folder and never
/// a way to another place. A player can give a folder any name that the system allows.
pub(crate) fn folder_of(root: &Path, id: &str) -> Result<PathBuf> {
    let mut parts = Path::new(id).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(name)), None) if name == id => Ok(root.join(FOLDER).join(id)),
        _ => Err(gone(id)),
    }
}

/// The folder that the game of an instance runs in, which is made anew when somebody has taken it away.
/// Only this folder: an instance that was deleted meanwhile does not come back.
pub(crate) fn game_of(root: &Path, id: &str) -> Result<PathBuf> {
    let folder = folder_of(root, id)?.join(GAME);
    match fs::create_dir(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(gone(id)),
        // It can be there, but as a file.
        Err(error) if !folder.is_dir() => Err(store::not_saved(&folder, error)),
        _ => Ok(folder),
    }
}

fn gone(id: &str) -> Error {
    let detail = format!("no instance {id:?}");
    Error::new(ErrorCode::InvalidInput, say("instance.gone"), detail)
}

/// Makes the folder of a new instance. A folder that is there already is never used, whatever is in it.
/// `root` is the data folder.
pub(crate) fn create(root: &Path, wanted: NewInstance) -> Result<Instance> {
    let folder = &root.join(FOLDER);
    let name = checked(&wanted.name)?;
    let game = wanted.game;
    let id = wanted.folder.as_deref().map(checked_id).transpose()?;
    fs::create_dir_all(folder).map_err(|error| not_created(folder, &error))?;
    let (id, path) = match id {
        Some(id) => (id.to_owned(), chosen_folder(folder, id)?),
        None => new_folder(folder, &name)?,
    };
    let mut java = None;
    KeptJava::change(&mut java, |java| java.memory_mb = wanted.memory_mb);
    let kept = Kept {
        name,
        game,
        loader: wanted.loader,
        last_played: None,
        world_mods: Vec::new(),
        window: None,
        java,
        colour: Some(KeptColour::Known(next_colour(root))),
        presets: Vec::new(),
        rest: serde_json::Map::new(),
    };
    // The file comes last: with it the folder is an instance, and all of it is there.
    let made = fs::create_dir(path.join(GAME))
        .map_err(|error| not_created(&path, &error))
        .and_then(|()| store::write(&path.join(FILE), &kept));
    if let Err(error) = made {
        // Only what was made here goes, so these remove a folder only while it is empty.
        let _ = fs::remove_dir(path.join(GAME));
        let _ = fs::remove_dir(&path);
        return Err(error);
    }
    Ok(seen(root, id, kept))
}

/// The name without spaces and unseen signs around it, when it can be one. A name of nothing else would
/// look like none.
pub(crate) fn checked(name: &str) -> Result<String> {
    checked_or(name, say("instance.no-name"))
}

/// The same for a name of something else. `unnamed` is what the player reads about one that is empty.
pub(crate) fn checked_or(name: &str, unnamed: Text) -> Result<String> {
    let name = name.trim_matches(|sign: char| sign.is_whitespace() || is_unseen(sign));
    let refused = |message| {
        Err(Error::new(
            ErrorCode::InvalidInput,
            message,
            for_the_log(name),
        ))
    };
    if name.is_empty() {
        return refused(unnamed);
    }
    if name.chars().count() > LONGEST_NAME {
        let most = LONGEST_NAME.to_string();
        return refused(fill("instance.long-name", &[("most", &most)]));
    }
    if name.chars().any(char::is_control) {
        return refused(say("instance.odd-name"));
    }
    Ok(name.to_owned())
}

/// The beginning of what the player typed. A name that is much too long would fill the log.
pub(crate) fn for_the_log(typed: &str) -> String {
    let begins: String = typed.chars().take(2 * LONGEST_NAME).collect();
    format!("{begins:?}, {} characters", typed.chars().count())
}

/// The name of a folder that the player typed, when it could be the ID of an instance.
fn checked_id(typed: &str) -> Result<&str> {
    let refused = |message| {
        Err(Error::new(
            ErrorCode::InvalidInput,
            message,
            for_the_log(typed),
        ))
    };
    if id_of(typed) != typed {
        let most = LONGEST_ID.to_string();
        return refused(fill("instance.odd-folder", &[("most", &most)]));
    }
    if is_device(typed) {
        return refused(say("instance.folder-of-windows"));
    }
    Ok(typed)
}

/// Makes the folder that the player wants, when nothing has its name.
fn chosen_folder(folder: &Path, id: &str) -> Result<PathBuf> {
    let path = folder.join(id);
    match patiently(|| fs::create_dir(&path)) {
        Ok(()) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(Error::new(
            ErrorCode::InvalidInput,
            say("instance.folder-taken"),
            path.display().to_string(),
        )),
        Err(error) => Err(not_created(&path, &error)),
    }
}

/// Makes a folder that was not there, with the ID as its name, and says both.
fn new_folder(folder: &Path, name: &str) -> Result<(String, PathBuf)> {
    for id in ids(name) {
        let path = folder.join(&id);
        // This fails when anything has the name, so nobody has to look before.
        match patiently(|| fs::create_dir(&path)) {
            Ok(()) => return Ok((id, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(not_created(&path, &error)),
        }
    }
    let error = io::Error::from(io::ErrorKind::AlreadyExists);
    Err(not_created(&folder.join(id_of(name)), &error))
}

/// The folder that a new instance of this name would get now.
pub(crate) fn free_id(root: &Path, name: &str) -> String {
    let folder = root.join(FOLDER);
    let free = ids(name).find(|id| fs::symlink_metadata(folder.join(id)).is_err());
    free.unwrap_or_else(|| id_of(name))
}

/// The IDs that an instance of this name can have, the first that is free.
fn ids(name: &str) -> impl Iterator<Item = String> {
    ids::ids(name, UNNAMED)
}

fn id_of(name: &str) -> String {
    ids::id_of(name, UNNAMED)
}

fn unreadable(folder: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", folder.display());
    Error::new(ErrorCode::Storage, say("instances.unreadable"), detail)
}

fn not_created(path: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", path.display());
    Error::new(ErrorCode::Storage, say("instance.not-created"), detail)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::loader::LoaderKind;

    fn game(version: &str) -> Game {
        Game {
            version: version.to_owned(),
            kind: Kind::Release,
        }
    }

    // The tests go by the folder of the instances, which is in the data folder.
    fn find(folder: &Path) -> Result<Instances> {
        super::find(folder.parent().unwrap())
    }

    fn free_id(folder: &Path, name: &str) -> String {
        super::free_id(folder.parent().unwrap(), name)
    }

    #[test]
    fn every_instance_with_worlds_has_their_names_in_order() {
        let root = tempfile::tempdir().unwrap();
        let put = |path: &str, content: &[u8]| {
            let path = root.path().join(FOLDER).join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        };
        let about =
            br#"{ "schema": 1, "name": "A", "game": { "version": "1.1", "type": "release" } }"#;
        let level = |name: &str| world::tests::whole(name, 10);
        put("one/instance.json", about);
        put("none/instance.json", about);
        put(
            "one/.minecraft/saves/World (1)/level.dat",
            &level("old village"),
        );
        put("one/.minecraft/saves/Oakridge/level.dat", b"damaged");
        put("one/.minecraft/saves/Zoo/level.dat", &level("Castle"));
        put("one/.minecraft/saves/no world/notes.txt", b"");

        let names = ["Castle", "Oakridge", "old village"].map(str::to_owned);
        let expected = WorldNames {
            instance: "one".to_owned(),
            names: names.to_vec(),
        };
        assert_eq!(world_names(root.path()).unwrap(), [expected]);
    }

    #[test]
    fn the_folder_of_the_game_is_made_anew_but_not_the_instance() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join(FOLDER).join("first");

        assert_eq!(game_of(temp.path(), "first").unwrap_err(), gone("first"));
        assert!(!first.exists());

        fs::create_dir_all(&first).unwrap();
        for _ in 0..2 {
            let game = game_of(temp.path(), "first").unwrap();
            assert_eq!(game, first.join(GAME));
            assert!(game.is_dir());
        }

        fs::remove_dir(first.join(GAME)).unwrap();
        fs::write(first.join(GAME), "").unwrap();
        let error = game_of(temp.path(), "first").unwrap_err();
        assert_eq!(error.code, ErrorCode::Storage);
    }

    /// Makes an instance with a folder of the launcher's choice.
    fn create(folder: &Path, name: &str, game: Game) -> Result<Instance> {
        let name = name.to_owned();
        super::create(
            folder.parent().unwrap(),
            NewInstance {
                name,
                game,
                loader: None,
                folder: None,
                memory_mb: None,
            },
        )
    }

    fn folder() -> (TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join(FOLDER);
        fs::create_dir(&folder).unwrap();
        (temp, folder)
    }

    fn ids(found: &Instances) -> Vec<&str> {
        found.all.iter().map(|one| one.id.as_str()).collect()
    }

    #[test]
    fn an_instance_is_a_folder_with_its_file_and_the_folder_of_the_game() {
        let (_temp, folder) = folder();

        let made = create(&folder, " Fabric Performance ", game("26.4.1")).unwrap();

        assert_eq!(made.id, "fabric-performance");
        assert_eq!(made.name, "Fabric Performance");
        let path = folder.join("fabric-performance");
        assert_eq!(
            fs::read_to_string(path.join("instance.json")).unwrap(),
            "{\n  \"schema\": 1,\n  \"name\": \"Fabric Performance\",\n  \"game\": {\n    \
             \"version\": \"26.4.1\",\n    \"type\": \"release\"\n  },\n  \"colour\": \"violet\"\n}\n"
        );
        assert_eq!(fs::read_dir(path.join(".minecraft")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
        assert_eq!(find(&folder).unwrap().all, [made]);
    }

    #[test]
    fn a_new_instance_keeps_the_colour_that_the_fewest_have() {
        let (_temp, folder) = folder();
        let before = |id: &str, more: &str| {
            fs::create_dir(folder.join(id)).unwrap();
            let content =
                r#"{ "schema": 1, "name": "A", "game": { "version": "1.1", "type": "release" }"#;
            fs::write(folder.join(id).join(FILE), format!("{content}{more} }}")).unwrap();
        };
        // From before a colour was kept, and with one of a later launcher.
        before("survival", "");
        before("pvp", r#", "colour": "pink""#);
        let colour = |id: &str| one(folder.parent().unwrap(), id).unwrap().colour;
        assert_eq!(
            (colour("survival"), colour("pvp")),
            (Colour::Green, Colour::Yellow)
        );
        // The later launcher finds its colour again.
        let named = InstanceChange::Name("B".into());
        change(folder.parent().unwrap(), "pvp", named).unwrap();
        let file = fs::read_to_string(folder.join("pvp").join(FILE)).unwrap();
        assert!(file.contains(r#""colour": "pink""#), "{file}");

        let made = ["One", "Two", "Three"].map(|name| create(&folder, name, game("1.1")).unwrap());
        assert_eq!(
            made.each_ref().map(|one| one.colour),
            [Colour::Violet, Colour::Blue, Colour::Copper]
        );

        // It stays when the others go and when the name changes.
        fs::remove_dir_all(folder.join("one")).unwrap();
        let named = change(
            folder.parent().unwrap(),
            "two",
            InstanceChange::Name("One".into()),
        );
        assert_eq!(named.unwrap().colour, Colour::Blue);
        assert_eq!(
            create(&folder, "Four", game("1.1")).unwrap().colour,
            Colour::Violet
        );
    }

    #[test]
    fn two_instances_never_share_a_folder() {
        let (_temp, folder) = folder();
        // Not made by the launcher. On Windows the two spellings are one folder.
        fs::create_dir(folder.join("Survival-2")).unwrap();
        fs::write(folder.join("con-2"), "a file").unwrap();

        let make = |name| create(&folder, name, game("26.4.1")).unwrap().id;

        assert_eq!(make("Survival"), "survival");
        let second = make("Survival");
        assert_eq!(
            second,
            if cfg!(windows) {
                "survival-3"
            } else {
                "survival-2"
            }
        );
        // The name of a device on Windows, on every system.
        assert_eq!(make("CON"), "con-3");
        assert_eq!(fs::read(folder.join("con-2")).unwrap(), b"a file");
        assert_eq!(fs::read_dir(folder.join("Survival-2")).unwrap().count(), 0);
    }

    #[test]
    fn the_player_can_name_the_folder() {
        let (_temp, folder) = folder();
        fs::create_dir(folder.join("taken")).unwrap();
        fs::write(folder.join("taken/mine.txt"), "mine").unwrap();
        let make = |id: &str| {
            let wanted = NewInstance {
                name: "Survival".to_owned(),
                game: game("26.4.1"),
                loader: None,
                folder: Some(id.to_owned()),
                memory_mb: None,
            };
            super::create(folder.parent().unwrap(), wanted)
        };

        let made = make("my-world-2").unwrap();
        assert_eq!(
            (made.id.as_str(), made.name.as_str()),
            ("my-world-2", "Survival")
        );
        assert_eq!(find(&folder).unwrap().all, [made]);

        let long = "a".repeat(41);
        for id in [
            "", "..", "../evil", "a/b", "a\\b", "C:", "/etc", "My world", "é", "-a", "a-", "a--b",
            "a.", &long,
        ] {
            let refused = make(id).unwrap_err();
            assert_eq!(refused.code, ErrorCode::InvalidInput, "{id:?}");
            assert_eq!(
                refused.message,
                "A folder name is made of lowercase letters from a to z and digits, with single hyphens between \
                 them, and has 40 characters at most.",
                "{id:?}"
            );
        }
        let device = make("con").unwrap_err();
        assert_eq!(device.code, ErrorCode::InvalidInput);
        assert_eq!(
            device.message,
            "Windows keeps this folder name for itself. Choose another one."
        );
        let taken = make("taken").unwrap_err();
        assert_eq!(taken.code, ErrorCode::InvalidInput);
        assert_eq!(
            taken.message,
            "There is a folder with this name already. Choose another name for it."
        );
        assert_eq!(fs::read(folder.join("taken/mine.txt")).unwrap(), b"mine");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    }

    #[test]
    fn the_folder_that_is_shown_is_the_one_that_is_made() {
        let (_temp, folder) = folder();
        fs::write(folder.join("survival-2"), "a file").unwrap();
        for (name, id) in [
            ("Survival", "survival"),
            ("Survival", "survival-3"),
            ("con", "con-2"),
            ("世界", "instance"),
        ] {
            assert_eq!(free_id(&folder, name), id);
            assert_eq!(create(&folder, name, game("26.4.1")).unwrap().id, id);
        }
        // Nothing is made for a look, and there may be no folder yet.
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(free_id(&folder, "Mine"), "mine");
        assert!(!folder.exists());
    }

    #[test]
    fn instances_made_at_the_same_time_get_folders_of_their_own() {
        let (_temp, folder) = folder();

        let made: BTreeSet<String> = std::thread::scope(|scope| {
            let make = || create(&folder, "Survival", game("26.4.1")).unwrap().id;
            let all: Vec<_> = (0..8).map(|_| scope.spawn(make)).collect();
            all.into_iter().map(|one| one.join().unwrap()).collect()
        });

        assert_eq!(made.len(), 8);
        assert_eq!(find(&folder).unwrap().all.len(), 8);
    }

    #[test]
    fn a_name_that_is_none_is_refused_and_nothing_is_made() {
        let (_temp, folder) = folder();
        // What nobody can see around a name does not belong to it.
        assert_eq!(checked("\u{7} Survival\u{1b}\u{200b}").unwrap(), "Survival");
        for (name, message) in [
            ("  ", "Give the instance a name."),
            ("\u{200b} \u{202e}", "Give the instance a name."),
            (
                &"a".repeat(61),
                "This name is too long. A name has 60 characters at most.",
            ),
            (
                "one\ntwo",
                "This name has a character in it that cannot be shown. Choose another one.",
            ),
        ] {
            let refused = create(&folder, name, game("26.4.1")).unwrap_err();

            assert_eq!(refused.code, ErrorCode::InvalidInput, "{name:?}");
            assert_eq!(refused.message, message);
        }
        // A name of any length does not fill the log.
        let refused = create(&folder, &"a".repeat(20_000), game("26.4.1")).unwrap_err();
        assert_eq!(
            refused.detail,
            format!("{:?}, 20000 characters", "a".repeat(120))
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        assert!(create(&folder, &"é".repeat(60), game("26.4.1")).is_ok());
    }

    /// The rights are those of a folder in which nobody may make a file, only folders.
    #[cfg(windows)]
    #[test]
    fn an_instance_that_cannot_be_finished_leaves_nothing_behind() {
        let (_temp, folder) = folder();
        create(&folder, "Survival", game("26.4.1")).unwrap();
        let world = folder.join("survival").join(GAME).join("a world");
        fs::write(&world, "").unwrap();
        let mut icacls = std::process::Command::new("icacls");
        let denied = icacls.arg(&folder).args(["/deny", "*S-1-1-0:(CI)(IO)(WD)"]);
        assert!(denied.output().unwrap().status.success());

        let error = create(&folder, "Second", game("26.4.1")).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        assert!(world.is_file());
    }

    #[test]
    fn what_the_launcher_does_not_know_is_left_alone() {
        let (_temp, folder) = folder();
        create(&folder, "Mine", game("26.4.1")).unwrap();
        fs::write(folder.join("notes.txt"), "mine").unwrap();
        fs::create_dir(folder.join("backup of my worlds")).unwrap();
        fs::write(folder.join("backup of my worlds/world.zip"), "mine").unwrap();
        fs::write(folder.join("mine/todo.txt"), "mine").unwrap();

        let found = find(&folder).unwrap();
        create(&folder, "Another", game("1.8.9")).unwrap();

        assert_eq!(ids(&found), ["mine"]);
        assert_eq!(found.unusable, []);
        for file in [
            "notes.txt",
            "backup of my worlds/world.zip",
            "mine/todo.txt",
        ] {
            assert_eq!(
                fs::read_to_string(folder.join(file)).unwrap(),
                "mine",
                "{file}"
            );
        }
    }

    #[test]
    fn the_list_follows_what_is_done_to_the_folders_by_hand() {
        let (_temp, folder) = folder();
        create(&folder, "Second", game("26.4.1")).unwrap();
        create(&folder, "first", game("1.8.9")).unwrap();
        assert_eq!(ids(&find(&folder).unwrap()), ["first", "second"]);

        // A copy, as Windows names one, is an instance of its own.
        let copy = folder.join("first - Copy");
        fs::create_dir(&copy).unwrap();
        fs::copy(folder.join("first").join(FILE), copy.join(FILE)).unwrap();
        fs::remove_dir_all(folder.join("second")).unwrap();
        assert_eq!(ids(&find(&folder).unwrap()), ["first", "first - Copy"]);

        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(find(&folder).unwrap(), Instances::default());
        assert!(create(&folder, "again", game("26.4.1")).is_ok());
    }

    #[test]
    fn a_change_is_in_the_file_and_leaves_everything_else() {
        let (temp, folder) = folder();
        let file = folder.join("été 1").join(FILE);
        fs::create_dir(file.parent().unwrap()).unwrap();
        let before = json!({
            "schema": 1, "name": "Summer", "game": { "version": "26.4.1", "type": "release" },
            "loader": { "kind": "fabric", "version": "0.20.1" }, "lastPlayed": 1_798_200_000,
            "java": { "memoryMb": 6144, "mode": "managed" }, "pack": null,
        });
        fs::write(&file, before.to_string()).unwrap();
        let kept =
            || serde_json::from_slice::<serde_json::Value>(&fs::read(&file).unwrap()).unwrap();
        let change = |change| super::change(temp.path(), "été 1", change).unwrap();

        let renamed = change(InstanceChange::Name(" Winter ".to_owned()));

        assert_eq!(
            (renamed.name.as_str(), renamed.id.as_str()),
            ("Winter", "été 1")
        );
        let mut after = before.clone();
        after["name"] = json!("Winter");
        assert_eq!(kept(), after);

        let size = GameWindow::Size {
            width: 1920,
            height: 1080,
        };
        assert_eq!(
            change(InstanceChange::Window(Some(size))).window,
            Some(size)
        );
        after["window"] = json!({ "size": { "width": 1920, "height": 1080 } });
        assert_eq!(kept(), after);
        change(InstanceChange::Window(Some(GameWindow::FullScreen)));
        after["window"] = json!("fullScreen");
        assert_eq!(kept(), after);
        assert_eq!(
            one(temp.path(), "été 1").unwrap().window,
            Some(GameWindow::FullScreen)
        );

        assert_eq!(
            change(InstanceChange::Memory(Some(4096))).java.memory_mb,
            Some(4096)
        );
        after["java"]["memoryMb"] = json!(4096);
        assert_eq!(kept(), after);
        change(InstanceChange::Memory(None));
        after["java"] = json!({ "mode": "managed" });
        assert_eq!(kept(), after);

        // Another loader keeps the mods, and what is written beside its version by hand goes.
        let mods = temp.path().join(FOLDER).join("été 1").join(GAME).join(MODS);
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("sodium.jar"), "a mod").unwrap();
        let loader = Loader {
            kind: LoaderKind::Fabric,
            version: "0.19.3".into(),
        };
        let changed = change(InstanceChange::Loader(Some(loader.clone())));
        assert_eq!((changed.loader, changed.mods), (Some(loader), 1));
        after["loader"] = json!({ "kind": "fabric", "version": "0.19.3" });
        assert_eq!(kept(), after);
        // Without one it is Vanilla, and the mods wait for another.
        let changed = change(InstanceChange::Loader(None));
        assert_eq!((changed.loader, changed.mods), (None, 1));
        let mut vanilla = after.clone();
        vanilla.as_object_mut().unwrap().remove("loader");
        assert_eq!(kept(), vanilla);
        assert_eq!(fs::read(mods.join("sodium.jar")).unwrap(), b"a mod");
        change(InstanceChange::Loader(Some(Loader {
            kind: LoaderKind::Fabric,
            version: "0.19.3".into(),
        })));
        assert_eq!(kept(), after);

        // Left empty, the settings of the launcher say it.
        assert_eq!(change(InstanceChange::Window(None)).window, None);
        after.as_object_mut().unwrap().remove("window");
        assert_eq!(kept(), after);
    }

    #[test]
    fn further_options_of_java_come_and_go_one_by_one() {
        let (temp, folder) = folder();
        create(&folder, "One", game("26.4.1")).unwrap();
        let change = |change| super::change(temp.path(), "one", change).unwrap().java;
        let add = |line: &str| change(InstanceChange::AddJavaOptions(line.to_owned())).extra_args;

        assert_eq!(add("-Da=1 -Db=1 -Da=1"), ["-Da=1", "-Db=1"]);
        assert_eq!(add("--strange:x y"), ["-Da=1", "-Db=1", "--strange:x y"]);
        // The one typed last is the one that Java listens to.
        assert_eq!(add("-Da=1"), ["-Db=1", "--strange:x y", "-Da=1"]);
        let nothing = InstanceChange::AddJavaOptions("nothing --accessToken abc".to_owned());
        let refused = super::change(temp.path(), "one", nothing).unwrap_err();
        assert_eq!(refused.code, ErrorCode::InvalidInput);
        assert!(!refused.detail.contains("abc"));

        let drop = |option: &str| change(InstanceChange::DropJavaOption(option.to_owned()));
        assert_eq!(drop("-Dc=1").dropped_args, ["-Dc=1"]);
        // Twice is as good as once, and what the instance has itself stays.
        let java = drop("-Dc=1");
        assert_eq!((java.dropped_args.len(), java.extra_args.len()), (1, 3));
        assert_eq!(drop("-Dd=1").dropped_args, ["-Dc=1", "-Dd=1"]);
        let back = |option: &str| change(InstanceChange::UseJavaOption(option.to_owned()));
        assert_eq!(back("-Dc=1").dropped_args, ["-Dd=1"]);
        back("-Dd=1");

        let remove = |option: &str| change(InstanceChange::RemoveJavaOption(option.to_owned()));
        assert_eq!(remove("--strange:x y").extra_args, ["-Db=1", "-Da=1"]);
        remove("-Db=1");
        assert_eq!(remove("-Da=1"), JavaSettings::default());
        // Without any setting the file does not speak of Java.
        let file = fs::read_to_string(folder.join("one").join(FILE)).unwrap();
        assert!(!file.contains("java"), "{file}");
    }

    #[test]
    fn a_change_that_cannot_be_saved_changes_nothing() {
        let (temp, folder) = folder();
        create(&folder, "Survival", game("26.4.1")).unwrap();
        let file = folder.join("survival").join(FILE);
        let before = fs::read(&file).unwrap();
        let rename = |id: &str, name: &str| {
            super::change(temp.path(), id, InstanceChange::Name(name.to_owned())).unwrap_err()
        };

        assert_eq!(rename("survival", "  ").code, ErrorCode::InvalidInput);
        assert_eq!(fs::read(&file).unwrap(), before);
        // Not the folder of an instance, or no way to one.
        for id in [
            "",
            ".",
            "..",
            "pvp",
            "../instances/survival",
            "survival/",
            "survival/.",
        ] {
            assert_eq!(
                rename(id, "Mine").message,
                "This instance is not there any more.",
                "{id}"
            );
        }
        assert_eq!(fs::read(&file).unwrap(), before);

        fs::write(&file, "{").unwrap();
        assert_eq!(rename("survival", "Mine").code, ErrorCode::DamagedFile);
        assert_eq!(fs::read(&file).unwrap(), b"{");
    }

    #[test]
    fn two_changes_at_the_same_time_are_both_kept() {
        let (temp, folder) = folder();
        create(&folder, "Survival", game("26.4.1")).unwrap();
        let change = |change| super::change(temp.path(), "survival", change).unwrap();
        for number in 0..20 {
            let size = GameWindow::Size {
                width: number + 1,
                height: 1,
            };
            std::thread::scope(|scope| {
                scope.spawn(|| change(InstanceChange::Name(number.to_string())));
                scope.spawn(|| change(InstanceChange::Window(Some(size))));
            });

            let now = one(temp.path(), "survival").unwrap();
            assert_eq!((now.name, now.window), (number.to_string(), Some(size)));
        }
    }

    #[test]
    fn an_instance_says_what_is_in_its_folder() {
        let (_temp, folder) = folder();
        let make = |id: &str, rest: &str| {
            let content = format!(
                r#"{{ "schema": 1, "name": "{id}", "game": {{ "version": "26.4.1", "type": "release" }}{rest} }}"#
            );
            fs::create_dir_all(folder.join(id).join(GAME)).unwrap();
            fs::write(folder.join(id).join(FILE), content).unwrap();
        };
        make("b-new", r#", "pack": null"#);
        make(
            "long-ago",
            r#", "lastPlayed": 1700000000, "pack": { "project": "x" }"#,
        );
        make("a-new", "");
        make(
            "modded",
            r#", "lastPlayed": 1798200000, "loader": { "kind": "fabric", "version": "0.20.1" }"#,
        );
        let game = folder.join("modded").join(GAME);
        for file in [
            "saves/Oakridge/level.dat",
            // The other file is there while the game writes the first one, and when that is lost.
            "saves/New World/level.dat_old",
            // No world.
            "saves/a folder/notes.txt",
            "saves/level.dat",
            "mods/sodium.jar",
            "mods/Lithium.JAR",
            "mods/zoom.jar.disabled",
            "mods/readme.txt",
            // A folder.
            "mods/unpacked.jar/fabric.mod.json",
        ] {
            let path = game.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }

        let found = find(&folder).unwrap();

        // The one played last comes first.
        assert_eq!(ids(&found), ["modded", "long-ago", "a-new", "b-new"]);
        let of_a_pack: Vec<_> = found.all.iter().map(|one| one.modpack).collect();
        assert_eq!(of_a_pack, [false, true, false, false]);
        let modded = &found.all[0];
        assert_eq!((modded.worlds, modded.mods), (2, 3));
        assert_eq!(modded.loader.as_ref().unwrap().kind, LoaderKind::Fabric);
        assert_eq!(modded.last_played, Some(1_798_200_000));
        let new = &found.all[2];
        assert_eq!(
            (new.worlds, new.mods, &new.loader, new.last_played),
            (0, 0, &None, None)
        );

        // Without a name in the file, the one of the folder tells it apart.
        let file = folder.join("a-new").join(FILE);
        let content = fs::read_to_string(&file).unwrap();
        fs::write(
            &file,
            content.replace("\"name\": \"a-new\"", "\"name\": \" \""),
        )
        .unwrap();
        assert_eq!(find(&folder).unwrap().all[2].name, "a-new");
    }

    fn delete(root: &Path, id: &str, typed: &str, recycle: &Recycler) -> Result<()> {
        super::delete(&to_delete(root, id, typed)?, recycle)
    }

    /// A recycle bin that takes the folder away for good.
    fn bin() -> Recycler {
        Box::new(|folder| fs::remove_dir_all(folder))
    }

    #[test]
    fn a_deleted_instance_goes_into_the_recycle_bin_and_the_others_stay() {
        let (temp, folder) = folder();
        create(&folder, "first", game("26.4.1")).unwrap();
        create(&folder, "second", game("26.4.1")).unwrap();
        fs::create_dir(folder.join("no instance")).unwrap();

        delete(temp.path(), "first", "", &bin()).unwrap();

        assert_eq!(ids(&find(&folder).unwrap()), ["second"]);
        for id in ["first", "no instance", "..", ".", "", "second/.minecraft"] {
            let error = delete(temp.path(), id, "", &bin()).unwrap_err();
            assert_eq!(
                error.message, "This instance is not there any more.",
                "{id}"
            );
        }
        let full: Recycler = Box::new(|_| Err(io::Error::other("it is full")));
        let error = delete(temp.path(), "second", "", &full).unwrap_err();
        assert_eq!(error.code, ErrorCode::Storage);
        assert!(error.detail.ends_with("it is full"), "{}", error.detail);
        assert_eq!(ids(&find(&folder).unwrap()), ["second"]);
        assert!(folder.join("no instance").is_dir());
    }

    #[test]
    fn an_instance_with_worlds_is_deleted_only_with_its_name() {
        let (temp, folder) = folder();
        let world = |id: &str| {
            let world = folder.join(id).join(GAME).join(WORLDS).join("Oakridge");
            fs::create_dir_all(&world).unwrap();
            fs::write(world.join("level.dat"), "").unwrap();
        };
        create(&folder, "My  Survival", game("26.4.1")).unwrap();
        world("my-survival");
        create(&folder, "Broken", game("26.4.1")).unwrap();
        world("broken");
        fs::write(folder.join("broken").join(FILE), "{").unwrap();
        assert_eq!(find(&folder).unwrap().unusable[0].worlds, 1);

        for (id, typed) in [
            ("my-survival", ""),
            ("my-survival", "my survival"),
            ("my-survival", "my-survival"),
            // Nobody can read its name.
            ("broken", "Broken"),
        ] {
            let error = delete(temp.path(), id, typed, &bin()).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput, "{typed}");
            assert!(folder.join(id).is_dir());
        }
        // A screen shows one space.
        delete(temp.path(), "my-survival", " My Survival ", &bin()).unwrap();
        delete(temp.path(), "broken", "broken", &bin()).unwrap();
        assert_eq!(find(&folder).unwrap(), Instances::default());
    }

    #[test]
    fn what_no_launcher_writes_is_not_taken_from_the_file() {
        let (_temp, folder) = folder();
        let file = folder.join("odd").join(FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        for (played, seen) in [
            (LAST_SECOND, Some(LAST_SECOND)),
            (LAST_SECOND + 1, None),
            (i64::MAX, None),
            (-1, None),
        ] {
            let name = " ".repeat(LONGEST_NAME) + &"é".repeat(LONGEST_NAME + 1);
            let content = format!(
                r#"{{ "schema": 1, "name": "{name}", "lastPlayed": {played}, "game": {{ "version": "26.4.1", "type": "release" }} }}"#
            );
            fs::write(&file, content).unwrap();

            let found = find(&folder).unwrap().all;

            assert_eq!(found[0].last_played, seen, "{played}");
            assert_eq!(found[0].name, "é".repeat(LONGEST_NAME));
        }
    }

    #[test]
    fn an_instance_whose_file_cannot_be_used_is_named_and_not_touched() {
        let (_temp, folder) = folder();
        create(&folder, "Good", game("26.4.1")).unwrap();
        for (id, content) in [
            ("newer", r#"{ "schema": 2 }"#),
            ("damaged", "{"),
            ("empty", r#"{ "schema": 1 }"#),
        ] {
            fs::create_dir(folder.join(id)).unwrap();
            fs::write(folder.join(id).join(FILE), content).unwrap();
        }

        let found = find(&folder).unwrap();

        assert_eq!(ids(&found), ["good"]);
        let unusable: Vec<_> = found
            .unusable
            .iter()
            .map(|one| (one.id.as_str(), one.problem.code))
            .collect();
        let damaged = ErrorCode::DamagedFile;
        assert_eq!(
            unusable,
            [
                ("damaged", damaged),
                ("empty", damaged),
                ("newer", ErrorCode::NewerFile)
            ]
        );
        assert_eq!(
            found.unusable[0].problem.message,
            "The file instance.json is damaged. MC Launcher leaves this folder as it is."
        );
        assert_eq!(
            fs::read_to_string(folder.join("damaged").join(FILE)).unwrap(),
            "{"
        );
    }

    #[test]
    fn a_folder_that_cannot_be_read_or_made_is_said() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join(FOLDER);
        fs::write(&folder, "a file").unwrap();

        assert_eq!(find(&folder).unwrap_err().code, ErrorCode::Storage);
        let error = create(&folder, "Mine", game("26.4.1")).unwrap_err();
        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(fs::read_to_string(&folder).unwrap(), "a file");
    }
}
