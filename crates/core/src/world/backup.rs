//! Backups of worlds. Each is a zip with the folder of the world in it, which a player can unpack by hand as well.
//! What it is of and why it was made stands in the comment of the archive, so the file says all of it by itself.

use std::cmp::Reverse;
use std::fs::{self, File, TryLockError};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use specta::Type;
use time::{OffsetDateTime, UtcOffset};
use tokio_util::sync::CancellationToken;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::{LAST_MOMENT, level, name_of, place_of, risk, shown};
use crate::error::{Error, ErrorCode, Result};
use crate::instance;
use crate::meta::description::is_device;
use crate::store::aside::{Aside, WORLDS};
use crate::store::tree::{Part, Parts};
use crate::store::{in_use, patiently};
use crate::text::{Text, say};

/// From 1.16 on the game keeps this file of a world to itself as long as it has the world open.
const LOCK: &str = "session.lock";

/// As much of the name of a world as is shown of a backup, and of its folder as goes into the name of the file. Windows takes 255 signs in all.
const LONGEST: usize = 100;

/// What is in a backup and how. A backup with another number is of a newer launcher, and is left alone.
const FORMAT: u32 = 1;

/// Above this a file in an archive needs the longer numbers.
const LARGE: u64 = 4_000_000_000;

/// A backup as the player sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WorldBackup {
    /// The name of its file, which no other backup of the instance has.
    pub file: String,
    /// The folder of the world that it is of. Nothing when that world is not there any more.
    pub world: Option<String>,
    /// What the world was called then.
    pub name: String,
    /// In seconds since 1970.
    pub made: i64,
    pub reason: BackupReason,
    /// The bytes of the file.
    pub size: u64,
}

/// Why a backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum BackupReason {
    /// The player asked for it.
    Player,
    /// The world was deleted then.
    BeforeDelete,
    /// Another backup took the place of the world then.
    BeforeRestore,
    /// A game of another version than the one that saved the world was started then.
    BeforeOtherVersion,
    /// The game was started then without a mod that had added something to the world.
    BeforeModsGone,
    /// A newer launcher knows.
    Other,
}

/// Where a backup goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RestoreTo {
    /// Beside the worlds that are there.
    New,
    /// In the place of the world that it is of, which gets a backup first.
    Replace,
}

/// What the comment of the archive says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct About {
    /// Says that the launcher made it. Another program writes other comments.
    mc_launcher_backup: u32,
    folder: String,
    name: String,
    /// Tells a world from a later one of the same folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed: Option<i64>,
    /// Which state of the world it has (`risk::state_of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    state: Option<String>,
    /// In milliseconds since 1970, so that two of one second have an order.
    made: i64,
    #[serde(deserialize_with = "reason_or_other")]
    reason: BackupReason,
}

fn reason_or_other<'de, D: Deserializer<'de>>(
    from: D,
) -> std::result::Result<BackupReason, D::Error> {
    let reason = Value::deserialize(from)?;
    Ok(serde_json::from_value(reason).unwrap_or(BackupReason::Other))
}

/// The folders that the backups of an instance are about.
#[derive(Clone)]
pub(crate) struct Places {
    /// The data folder.
    pub root: PathBuf,
    /// Where the worlds of the instance are.
    pub saves: PathBuf,
    /// Where their backups are.
    pub backups: PathBuf,
}

/// How a piece of work says how far it is, and hears that the player stopped it.
pub(crate) struct Progress<'a> {
    pub percent: &'a dyn Fn(u8),
    pub stop: &'a CancellationToken,
}

impl Progress<'_> {
    fn is_stopped(&self) -> Result<()> {
        if self.stop.is_cancelled() {
            return Err(Error::cancelled());
        }
        Ok(())
    }

    /// Says that so much of a part is done. The part is from one percent to another.
    fn tell(&self, (from, to): (u8, u8), done: u64, total: u64) {
        let width = u64::from(to - from);
        let done = (done.min(total) * width).checked_div(total);
        (self.percent)(from + done.unwrap_or(width) as u8);
    }
}

