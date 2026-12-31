//! Puts the files of a game version into the shared store: the game itself, its libraries, its native
//! code, its assets and the Java it runs on. Every file is the one that Mojang names, by its size and its
//! SHA-1. What is there already is checked and not fetched again.

mod assets;
pub(crate) mod client;
mod java;
mod natives;
mod repair;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::loader::Played;
use crate::meta::description::is_name;
use crate::meta::description::kept::{self, Sources};
use crate::meta::{self, Computer, Described, Remote, Resolved, Services, unreadable};
use crate::net::{CancellationToken, Download, Expected, Net, Transfer, not_reached};
use crate::store::{self, Document, on_the_disk, patiently};
use crate::task::Step;
use crate::text::{Text, say};

use assets::lay_out;
use java::Runtime;
pub(crate) use java::installed as installed_java;
use java::program_of;
pub(crate) use natives::FOLDER as NATIVES;
use natives::unpack;

const LIBRARIES: &str = "shared/libraries";

/// Beside the description of a version. It is there while every file that the version needs is.
const WHOLE: &str = "installed.json";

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
    pub async fn install(&self, played: &Played, step: &Step) -> Result<Text> {
        Ok(match self.bring(played, step).await? {
            true => say("install.done"),
            false => say("install.all-there"),
        })
    }

    /// The same, for work that has more to do. The answer says whether something was missing.
    pub async fn bring(&self, played: &Played, step: &Step) -> Result<bool> {
        let needed = self.look_up(played, Wanted::Newest, step).await?;
        let (resolved, java) = (&needed.resolved, &needed.java);
        let downloading = say("install.downloading");
        let error = match self.fetch(resolved, &java.runtime, downloading, step).await {
            Ok(fetched) => return Ok(!fetched.is_empty()),
            Err(error) => error,
        };
        // Mojang has a newer Java, which did not arrive. The game still starts with the one of before.
        if did_not_come(&error)
            && let Some(before) = &java.before
            && let Ok(missing) = self.missing(resolved, before, step).await
            && missing.is_empty()
        {
            self.goes_on_with(before, &error);
            self.is_now_whole(&resolved.id).await?;
            return Ok(false);
        }
        self.doubt(played, &error).await;
        Err(error)
    }

    /// Reads every file of a version, and fetches those that are not there or not as they should be. The
    /// answer says which these were. It is an error when one file could not be checked or put right.
    pub async fn verify(&self, played: &Played, step: &Step) -> Result<Text> {
        let needed = self.look_up(played, Wanted::InUse, step).await?;
        let downloading = say("verify.downloading");
        let java = &needed.java.runtime;
        let files = self.fetch(&needed.resolved, java, downloading, step);
        let files = files.await;
        if let Err(error) = &files {
            self.doubt(played, error).await;
        }
        let mut fetched = needed.lists;
        fetched.extend(files.iter().flatten().cloned());
        if !fetched.is_empty() {
            let names = repair::names(&fetched, &self.root);
            let id = &needed.resolved.id;
            let line = format!("the files of {id} that were fetched again: {names}");
            self.out.log(LogLevel::Info, line);
        }
        files?;
        match needed.in_doubt {
            None => Ok(repair::report(&fetched, &self.root)),
            Some(error) => Err(with_state(error, say("verify.others"))),
        }
    }

    /// What Mojang says of a version. It runs inside a tokio runtime.
    pub async fn describe(&self, id: &str) -> Result<Described> {
        kept::describe(id, &self.sources()).await
    }

    /// What the shared store says of a version. Nobody is asked.
    pub async fn described_in_the_store(
        &self,
        id: &str,
    ) -> Result<crate::meta::description::Description> {
        let (id, hosts) = (id.to_owned(), self.services.hosts.clone());
        on_the_disk(&self.root, move |root| {
            kept::in_the_store(&id, root, &hosts)
        })
        .await
    }

    /// The program of the Java that a version runs on.
    pub async fn java_of(&self, resolved: &Resolved) -> Result<PathBuf> {
        let component = resolved.java.component.clone();
        on_the_disk(&self.root, move |root| {
            program_of(&component, &Computer::this(), root)
        })
        .await
    }

    /// Unpacks the native code of a version for an instance, and says where it is.
    pub async fn unpack_natives(&self, resolved: &Resolved, instance: &str) -> Result<PathBuf> {
        let (resolved, instance) = (resolved.clone(), instance.to_owned());
        on_the_disk(&self.root, move |root| {
            unpack(&resolved, root, &instance::folder_of(root, &instance)?)
        })
        .await
    }

    /// Lays the assets out by their names, for a version that looks for them so, and says where.
    pub async fn lay_out_assets(&self, resolved: &Resolved, game_folder: &Path) -> Result<PathBuf> {
        let (resolved, game_folder) = (resolved.clone(), game_folder.to_owned());
        on_the_disk(&self.root, move |root| {
            lay_out(&resolved, root, &game_folder)
        })
        .await
    }

    async fn look_up(&self, played: &Played, java: Wanted, step: &Step) -> Result<Needed> {
        let looked_up = self.read_the_lists(played, java, step).await;
        looked_up.map_err(|error| with_state(error, say("install.nothing-new")))
    }

    async fn read_the_lists(&self, played: &Played, java: Wanted, step: &Step) -> Result<Needed> {
        step.stage(say("install.reading"));
        let computer = Computer::this();
        let from = self.sources();
        let id = played.id();
        let is_loader_made = step.unless_stopped(played.bring_loader(&from)).await?;
        let described = step.unless_stopped(kept::describe(&id, &from)).await?;
        let resolved = described.description.resolve(&computer, &[])?;
        let made = is_loader_made.then_some(&id);
        let fetched = made.into_iter().chain(&described.fetched);
        let mut lists: Vec<PathBuf> = fetched.map(|id| kept::file_of(&self.root, id)).collect();
        // The lists of the assets and of the files of the Java say what else there is to fetch, so they
        // come first. They are not in the numbers of the task: these begin when it is known how much
        // there is.
        let index = assets::index_of(&resolved, &self.root)?;
        self.list(index, &mut lists, step).await?;
        let component = &resolved.java.component;
        let java = self.java(component, &computer, java, &mut lists, step);
        let java = java.await?;
        Ok(Needed {
            resolved,
            java,
            lists,
            in_doubt: described.in_doubt,
        })
    }

    /// Brings a list of files into the store, when it is not there.
    async fn list(&self, list: Download, lists: &mut Vec<PathBuf>, step: &Step) -> Result<()> {
        let (expected, target) = (list.expected.clone(), list.target.clone());
        if on_the_disk(&self.root, move |_| fits(&expected, &target)).await? {
            return Ok(());
        }
        self.net
            .download(&list, &Transfer::new(), step.stop())
            .await?;
        lists.push(list.target);
        Ok(())
    }

    async fn java(
        &self,
        component: &str,
        computer: &Computer,
        wanted: Wanted,
        lists: &mut Vec<PathBuf>,
        step: &Step,
    ) -> Result<Java> {
        let (name, this) = (component.to_owned(), computer.clone());
        let before = on_the_disk(&self.root, move |root| {
            Ok(Runtime::installed(&name, &this, root))
        });
        let hosts = &self.services.hosts;
        let before = before.await?.filter(|before| before.comes_from(hosts));
        if let (Wanted::InUse, Some(runtime)) = (wanted, &before) {
            self.list(runtime.list()?, lists, step).await?;
            return Ok(Java {
                runtime: runtime.clone(),
                before: None,
            });
        }
        let from = self.sources();
        let newest = async {
            let found = step.unless_stopped(meta::java::find(component, computer, &from));
            let runtime = Runtime::new(found.await?, &self.root);
            self.list(runtime.list()?, lists, step).await?;
            // One that this launcher does not understand is as good as none.
            let (read, hosts) = (runtime.clone(), self.services.hosts.clone());
            on_the_disk(&self.root, move |_| read.check(&hosts)).await?;
            Ok(runtime)
        };
        match (newest.await, before) {
            (Ok(runtime), before) => Ok(Java {
                before: before.filter(|before| *before != runtime),
                runtime,
            }),
            (Err(error), Some(before)) if did_not_come(&error) => {
                self.goes_on_with(&before, &error);
                Ok(Java {
                    runtime: before,
                    before: None,
                })
            }
            (Err(error), _) => Err(error),
        }
    }

    fn goes_on_with(&self, before: &Runtime, error: &Error) {
        let version = before.version();
        let line = format!("the Java {version} of before is used: {error}");
        self.out.log(LogLevel::Warning, line);
    }

    /// Fetches what the store does not have of the version and its Java, and says which files these were.
    async fn fetch(
        &self,
        resolved: &Resolved,
        java: &Runtime,
        downloading: Text,
        step: &Step,
    ) -> Result<Vec<PathBuf>> {
        let missing = self.missing(resolved, java, step).await;
        let missing = missing.map_err(|error| with_state(error, say("install.nothing-new")))?;
        let fetched = missing.iter().map(|file| file.target.clone()).collect();
        if !missing.is_empty() {
            let mark = mark_of(&self.root, &resolved.id);
            // An error is no reason to stop: with the mark, the instance only looks readier than it is.
            let _ = on_the_disk(&self.root, move |_| Ok(std::fs::remove_file(mark))).await;
            step.stage(downloading);
            self.net
                .download_all(missing, step.transfer(), step.stop())
                .await
                .map_err(|error| with_state(error, say("install.kept")))?;
        }
        let (java, hosts) = (java.clone(), self.services.hosts.clone());
        on_the_disk(&self.root, move |_| java.finish(&hosts)).await?;
        self.is_now_whole(&resolved.id).await?;
        Ok(fetched)
    }

    /// A file that is not as the version says can mean that the version is wrong. What a loader made is then
    /// thrown away, so that the next try asks its servers anew. Mojang's own is checked by its hash. Only for
    /// an install that has failed: whoever goes on needs the version.
    async fn doubt(&self, played: &Played, error: &Error) {
        if played.loader.is_none() || error.code != ErrorCode::WrongContent {
            return;
        }
        let id = played.id();
        let line = format!("the version {id} is made anew the next time: {error}");
        self.out.log(LogLevel::Warning, line);
        let file = kept::file_of(&self.root, &id);
        // It may be gone already, and otherwise the next try fails as this one did.
        let _ = on_the_disk(&self.root, move |_| Ok(std::fs::remove_file(file))).await;
    }

    async fn is_now_whole(&self, id: &str) -> Result<()> {
        let mark = mark_of(&self.root, id);
        on_the_disk(&self.root, move |_| {
            if mark.is_file() {
                return Ok(());
            }
            store::write(&mark, &Whole {})
        })
        .await
    }

    async fn missing(
        &self,
        resolved: &Resolved,
        java: &Runtime,
        step: &Step,
    ) -> Result<Vec<Download>> {
        step.stage(say("install.checking"));
        let stop = step.stop().clone();
        let (resolved, java) = (resolved.clone(), java.clone());
        let Services { assets, hosts, .. } = self.services.clone();
        on_the_disk(&self.root, move |root| {
            let mut files = files_of(&resolved, root)?;
            assets::add(&mut files, &resolved, root, &assets)?;
            java.add_to(&mut files, &hosts)?;
            missing(files.all, &stop)
        })
        .await
    }

    fn sources(&self) -> Sources<'_> {
        Sources {
            services: &self.services,
            net: &self.net,
            root: &self.root,
            out: &self.out,
        }
    }
}

