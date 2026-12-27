//! Puts the files of a game version into the shared store: the game itself, its libraries, its native
//! code and its assets. Every file is the one that the description of the version names, by its size and
//! its SHA-1. What is there already is checked and not fetched again.

mod assets;
mod natives;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::meta::description::kept::{self, Sources};
use crate::meta::{Computer, Remote, Resolved, Services, unreadable};
use crate::net::{self, CancellationToken, Download, Expected, Net, Transfer};
use crate::store::{on_the_disk, patiently};
use crate::task::Step;
use crate::text::{Text, say};

pub(crate) use assets::lay_out;
pub(crate) use natives::unpack;

const LIBRARIES: &str = "shared/libraries";

/// How many files are read at a time at most.
const MOST_READERS: usize = 8;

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
        // The index of the assets says what else there is to fetch, so it comes first. It is not in the
        // numbers of the task: they begin when it is known how much there is.
        let index = assets::index_of(&resolved, &self.root)?;
        let uncounted = Transfer::new();
        self.net.download(&index, &uncounted, step.stop()).await?;

        step.stage(say("install.checking"));
        let stop = step.stop().clone();
        let server = self.services.assets.clone();
        on_the_disk(&self.root, move |root| {
            let mut files = files_of(&resolved, root)?;
            assets::add(&mut files, &resolved, root, &server)?;
            missing(files.all, &stop)
        })
        .await
    }
}

/// The error with a sentence about the state things are in. A player who stopped the install needs none.
fn with_state(error: Error, sentence: Text) -> Error {
    match error.code {
        ErrorCode::Cancelled => error,
        _ => error.with_state(sentence),
    }
}

/// The files that a version needs, each once.
struct Files {
    /// The version, for the log.
    id: String,
    all: Vec<Download>,
    /// Which file belongs at a place.
    places: HashMap<String, usize>,
}

impl Files {
    fn of(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            all: Vec::new(),
            places: HashMap::new(),
        }
    }

    fn add(&mut self, target: PathBuf, remote: &Remote) -> Result<()> {
        let expected = expected(&self.id, remote)?;
        // Windows takes two names that differ in small and large letters for the same.
        match self.places.entry(target.to_string_lossy().to_lowercase()) {
            Entry::Vacant(place) => {
                place.insert(self.all.len());
                self.all.push(Download {
                    url: remote.url.clone(),
                    target,
                    expected,
                });
                Ok(())
            }
            Entry::Occupied(place) if self.all[*place.get()].expected == expected => Ok(()),
            Entry::Occupied(_) => {
                let fault = format!("two different files belong at {}", target.display());
                Err(unreadable(&self.id, fault))
            }
        }
    }
}

/// The game itself and its libraries. The native code of a library can be named beside the library.
fn files_of(resolved: &Resolved, root: &Path) -> Result<Files> {
    let client = &resolved.client;
    let game = (client_of(root, &client.version), &client.file);
    let libraries = resolved.libraries.iter();
    let libraries = libraries.map(|library| (library_of(root, &library.path), &library.file));
    let natives = resolved.natives.iter();
    let natives = natives.map(|native| (library_of(root, &native.path), &native.file));

    let mut files = Files::of(&resolved.id);
    for (target, remote) in std::iter::once(game).chain(libraries).chain(natives) {
        files.add(target, remote)?;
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
/// A version has thousands of them and a player waits for this, so several are read at a time.
fn missing(files: Vec<Download>, stop: &CancellationToken) -> Result<Vec<Download>> {
    let next = AtomicUsize::new(0);
    let look = || {
        let mut missing = Vec::new();
        while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            let looked = if stop.is_cancelled() {
                Err(net::cancelled())
            } else {
                fits(&file.expected, &file.target)
            };
            match looked {
                Ok(true) => {}
                Ok(false) => missing.push(file.clone()),
                Err(error) => {
                    // The others end with the file that they are at.
                    next.store(files.len(), Ordering::Relaxed);
                    return Err(error);
                }
            }
        }
        Ok(missing)
    };
    let readers = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let looked: Vec<Result<Vec<Download>>> = thread::scope(|scope| {
        let readers = 0..readers.min(MOST_READERS);
        let readers: Vec<_> = readers.map(|_| scope.spawn(look)).collect();
        let ended = readers.into_iter().map(|reader| reader.join());
        ended
            .map(|ended| ended.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    let missing = looked.into_iter().collect::<Result<Vec<_>>>()?;
    Ok(missing.into_iter().flatten().collect())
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

/// A file of the store that was right when it was installed and is not any more.
fn damaged(file: &Path, why: &str) -> Error {
    let detail = format!("{}: {why}", file.display());
    Error::new(ErrorCode::DamagedFile, say("install.damaged"), detail)
}

#[cfg(test)]
mod tests;