impl Places {
    /// Those of an instance.
    pub fn of(root: &Path, id: &str) -> Result<Self> {
        Ok(Self {
            root: root.to_owned(),
            saves: instance::worlds_of(root, id)?,
            backups: instance::backups_of(root, id)?,
        })
    }

    /// The backups, the newest first. It opens each, and blocks.
    pub fn backups(&self) -> Result<Vec<WorldBackup>> {
        let mut seeds = Vec::new();
        let all = self.all()?.into_iter();
        Ok(all
            .map(|(file, size, about)| WorldBackup {
                file,
                world: self
                    .is_there(&about, &mut seeds)
                    .then(|| about.folder.clone()),
                name: about.shown_name(),
                made: about.made / 1000,
                reason: about.reason,
                size,
            })
            .collect())
    }

    /// The name, the bytes and the comment of every backup, the newest first. A zip that the launcher has not made
    /// is not among them.
    fn all(&self) -> Result<Vec<(String, u64, About)>> {
        let entries = match fs::read_dir(&self.backups) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(failed(say("backups.not-read"), &self.backups, &error)),
        };
        let mut found: Vec<(String, u64, About)> = entries
            .flatten()
            .filter_map(|entry| {
                let size = entry.metadata().ok().filter(fs::Metadata::is_file)?.len();
                let file = entry.file_name().into_string().ok()?;
                let about = about(&entry.path())?;
                Some((file, size, about))
            })
            .collect();
        found.sort_by_cached_key(|(file, _, about)| (Reverse(about.made), file.clone()));
        Ok(found)
    }

    /// The folder of the world and its state then, of every backup.
    pub(super) fn states(&self) -> Result<Vec<(String, Option<String>)>> {
        let all = self.all()?.into_iter();
        Ok(all.map(|(.., about)| (about.folder, about.state)).collect())
    }

    /// Whether the world of a backup is still there. `seeds` keeps what was read of a world.
    fn is_there(&self, about: &About, seeds: &mut Vec<(String, Option<i64>)>) -> bool {
        let Some(world) = place_of(&self.saves, &about.folder) else {
            return false;
        };
        let known = seeds.iter().find(|(folder, _)| *folder == about.folder);
        let seed = known.map(|(_, seed)| *seed).unwrap_or_else(|| {
            let seed = level::seed(&world);
            seeds.push((about.folder.clone(), seed));
            seed
        });
        // Another world that got the folder of a deleted one. Where a seed is not known, the folder has to do.
        seed.zip(about.seed).is_none_or(|(now, then)| now == then)
    }

    /// Where a backup is, whose name comes from outside.
    fn backup(&self, file: &str) -> Result<(PathBuf, About)> {
        let path = self.backups.join(file);
        let about = is_plain(file).then(|| about(&path)).flatten();
        about.map(|about| (path, about)).ok_or_else(|| {
            let detail = format!("no backup {file:?} in {}", self.backups.display());
            Error::new(ErrorCode::InvalidInput, say("backup.gone"), detail)
        })
    }

    /// The name of the world in a backup, for whoever says what is done with it.
    pub fn world_in(&self, file: &str) -> Result<String> {
        Ok(self.backup(file)?.1.shown_name())
    }

    /// Where the file of a backup is.
    pub fn place(&self, file: &str) -> Result<PathBuf> {
        Ok(self.backup(file)?.0)
    }

    /// Makes a backup of a world, and removes the oldest ones of it that are more than `most`. It blocks.
    pub fn back_up(&self, folder: &str, most: Option<u8>, progress: &Progress) -> Result<Text> {
        let made = self.pack(folder, BackupReason::Player, (0, 99), progress)?;
        self.keep(&made, most, None);
        Ok(match made.links {
            0 => say("backup.done"),
            _ => say("backup.without-links"),
        })
    }

    /// Makes a backup of a world and deletes the world then. It blocks.
    pub fn delete(&self, folder: &str, most: Option<u8>, progress: &Progress) -> Result<Text> {
        let made = self.pack(folder, BackupReason::BeforeDelete, (0, 99), progress)?;
        let world = self.saves.join(folder);
        let aside = Aside::new(&self.root, WORLDS);
        let gone = fs::create_dir_all(aside.path())
            .and_then(|()| patiently(|| fs::rename(&world, aside.path().join("deleted"))));
        if let Err(error) = gone {
            // It would say that the world was deleted.
            let _ = patiently(|| fs::remove_file(&made.path));
            return Err(failed(say("world.not-deleted"), &world, &error));
        }
        self.keep(&made, most, None);
        Ok(say("world.deleted"))
    }

    /// Takes a world out of a backup. It blocks.
    pub fn restore(
        &self,
        file: &str,
        to: RestoreTo,
        most: Option<u8>,
        progress: &Progress,
    ) -> Result<Text> {
        let (path, about) = self.backup(file)?;
        // A world that has gone meanwhile leaves its place free.
        let replaces = to == RestoreTo::Replace && self.is_there(&about, &mut Vec::new());
        let aside = Aside::new(&self.root, WORLDS);
        let new = aside.path().join("new");
        if replaces {
            // Nobody waits for a large archive to hear that the world is open.
            drop(lock(&self.saves.join(&about.folder))?);
        }
        let part = if replaces { (0, 50) } else { (0, 99) };
        unpack(&path, &about.folder, &new, part, progress)?;
        if !super::is_world(&new) {
            return Err(damaged(&path, "there is no world in it"));
        }
        if !replaces {
            let folder = self.settle(&new, &about.folder)?;
            return Ok(if folder == about.folder {
                say("backup.restored")
            } else {
                say("backup.restored-beside")
            });
        }
        let world = self.saves.join(&about.folder);
        let made = self.pack(
            &about.folder,
            BackupReason::BeforeRestore,
            (50, 99),
            progress,
        )?;
        let old = aside.path().join("old");
        if let Err(error) = swap(&new, &world, &old) {
            let _ = patiently(|| fs::remove_file(&made.path));
            return Err(failed(say("backup.not-restored"), &world, &error));
        }
        self.keep(&made, most, Some(file));
        Ok(say("backup.restored-in-place"))
    }

    /// Gives a world its place among the others, in the first folder of its name that is free.
    /// The answer is that folder.
    fn settle(&self, new: &Path, folder: &str) -> Result<String> {
        let is_taken = |path: &Path| fs::symlink_metadata(path).is_ok();
        let not_restored = |error| failed(say("backup.not-restored"), &self.saves, &error);
        fs::create_dir_all(&self.saves).map_err(not_restored)?;
        // As the game names a second world of the same name.
        let others = (1..).map(|number| format!("{folder} ({number})"));
        for name in std::iter::once(folder.to_owned()).chain(others) {
            let path = self.saves.join(&name);
            if is_taken(&path) {
                continue;
            }
            match patiently(|| fs::rename(new, &path)) {
                Ok(()) => return Ok(name),
                // Something took the name just now.
                Err(_) if is_taken(&path) => {}
                Err(error) => return Err(not_restored(error)),
            }
        }
        unreachable!("there is always another number")
    }

    /// Removes the oldest backups of the world of a `new` one that are more than `most`, but neither that nor the one that
    /// was just `used`. Which one is new is not left to its date, because the clock may have been ahead before. One that
    /// does not go stays for the next time.
    pub(super) fn keep(&self, new: &Made, most: Option<u8>, used: Option<&str>) {
        let Some(most) = most else { return };
        let (of, file_of_it) = (&new.about, new.path.file_name());
        let is_new = |file: &str| file_of_it.is_some_and(|name| name == file);
        let all = self.all().unwrap_or_default().into_iter();
        let of_it = all.filter(|(file, _, about)| {
            let is_same_seed = about.seed.zip(of.seed).is_none_or(|(one, two)| one == two);
            about.folder == of.folder && is_same_seed && !is_new(file)
        });
        for (file, ..) in of_it.skip(usize::from(most.saturating_sub(1))) {
            if used != Some(file.as_str()) {
                let _ = patiently(|| fs::remove_file(self.backups.join(&file)));
            }
        }
    }

    /// Packs a world. The archive is made aside, so that there is never half of one among the backups.
    pub(super) fn pack(
        &self,
        folder: &str,
        reason: BackupReason,
        part: (u8, u8),
        progress: &Progress,
    ) -> Result<Made> {
        let world = super::one(&self.saves, folder)?;
        // As long as this is held, no game opens the world.
        let _lock = lock(&world)?;
        let not_made = |path: &Path, error: &io::Error| failed(say("backup.not-made"), path, error);
        let about = About {
            mc_launcher_backup: FORMAT,
            folder: folder.to_owned(),
            name: name_of(&world, folder),
            seed: level::seed(&world),
            state: risk::state_of(&world),
            made: now(),
            reason,
        };
        let parts = Parts::of(&world, &[LOCK.into()]);
        let parts = parts.map_err(|(path, error)| not_made(&path, &error))?;
        // Else nobody could restore it, and the world may be deleted next.
        let mut paths = parts.all.iter().map(|part| part.path.as_path());
        let odd = paths.find(|path| !path.components().all(is_part));
        if let Some(odd) = odd.or((!is_plain(folder)).then_some(Path::new(folder))) {
            let detail = format!("{} in {}", odd.display(), world.display());
            return Err(Error::new(
                ErrorCode::InvalidInput,
                say("backup.odd-name"),
                detail,
            ));
        }

        let aside = Aside::new(&self.root, WORLDS);
        fs::create_dir_all(aside.path()).map_err(|error| not_made(aside.path(), &error))?;
        let packed = aside.path().join("backup.zip");
        let file = File::create_new(&packed).map_err(|error| not_made(&packed, &error))?;
        let mut archive = ZipWriter::new(BufWriter::new(file));
        let total = parts.size();
        let mut done = 0;
        let usual = SimpleFileOptions::default().compression_level(Some(1));
        for Part { path, file } in &parts.all {
            let from = world.join(path);
            let failed = |error: &io::Error| not_made(&from, error);
            let name = name_in_archive(folder, path).ok_or_else(|| {
                failed(&io::Error::other(
                    "its name has signs that no archive takes",
                ))
            })?;
            let Some(size) = file else {
                let added = archive.add_directory(name, usual);
                added.map_err(|error| failed(&error.into()))?;
                continue;
            };
            let started = archive.start_file(name, usual.large_file(*size > LARGE));
            started.map_err(|error| failed(&error.into()))?;
            let mut content = patiently(|| File::open(&from)).map_err(|error| failed(&error))?;
            let copied = copy(&mut content, &mut archive, progress, |bytes| {
                done += bytes;
                progress.tell(part, done, total);
            });
            copied.map_err(|ended| match ended {
                Ended::Stopped => Error::cancelled(),
                Ended::Reading(error) | Ended::Writing(error) => failed(&error),
            })?;
        }
        let comment = serde_json::to_string(&about).expect("what is known of a backup is JSON");
        let whole = archive
            .set_comment(comment)
            .and_then(|()| archive.finish())
            .map_err(io::Error::from)
            .and_then(|mut file| {
                file.flush()?;
                // Without this, a power cut could leave an empty file where the world was already deleted.
                file.get_ref().sync_all()
            });
        whole.map_err(|error| not_made(&packed, &error))?;
        progress.is_stopped()?;
        fs::create_dir_all(&self.backups).map_err(|error| not_made(&self.backups, &error))?;
        let path = self.free_place(&about);
        patiently(|| fs::rename(&packed, &path)).map_err(|error| not_made(&path, &error))?;
        Ok(Made {
            path,
            about,
            links: parts.links,
        })
    }

    /// A file that is not there yet, whose name says of what and when the backup is.
    fn free_place(&self, about: &About) -> PathBuf {
        let folder: String = about.folder.chars().take(LONGEST).collect();
        let name = format!("{folder}, {}", moment(about.made / 1000));
        let others = (2..).map(|number| format!("{name} ({number})"));
        std::iter::once(name.clone())
            .chain(others)
            .map(|name| self.backups.join(format!("{name}.zip")))
            .find(|path| fs::symlink_metadata(path).is_err())
            .expect("there is always another number")
    }
}

