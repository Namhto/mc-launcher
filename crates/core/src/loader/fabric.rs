//! What Fabric Meta says: which versions of the game Fabric supports, which versions of its loader there
//! are, and what a loader adds to the game, its launch profile.
//!
//! Fabric Meta can also be asked for the loaders of one version of the game. It answers with every
//! loader there is and the libraries of each, 600 kB that are the same for all versions. The two lists
//! that are read here say as much in a tenth of that, for every version at once.

use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::meta::description::kept::{self, Sources};
use crate::meta::description::{cut, is_name, is_part, read};
use crate::meta::list::{self, Listing, now};
use crate::meta::{Description, Services};
use crate::net::Fetched;
use crate::store::{Document, on_the_disk};
use crate::text::say;

/// Where the lists and the profiles are kept, inside the data folder.
const GAMES: &str = "cache/fabric-games.json";
const LOADERS: &str = "cache/fabric-loaders.json";
const PROFILES: &str = "cache/fabric";

/// How long a list is used before Fabric is asked for it again, in seconds. Fabric Meta itself says that
/// its answers hold for half an hour, and it has no name for a state of them to ask with.
const FRESH: i64 = 30 * 60;

/// What Fabric has for one version of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricVersions {
    pub support: Support,
    /// Why Fabric could not be asked now. The answer is then the one from before, and a version of the
    /// game that is newer than that counts as not supported.
    pub problem: Option<Error>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Support {
    /// With the versions of the loader, the newest first. The first ones of all, before 0.4, are left
    /// out: their files are on servers that the launcher does not fetch from.
    Supported(Vec<LoaderVersion>),
    /// Fabric does not run with this version of the game, as with every one before 1.14.
    NotSupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoaderVersion {
    /// Such as "0.20.1". It is safe as a part of the name of a folder.
    pub version: String,
    /// Whether Fabric recommends it.
    pub stable: bool,
}

/// The versions of the game that Fabric supports, as they are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Games {
    updated: i64,
    games: Vec<String>,
}

/// The versions of the loader, as they are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Loaders {
    updated: i64,
    loaders: Vec<LoaderVersion>,
}

impl Document for Games {
    const SCHEMA: u32 = 1;
}

impl Document for Loaders {
    const SCHEMA: u32 = 1;
}

/// A version of the game in Fabric's answer. What it has beside its name is left aside.
#[derive(Deserialize)]
struct Game {
    version: String,
}

impl Listing for Games {
    const NAME: &str = "Fabric's list of game versions";

    fn address(services: &Services) -> String {
        format!("{}/game", services.fabric)
    }

    fn read(body: &[u8], _: Option<String>, _: &Services, out: &Outlet) -> Result<Self> {
        let games = entries::<Self, Game>(body, |_| true, out)?;
        Ok(Self {
            updated: now(),
            games: games.into_iter().map(|game| game.version).collect(),
        })
    }

    fn unreadable(reason: &str) -> Error {
        unreadable(Self::NAME, reason)
    }

    fn etag(&self) -> Option<&str> {
        None
    }

    fn confirmed(self) -> Self {
        Self {
            updated: now(),
            ..self
        }
    }
}

impl Listing for Loaders {
    const NAME: &str = "Fabric's list of loaders";

    fn address(services: &Services) -> String {
        format!("{}/loader", services.fabric)
    }

    fn read(body: &[u8], _: Option<String>, _: &Services, out: &Outlet) -> Result<Self> {
        let safe = |loader: &LoaderVersion| is_part(&loader.version);
        let mut loaders = entries::<Self, _>(body, safe, out)?;
        loaders.retain(|loader| !is_from_the_beginnings(&loader.version));
        Ok(Self {
            updated: now(),
            loaders,
        })
    }

    fn unreadable(reason: &str) -> Error {
        unreadable(Self::NAME, reason)
    }

    fn etag(&self) -> Option<&str> {
        None
    }

    fn confirmed(self) -> Self {
        Self {
            updated: now(),
            ..self
        }
    }
}

/// Whether a loader is older than 0.4. The profiles of the oldest name files on other servers than
/// Fabric's, some of them over plain http.
fn is_from_the_beginnings(loader: &str) -> bool {
    let mut numbers = loader.split('.').map(str::parse::<u32>);
    matches!(
        (numbers.next(), numbers.next()),
        (Some(Ok(0)), Some(Ok(0..4)))
    )
}