/// The content of the mark. That it is there says it all.
#[derive(Serialize, Deserialize)]
struct Whole {}

impl Document for Whole {
    const SCHEMA: u32 = 1;
}

fn mark_of(root: &Path, id: &str) -> PathBuf {
    kept::file_of(root, id).with_file_name(WHOLE)
}

/// Whether the last install of a version came to its end, and nothing was found missing since. It is a quick
/// look, for a screen: whoever starts the game has every file checked first.
pub(crate) fn is_whole(root: &Path, id: &str) -> bool {
    is_name(id) && mark_of(root, id).is_file()
}

/// Which build of the Java is meant.
#[derive(Clone, Copy)]
enum Wanted {
    /// The one that Mojang has now.
    Newest,
    /// The one that is there, when there is one.
    InUse,
}

/// What a version is made of, and the Java that it runs on.
struct Needed {
    resolved: Resolved,
    java: Java,
    /// The descriptions and the lists of files that had to be fetched to know it.
    lists: Vec<PathBuf>,
    /// Why a description in the store is perhaps not the one that Mojang has.
    in_doubt: Option<Error>,
}

/// Whether something newer is not to be had from Mojang, or is of no use, so that what is there already
/// has to do.
fn did_not_come(error: &Error) -> bool {
    not_reached(error) || error.code == ErrorCode::WrongContent
}