/// A backup that was just made.
pub(super) struct Made {
    path: PathBuf,
    about: About,
    /// How many links to other folders were left out.
    pub links: usize,
}

impl About {
    /// The file can come from anybody.
    fn shown_name(&self) -> String {
        let name: String = shown(&self.name).chars().take(LONGEST).collect();
        if name.is_empty() {
            shown(&self.folder)
        } else {
            name
        }
    }
}

/// What an archive says about itself, when the launcher made it.
fn about(file: &Path) -> Option<About> {
    let is_zip = file
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("zip"));
    let file = is_zip.then(|| File::open(file).ok()).flatten()?;
    let archive = ZipArchive::new(BufReader::new(file)).ok()?;
    let about: About = serde_json::from_slice(archive.comment()).ok()?;
    let is_one = about.mc_launcher_backup == FORMAT
        && is_plain(&about.folder)
        && (0..=LAST_MOMENT).contains(&(about.made / 1000));
    is_one.then_some(about)
}

/// Takes the folder of a world out of an archive. The archive can come from anybody, so nothing of it gets out of `to`.
fn unpack(
    archive: &Path,
    folder: &str,
    to: &Path,
    part: (u8, u8),
    progress: &Progress,
) -> Result<()> {
    let damaged = |reason: String| damaged(archive, &reason);
    let file = patiently(|| File::open(archive))
        .map_err(|error| failed(say("backup.not-restored"), archive, &error))?;
    let mut entries =
        ZipArchive::new(BufReader::new(file)).map_err(|error| damaged(error.to_string()))?;
    let total = entries.decompressed_size().unwrap_or(0);
    let total = u64::try_from(total).unwrap_or(u64::MAX);
    let mut done = 0;
    fs::create_dir_all(to).map_err(|error| failed(say("backup.not-restored"), to, &error))?;
    for at in 0..entries.len() {
        progress.is_stopped()?;
        let mut entry = entries
            .by_index(at)
            .map_err(|error| damaged(error.to_string()))?;
        // The reader has a rule of its own, which takes every name that began like a device once for one.
        let name = entry.name().map_err(|error| damaged(error.to_string()))?;
        let path = Path::new(&*name);
        let is_safe = path.components().all(is_part) && !entry.is_symlink();
        let below = path.strip_prefix(folder).ok().filter(|_| is_safe);
        let below = below.map(Path::to_owned);
        let Some(below) = below else {
            return Err(damaged(format!(
                "the entry {at} is no file of the world {folder:?}"
            )));
        };
        let place = to.join(below);
        let not_put = |error: io::Error| failed(say("backup.not-restored"), &place, &error);
        if entry.is_dir() {
            fs::create_dir_all(&place).map_err(not_put)?;
            continue;
        }
        let parent = place.parent().expect("the file is below a folder");
        fs::create_dir_all(parent).map_err(not_put)?;
        let mut file = File::create_new(&place).map_err(not_put)?;
        // An older Windows opens a device for some names.
        if !file.metadata().map_err(not_put)?.is_file() {
            return Err(damaged(format!("{} is a device", place.display())));
        }
        // No more than it says it has, whatever comes out.
        let size = entry.size();
        let mut content = (&mut entry).take(size);
        let copied = copy(&mut content, &mut file, progress, |bytes| {
            done += bytes;
            progress.tell(part, done, total);
        });
        copied.map_err(|ended| match ended {
            Ended::Stopped => Error::cancelled(),
            Ended::Reading(error) => damaged(error.to_string()),
            Ended::Writing(error) => not_put(error),
        })?;
        // Only a read past the end compares the checksum. There is nothing more in a whole one.
        match entry.read(&mut [0]) {
            Ok(0) => {}
            Ok(_) => return Err(damaged("a file is larger than it says".to_owned())),
            Err(error) => return Err(damaged(error.to_string())),
        }
    }
    Ok(())
}

