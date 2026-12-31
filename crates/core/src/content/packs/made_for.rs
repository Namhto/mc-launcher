//! Which versions of the game a resource pack is made for, against the one of its instance. That is a hint for the
//! player and stops nothing: the game draws what it finds in a pack for another version.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use specta::Type;

use super::{Format, Formats, InstancePack, format, read};
use crate::content::about::{LARGEST, from_json};
use crate::content::version::Version;
use crate::install;
use crate::instance;
use crate::meta::versions::Releases;

/// A pack that is made for other versions of the game than that of its instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct OtherVersion {
    pub age: PackAge,
    /// The release that it is made for, the one nearest to that of the instance, when the launcher knows it.
    pub game: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PackAge {
    Newer,
    Older,
    /// So much older that little of it may fit.
    TooOld,
}

/// Two years in seconds.
const FAR: i64 = 2 * 365 * 24 * 60 * 60;

/// The version that gave the textures other names.
const RENAMED: &str = "1.13";

/// The format of packs in a run of releases.
struct Row {
    format: Format,
    first: &'static str,
    last: &'static str,
}

const fn row(major: u32, minor: u32, first: &'static str, last: &'static str) -> Row {
    let format = Format { major, minor };
    Row {
        format,
        first,
        last,
    }
}

/// The formats of all releases, the oldest first. From 1.14 on they were read on 31 Dec 2026 from the `version.json`
/// in the client of each release, and those before from the Minecraft Wiki ("Pack format"). A version that is missing
/// here says its format itself once it is installed.
const ROWS: [Row; 27] = [
    row(1, 0, "1.6.1", "1.8.9"),
    row(2, 0, "1.9", "1.10.2"),
    row(3, 0, "1.11", "1.12.2"),
    row(4, 0, "1.13", "1.14.4"),
    row(5, 0, "1.15", "1.16.1"),
    row(6, 0, "1.16.2", "1.16.5"),
    row(7, 0, "1.17", "1.17.1"),
    row(8, 0, "1.18", "1.18.2"),
    row(9, 0, "1.19", "1.19.2"),
    row(12, 0, "1.19.3", "1.19.3"),
    row(13, 0, "1.19.4", "1.19.4"),
    row(15, 0, "1.20", "1.20.1"),
    row(18, 0, "1.20.2", "1.20.2"),
    row(22, 0, "1.20.3", "1.20.4"),
    row(32, 0, "1.20.5", "1.20.6"),
    row(34, 0, "1.21", "1.21.1"),
    row(42, 0, "1.21.2", "1.21.3"),
    row(46, 0, "1.21.4", "1.21.4"),
    row(55, 0, "1.21.5", "1.21.5"),
    row(63, 0, "1.21.6", "1.21.6"),
    row(64, 0, "1.21.7", "1.21.8"),
    row(69, 0, "1.21.9", "1.21.10"),
    row(75, 0, "1.21.11", "1.21.11"),
    row(84, 0, "26.1", "26.1.2"),
    row(88, 0, "26.2", "26.2"),
    row(97, 1, "26.3", "26.3"),
    row(104, 0, "26.4", "26.4.1"),
];

/// Compares the packs with the version of the game of an instance. It blocks.
pub(super) fn compare_for(root: &Path, id: &str, packs: &mut [InstancePack], all: &Releases) {
    // Nobody knows its version then, and the packs are there all the same.
    let Ok(instance) = instance::one(root, id) else {
        return;
    };
    let game = instance.played().game;
    let client = install::place_of_the_client(root, &game);
    compare(packs, &game, client.as_deref(), all);
}

/// Says of each pack whether it is made for other versions than `game`, whose client is at this place when it is
/// installed. A pack that does not say its format is left alone, and so are all when that of the game is not known.
/// It blocks.
pub(super) fn compare(
    packs: &mut [InstancePack],
    game: &str,
    client: Option<&Path>,
    all: &Releases,
) {
    let Some(wanted) = client.and_then(stated).or_else(|| listed(game)) else {
        return;
    };
    for pack in packs {
        let formats = pack.formats.as_ref();
        pack.other_version = formats.and_then(|formats| other(formats, wanted, game, all));
    }
}

fn other(formats: &Formats, wanted: Format, game: &str, all: &Releases) -> Option<OtherVersion> {
    let Formats { from, to } = *formats;
    let mut within = ROWS.iter().filter(|row| (from..=to).contains(&row.format));
    if wanted < from {
        return Some(OtherVersion {
            age: PackAge::Newer,
            game: within.next().map(|row| row.first.to_owned()),
        });
    }
    if wanted <= to {
        return None;
    }
    let made_for = within.next_back().map(|row| row.last);
    // One that is made for snapshots alone is as old as the release before them.
    let before = || {
        ROWS.iter()
            .rfind(|row| row.format <= to)
            .map(|row| row.last)
    };
    let is_far = |old: &str| is_far_behind(old, game, all);
    let age = match made_for.or_else(before).is_some_and(is_far) {
        true => PackAge::TooOld,
        false => PackAge::Older,
    };
    Some(OtherVersion {
        age,
        game: made_for.map(String::from),
    })
}

/// The format that the client of the game says it takes, which it does since 1.14.
fn stated(client: &Path) -> Option<Format> {
    let about: Value = from_json(read(client, "version.json", LARGEST).ok()?).ok()?;
    let version = about.get("pack_version")?;
    let Some(major) = version.get("resource_major") else {
        return format(version.get("resource").unwrap_or(version), 0);
    };
    let minor = version.get("resource_minor").and_then(Value::as_u64);
    format(major, u32::try_from(minor?).ok()?)
}

/// The format of a release.
fn listed(game: &str) -> Option<Format> {
    let game = Version::read(game)?;
    let is_in = |row: &&Row| {
        let (first, last) = (Version::read(row.first), Version::read(row.last));
        first.is_some_and(|first| first <= game) && last.is_some_and(|last| game <= last)
    };
    ROWS.iter().find(is_in).map(|row| row.format)
}

/// Whether little of a pack for the one version may fit the other. The launcher says so when more than two years lie
/// between them, or the version that gave the textures of blocks and items other names. Without the list of versions
/// it does not know.
pub(super) fn is_far_behind(old: &str, game: &str, all: &Releases) -> bool {
    let (Some(old), Some(now)) = (all.came_out(old), all.came_out(game)) else {
        return false;
    };
    let is_between = |renamed| old < renamed && renamed <= now;
    now - old > FAR || all.came_out(RENAMED).is_some_and(is_between)
}

/// Whether the player chooses the pack in the game alone. From 1.6.1 to 1.6.4 it uses one at a
/// time and writes that down in another way. The versions before have no resource packs.
pub(crate) fn is_chosen_in_game(game: &str) -> bool {
    let [first, end] = ["1.6", "1.7"].map(Version::read);
    let game = Version::read(game);
    first <= game && game < end
}

#[cfg(test)]
mod tests;