/// The Java that an install brings.
struct Java {
    runtime: Runtime,
    /// The build that is there, when Mojang has a newer one.
    before: Option<Runtime>,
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

/// Where the store has the files of a version that a launch names.
pub(crate) struct InTheStore {
    pub client: PathBuf,
    /// The folder of all libraries.
    pub libraries: PathBuf,
    pub assets: PathBuf,
    /// The file that says how the game writes its log.
    pub logging: Option<PathBuf>,
}

pub(crate) fn in_the_store(resolved: &Resolved, root: &Path) -> InTheStore {
    let logging = resolved.logging.as_ref();
    InTheStore {
        client: client_of(root, &resolved.client.version),
        libraries: root.join(LIBRARIES),
        assets: root.join(assets::FOLDER),
        logging: logging.map(|logging| assets::place_of_the_logging(root, logging)),
    }
}

/// Where the game itself is kept once it is installed. A version is named in the file of an instance, which can come
/// from anybody, so a name that leads somewhere else has no place.
pub(crate) fn place_of_the_client(root: &Path, version: &str) -> Option<PathBuf> {
    is_name(version).then(|| client_of(root, version))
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
/// file. The profile of a mod loader leaves some out, and they are added before it gets into the store.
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
                Err(Error::cancelled())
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

/// A file that could not be put where the game looks for it.
fn not_unpacked(path: &Path, error: &std::io::Error) -> Error {
    Error::new(
        ErrorCode::Storage,
        say("install.not-unpacked"),
        format!("{}: {error}", path.display()),
    )
}

#[cfg(test)]
pub(crate) mod tests;