/// Why a file was not copied to its end.
enum Ended {
    Stopped,
    Reading(io::Error),
    Writing(io::Error),
}

/// Copies a file, says after each piece how large it was, and ends early when the player stops the work.
fn copy(
    from: &mut impl Read,
    to: &mut impl Write,
    progress: &Progress,
    mut each: impl FnMut(u64),
) -> std::result::Result<(), Ended> {
    let mut piece = vec![0; 256 * 1024];
    loop {
        if progress.stop.is_cancelled() {
            return Err(Ended::Stopped);
        }
        let read = match from.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Ended::Reading(error)),
        };
        to.write_all(&piece[..read]).map_err(Ended::Writing)?;
        each(read as u64);
    }
}

/// Keeps every game out of a world until the answer is dropped, or says that one has it open. Nothing is there to
/// hold in a world that no game from 1.16 on has opened yet.
fn lock(world: &Path) -> Result<Option<File>> {
    let path = world.join(LOCK);
    let is_open = |detail: String| {
        Error::new(
            ErrorCode::GameRunning,
            say("backup.world-open"),
            format!("{}: {detail}", path.display()),
        )
    };
    match File::open(&path) {
        Ok(file) => match file.try_lock() {
            Err(TryLockError::WouldBlock) => Err(is_open("a game holds it".to_owned())),
            // A disk without locks has nothing to tell.
            Ok(()) | Err(TryLockError::Error(_)) => Ok(Some(file)),
        },
        Err(error) if in_use(&error) => Err(is_open(error.to_string())),
        Err(_) => Ok(None),
    }
}