/// The entries of an answer. One that cannot be used is left out, so that the player still has the
/// others.
fn entries<L: Listing, T: DeserializeOwned>(
    body: &[u8],
    usable: impl Fn(&T) -> bool,
    out: &Outlet,
) -> Result<Vec<T>> {
    let all: Vec<Value> =
        serde_json::from_slice(body).map_err(|error| L::unreadable(&error.to_string()))?;
    let count = all.len();
    let read = all.into_iter().map(serde_json::from_value::<T>);
    let entries: Vec<T> = read.filter_map(|one| one.ok().filter(&usable)).collect();
    if entries.is_empty() {
        return Err(L::unreadable("nothing in it can be read"));
    }
    if entries.len() < count {
        let left_out = count - entries.len();
        let line = format!("{}: {left_out} of {count} cannot be read", L::NAME);
        out.log(LogLevel::Warning, line);
    }
    Ok(entries)
}

/// The versions of the loader for a version of the game, or that there are none.
pub(crate) async fn versions(game: &str, from: &Sources<'_>) -> Result<FabricVersions> {
    let (games, problem) = lately::<Games>(GAMES, |games| games.updated, from).await?;
    if !games.games.iter().any(|supported| supported == game) {
        return Ok(FabricVersions {
            support: Support::NotSupported,
            problem,
        });
    }
    let loaders = lately::<Loaders>(LOADERS, |loaders| loaders.updated, from);
    let (loaders, no_loaders) = loaders.await?;
    Ok(FabricVersions {
        support: Support::Supported(loaders.loaders),
        problem: problem.or(no_loaders),
    })
}

/// A list from the cache while it is fresh, and otherwise as Fabric has it now, or else the one from
/// before with the reason.
async fn lately<L: Listing>(
    file: &str,
    updated: impl Fn(&L) -> i64,
    from: &Sources<'_>,
) -> Result<(L, Option<Error>)> {
    let file = from.root.join(file);
    let kept: Option<L> = list::in_the_cache(&file, from.out).await;
    match kept {
        Some(kept) if (0..FRESH).contains(&(now() - updated(&kept))) => Ok((kept, None)),
        kept => list::asked(from.services, from.net, &file, kept, from.out).await,
    }
}

/// The launch profile for a version of the game and one of the loader. What it says does not change once
/// it is published, so Fabric is asked only when the cache has none that can be read. The file is not the
/// same each time: Fabric writes the moment of the answer into it.
pub(crate) async fn profile(game: &str, loader: &str, from: &Sources<'_>) -> Result<Description> {
    let id = format!("fabric-loader-{loader}-{game}");
    if !is_name(game) || !is_part(loader) || !is_name(&id) {
        return Err(unknown(&id));
    }
    let understood = |bytes: &[u8]| {
        let fault = match read(bytes, &from.services.hosts) {
            Ok((profile, _)) if profile.id() != id => {
                format!("it describes {:?}", cut(profile.id()))
            }
            Ok((profile, _)) if profile.inherits_from() != Some(game) => {
                format!("it builds on {:?}", profile.inherits_from().map(cut))
            }
            Ok((profile, _)) => return Ok(profile),
            Err(fault) => fault.to_string(),
        };
        Err(unreadable(&format!("the profile {id}"), fault))
    };
    let file: PathBuf = from.root.join(PROFILES).join(format!("{id}.json"));
    let kept = on_the_disk(&file, kept::kept).await;
    match kept.and_then(|kept| kept.map(|kept| understood(&kept)).transpose()) {
        Ok(Some(profile)) => return Ok(profile),
        Ok(None) => {}
        Err(error) => {
            let line = format!("the one in the cache is of no use: {error}");
            from.out.log(LogLevel::Warning, line);
        }
    }

    let address = address_of(game, loader, from.services);
    let patience = from.services.patience_without_a_list;
    let Fetched::New { body, .. } = from.net.get_list(&address, None, patience).await? else {
        unreachable!("nothing was sent that the profile could be the same as");
    };
    let profile = understood(&body)?;
    let saved = on_the_disk(&file, move |file| kept::keep(file, &body)).await;
    if let Err(error) = saved {
        // It was read, so the launcher can go on. The next time it is fetched again.
        from.out
            .log(LogLevel::Warning, format!("the profile {id}: {error}"));
    }
    Ok(profile)
}

/// The names have nothing in them that an address cannot hold as it is, but for the space that some
/// versions of the game have.
fn address_of(game: &str, loader: &str, services: &Services) -> String {
    let game = game.replace(' ', "%20");
    format!("{}/loader/{game}/{loader}/profile/json", services.fabric)
}

/// What Fabric sent makes no sense.
fn unreadable(what: &str, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::WrongContent,
        say("fabric.unreadable"),
        format!("{what}: {reason}"),
    )
}

fn unknown(id: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        say("fabric.unknown"),
        format!("there is no profile {:?}", cut(id)),
    )
}

#[cfg(test)]
mod tests;
