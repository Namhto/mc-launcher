//! What Fabric Meta says: which versions of the game Fabric supports, which versions of its loader there
//! are, and what a loader adds to the game, its launch profile.
//!
//! Fabric Meta can also be asked for the loaders of one version of the game. It answers with every
//! loader there is and the libraries of each, 600 kB that are the same for all versions. The two lists
//! that are read here say as much in a tenth of that, for every version at once.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

use super::{Loader, LoaderKind};
use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::meta::description::kept::{self, Sources};
use crate::meta::description::{cut, is_name, is_part, read, sha1};
use crate::meta::list::{self, Listing, now};
use crate::meta::{Description, Services};
use crate::net::Fetched;
use crate::store::{Document, on_the_disk};
use crate::text::{fill, say};

/// Where the lists and the profiles are kept, inside the data folder.
const GAMES: &str = "cache/fabric-games.json";
const LOADERS: &str = "cache/fabric-loaders.json";
const PROFILES: &str = "cache/fabric";

/// How long a list is used before Fabric is asked for it again, in seconds. Fabric Meta itself says that
/// its answers hold for half an hour, and it has no name for a state of them to ask with.
const FRESH: i64 = 30 * 60;

/// What Fabric has for one version of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FabricVersions {
    pub support: Support,
    /// Why Fabric could not be asked now. The answer is then the one from before, and a version of the
    /// game that is newer than that counts as not supported.
    pub problem: Option<Error>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Support {
    Supported(LoaderVersions),
    /// Fabric does not run with this version of the game, as with every one before 1.14.
    NotSupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LoaderVersions {
    /// The one for a player who does not choose: the newest that Fabric recommends.
    pub usual: String,
    /// The newest first. The first ones of all, before 0.4, are left out: their files are on servers that
    /// the launcher does not fetch from.
    pub all: Vec<LoaderVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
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

/// The versions of the game that Fabric supports, or nothing when nobody knows. Without `asks` it is the list from before.
pub(crate) async fn games(from: &Sources<'_>, asks: bool) -> Option<Vec<String>> {
    let list = match asks {
        true => lately::<Games>(GAMES, |games| games.updated, from)
            .await
            .ok()
            .map(|(list, _)| list),
        false => list::in_the_cache::<Games>(&from.root.join(GAMES), from.out).await,
    };
    list.map(|list| list.games)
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
    let (Loaders { loaders: all, .. }, no_loaders) = loaders.await?;
    let recommended = all.iter().find(|loader| loader.stable);
    let Some(usual) = recommended.or(all.first()) else {
        return Err(Loaders::unreadable("every loader in it is too old"));
    };
    let usual = usual.version.clone();
    Ok(FabricVersions {
        support: Support::Supported(LoaderVersions { usual, all }),
        problem: problem.or(no_loaders),
    })
}

/// The loader for a player who does not choose one, for this version of the game.
pub(crate) async fn usual(game: &str, from: &Sources<'_>) -> Result<Loader> {
    usual_if_any(game, from).await?.ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidInput,
            fill("fabric.not-for", &[("version", game)]),
            format!("Fabric does not support {game:?}"),
        )
    })
}