/// The name of a file of a world in the archive, where every system writes the same separator.
fn name_in_archive(folder: &str, path: &Path) -> Option<String> {
    let mut name = folder.to_owned();
    for part in path.components() {
        name.push('/');
        name.push_str(part.as_os_str().to_str()?);
    }
    Some(name)
}

/// Whether a name leads to something in a folder itself.
fn is_plain(name: &str) -> bool {
    let path = Path::new(name);
    path.file_name().is_some_and(|last| last == name) && path.components().all(is_part)
}

/// Puts a new world in the place of another one, which goes to `old`. That one comes back when the new one does not go.
fn swap(new: &Path, world: &Path, old: &Path) -> io::Result<()> {
    patiently(|| fs::rename(world, old))?;
    patiently(|| fs::rename(new, world)).inspect_err(|_| {
        let _ = patiently(|| fs::rename(old, world));
    })
}

/// Whether a part of a path is a name that Windows takes as it stands. With a colon it would write into a hidden stream
/// of another file, a device is no file, and what a name ends with can get lost. With an ending, the name of a device is
/// one of a file. What is packed and what is unpacked goes by the same rule, so that every backup can be restored.
fn is_part(part: Component) -> bool {
    let Component::Normal(name) = part else {
        return false;
    };
    let name = name.to_string_lossy();
    !name.contains([':', '\\', '/', '\0'])
        && !name.ends_with(['.', ' '])
        && (name.contains('.') || !is_device(&name))
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

/// A moment as the clock of the player shows it, in signs that every system takes for a file.
fn moment(seconds: i64) -> String {
    let at = OffsetDateTime::from_unix_timestamp(seconds).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    let here = UtcOffset::local_offset_at(at).unwrap_or(UtcOffset::UTC);
    let at = at.to_offset(here);
    let (year, month, day) = at.to_calendar_date();
    let (hour, minute, second) = at.to_hms();
    let month = u8::from(month);
    format!("{year}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}")
}

fn failed(text: Text, path: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", path.display());
    Error::new(ErrorCode::Storage, text, detail)
}

fn damaged(archive: &Path, reason: &str) -> Error {
    let detail = format!("{}: {reason}", archive.display());
    Error::new(ErrorCode::DamagedFile, say("backup.damaged"), detail)
}

#[cfg(test)]
mod tests;
