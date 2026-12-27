//! Puts the files of a game version into the shared store: the game itself, its libraries and its native
//! code. Every file is the one that the description of the version names, by its size and its SHA-1. What
//! is there already is checked and not fetched again.

mod natives;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::meta::description::kept::{self, Sources};
use crate::meta::{Computer, Remote, Resolved, Services, unreadable};
use crate::net::{self, CancellationToken, Download, Expected, Net};
use crate::store::{on_the_disk, patiently};
use crate::task::Step;
use crate::text::{Text, say};

pub(crate) use natives::unpack;

const LIBRARIES: &str = "shared/libraries";

/// What an install works with. It is a copy of its own, because the work goes on in the background.
pub(crate) struct Installer {
    pub services: Services,
    pub net: Net,
    /// The data folder.
    pub root: PathBuf,
    pub out: Arc<Outlet>,
}

impl Installer {
    /// Brings one version into the store, as the work of a task. The answer says what came of it, and an
    /// error says what state things are in.
    pub async fn install(&self, id: &str, step: &Step) -> Result<Text> {
        let missing = self.missing(id, step).await;
        let missing = missing.map_err(|error| with_state(error, say("install.nothing-new")))?;
        if missing.is_empty() {
            return Ok(say("install.all-there"));
        }

        step.stage(say("install.downloading"));
        self.net
            .download_all(missing, step.transfer(), step.stop())
            .await
            .map_err(|error| with_state(error, say("install.kept")))?;
        Ok(say("install.done"))
    }

    /// What the store does not have of a version.
    async fn missing(&self, id: &str, step: &Step) -> Result<Vec<Download>> {
        step.stage(say("install.reading"));
        let from = Sources {
            services: &self.services,
            net: &self.net,
            root: &self.root,
            out: &self.out,
        };
        let described = step.unless_stopped(kept::describe(id, &from)).await?;
        let resolved = described.description.resolve(&Computer::this(), &[])?;
        let files = files_of(&resolved, &self.root)?;

        step.stage(say("install.checking"));
        let stop = step.stop().clone();
        on_the_disk(&self.root, move |_| missing(files, &stop)).await
    }
}

/// The error with a sentence about the state things are in. A player who stopped the install needs none.
fn with_state(error: Error, sentence: Text) -> Error {
    match error.code {
        ErrorCode::Cancelled => error,
        _ => error.with_state(sentence),
    }
}

/// Every file that the version needs from the store of the game and its libraries, each once: the native
/// code of a library can be named beside the library itself.
fn files_of(resolved: &Resolved, root: &Path) -> Result<Vec<Download>> {
    let client = &resolved.client;
    let game = (client_of(root, &client.version), &client.file);
    let libraries = resolved.libraries.iter();
    let libraries = libraries.map(|library| (library_of(root, &library.path), &library.file));
    let natives = resolved.natives.iter();
    let natives = natives.map(|native| (library_of(root, &native.path), &native.file));

    let mut files: Vec<Download> = Vec::new();
    let mut places = HashMap::new();
    for (target, remote) in std::iter::once(game).chain(libraries).chain(natives) {
        let expected = expected(&resolved.id, remote)?;
        // Windows takes two names that differ in small and large letters for the same.
        match places.entry(target.to_string_lossy().to_lowercase()) {
            Entry::Vacant(place) => {
                place.insert(files.len());
                files.push(Download {
                    url: remote.url.clone(),
                    target,
                    expected,
                });
            }
            Entry::Occupied(place) if files[*place.get()].expected == expected => {}
            Entry::Occupied(_) => {
                let fault = format!("two different files belong at {}", target.display());
                return Err(unreadable(&resolved.id, fault));
            }
        }
    }
    Ok(files)
}

/// Where the game itself is kept, beside its description.
fn client_of(root: &Path, version: &str) -> PathBuf {
    let versions = root.join(kept::FOLDER);
    versions.join(version).join(format!("{version}.jar"))
}

/// Where a file of a library is kept. The path is one that is safe below a folder.
fn library_of(root: &Path, path: &str) -> PathBuf {
    root.join(LIBRARIES).join(path)
}

/// A file that nothing can be checked against is not fetched. Mojang gives a size and a SHA-1 with every
/// file; only the profile of a mod loader leaves them out.
fn expected(id: &str, remote: &Remote) -> Result<Expected> {
    match (remote.size, &remote.sha1) {
        (Some(size), Some(sha1)) => Expected::sha1(size, sha1),
        _ => {
            let url = &remote.url;
            Err(unreadable(id, format!("no size or no SHA-1 for {url}")))
        }
    }
}

/// The files that are not in their places, or not as they should be. It reads every file that is there.
fn missing(files: Vec<Download>, stop: &CancellationToken) -> Result<Vec<Download>> {
    let mut missing = Vec::new();
    for file in files {
        if stop.is_cancelled() {
            return Err(net::cancelled());
        }
        if !fits(&file.expected, &file.target)? {
            missing.push(file);
        }
    }
    Ok(missing)
}

/// Whether the file in this place is the expected one. The message names no file: the name of a library
/// means nothing to a player.
fn fits(expected: &Expected, file: &Path) -> Result<bool> {
    patiently(|| expected.fits(file)).map_err(|error| {
        Error::new(
            ErrorCode::Storage,
            say("install.unreadable"),
            format!("{}: {error}", file.display()),
        )
    })
}

#[cfg(test)]
mod tests;