/// The same, or nothing when Fabric does not run with this version of the game.
pub(crate) async fn usual_if_any(game: &str, from: &Sources<'_>) -> Result<Option<Loader>> {
    let FabricVersions { support, problem } = versions(game, from).await?;
    match (support, problem) {
        (Support::Supported(LoaderVersions { usual, .. }), _) => Ok(Some(Loader {
            kind: LoaderKind::Fabric,
            version: usual,
        })),
        // What Fabric said some time ago is no reason to give up.
        (Support::NotSupported, Some(problem)) => Err(problem),
        (Support::NotSupported, None) => Ok(None),
    }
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

/// The ID of the version that a loader makes of a version of the game, as Fabric has it.
pub(crate) fn id_of(game: &str, loader: &str) -> String {
    format!("fabric-loader-{loader}-{game}")
}

/// The same, when both are names that can be a part of a path and of an address.
fn safe_id(game: &str, loader: &str) -> Result<String> {
    let id = id_of(game, loader);
    if is_name(game) && is_part(loader) && is_name(&id) {
        Ok(id)
    } else {
        Err(unknown(&id))
    }
}

/// Reads a profile, which has to be the one of this loader for this version of the game.
fn understood(bytes: &[u8], id: &str, game: &str, services: &Services) -> Result<Description> {
    let fault = match read(bytes, &services.hosts) {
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
}

/// Reads a profile from its file. One that is of no use is as good as none, and the log says why.
async fn whole(
    file: &Path,
    from: &Sources<'_>,
    understood: impl Fn(&[u8]) -> Result<Description>,
) -> Option<(Description, Vec<u8>)> {
    let read = on_the_disk(file, kept::kept).await.and_then(|kept| {
        let read = kept.map(|bytes| Ok((understood(&bytes)?, bytes)));
        read.transpose()
    });
    read.unwrap_or_else(|error| {
        let line = format!("{} is of no use: {error}", file.display());
        from.out.log(LogLevel::Warning, line);
        None
    })
}

/// Puts the version that a loader makes of a version of the game into the shared store, unless it is there
/// and whole. It is Fabric's profile with one thing more: the profile has no hash and no size for the
/// loader itself and for the names of the game's classes (the intermediary), so these come from the
/// Maven server that has the two files. The answer says whether the file was written.
pub(crate) async fn bring(game: &str, loader: &str, from: &Sources<'_>) -> Result<bool> {
    let id = safe_id(game, loader)?;
    let file = kept::file_of(from.root, &id);
    let understood = |bytes: &[u8]| {
        let version = understood(bytes, &id, game, from.services)?;
        match version.unchecked_libraries().first() {
            None => Ok(version),
            Some((_, url)) => {
                let fault = format!("nothing says how to check {url:?}");
                Err(unreadable(&format!("the version {id}"), fault))
            }
        }
    };
    if whole(&file, from, understood).await.is_some() {
        return Ok(false);
    }
    let (profile, bytes) = published(game, loader, from).await?;
    let mut version: Value =
        serde_json::from_slice(&bytes).expect("it was read as a profile already");
    for (at, url) in profile.unchecked_libraries() {
        let patience = from.services.patience_without_a_list;
        let beside = format!("{url}.sha1");
        let hash = from.net.get_list(&beside, None, patience);
        let size = from.net.size_of(&url, patience);
        let (hash, size) = tokio::try_join!(hash, size)?;
        let Fetched::New { body, .. } = hash else {
            unreachable!("nothing was sent that the hash could be the same as");
        };
        let hash = String::from_utf8_lossy(&body);
        let hash = sha1(hash.trim()).ok_or_else(|| {
            let fault = format!("{:?} is no SHA-1", cut(&hash));
            unreadable(&format!("the hash of {url}"), fault)
        })?;
        let library = &mut version["libraries"][at];
        library["sha1"] = json!(hash);
        library["size"] = json!(size);
    }
    let bytes = version.to_string().into_bytes();
    understood(&bytes)?;
    on_the_disk(&file, move |file| kept::keep(file, &bytes)).await?;
    Ok(true)
}

/// The launch profile for a version of the game and one of the loader. What it says does not change once
/// it is published, so Fabric is asked only when the cache has none that can be read. The file is not the
/// same each time: Fabric writes the moment of the answer into it.
pub(crate) async fn profile(game: &str, loader: &str, from: &Sources<'_>) -> Result<Description> {
    Ok(published(game, loader, from).await?.0)
}

/// The same, with the file as it was published.
async fn published(game: &str, loader: &str, from: &Sources<'_>) -> Result<(Description, Vec<u8>)> {
    let id = safe_id(game, loader)?;
    let understood = |bytes: &[u8]| understood(bytes, &id, game, from.services);
    let file: PathBuf = from.root.join(PROFILES).join(format!("{id}.json"));
    if let Some(kept) = whole(&file, from, understood).await {
        return Ok(kept);
    }

    let address = address_of(game, loader, from.services);
    let patience = from.services.patience_without_a_list;
    let answer = from.net.get_list(&address, None, patience).await;
    // Somebody answered, and nearly always that is Fabric, which has no such pair. Then another one helps.
    let answer = answer.map_err(|error| match error.code {
        ErrorCode::Unavailable => Error::new(error.code, say("fabric.unknown"), error.detail),
        _ => error,
    });
    let Fetched::New { body, .. } = answer? else {
        unreachable!("nothing was sent that the profile could be the same as");
    };
    let profile = understood(&body)?;
    let written = body.clone();
    let saved = on_the_disk(&file, move |file| kept::keep(file, &written)).await;
    if let Err(error) = saved {
        // It was read, so the launcher can go on. The next time it is fetched again.
        from.out
            .log(LogLevel::Warning, format!("the profile {id}: {error}"));
    }
    Ok((profile, body))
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
