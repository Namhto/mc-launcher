//! The descriptions in the shared store: `shared/versions/<id>/<id>.json`, each as it was published.
//! Mojang's are fetched when they are missing or no longer the ones in its list. One that is not in
//! that list, as a mod loader's, is there because the launcher put it there.

use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};

use super::fields::cut;
use super::{Description, Notes, read, safe, unreadable};
use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::meta::Services;
use crate::meta::versions::{self, List, Listed, Published};
use crate::net::{Net, not_reached};
use crate::store::{self, on_the_disk};
use crate::text::say;

/// Where the descriptions are, inside the data folder.
pub(crate) const FOLDER: &str = "shared/versions";

/// The largest file that is read as a description. Mojang's have about 50 kB.
const LARGEST: u64 = 8 * 1024 * 1024;

/// How many descriptions may build on one another. A mod loader on Mojang's version makes two.
const MOST_LAYERS: usize = 8;

/// How many places of what was not understood go into one line of the log.
const MOST_SHOWN: usize = 10;

/// A version of the game, with all that its description inherits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub description: Description,
    /// What of its files this launcher did not understand: the ID of the version and the place in its
    /// file. The description is the files without these places.
    pub not_understood: Vec<String>,
    /// How many places more were not understood: of one file, 100 are named at most.
    pub more_not_understood: usize,
    /// The versions whose files were not in the store, or not the right ones, and were put there.
    pub fetched: Vec<String>,
    /// Why the store does not have a file as Mojang has it, or why nobody knows whether it does. The
    /// description can be used all the same.
    pub in_doubt: Option<Error>,
}

/// What became of the files in the store while a description was read.
#[derive(Default)]
struct Kept {
    fetched: Vec<String>,
    in_doubt: Option<Error>,
}

/// What `describe` works with.
pub(crate) struct Sources<'a> {
    pub services: &'a Services,
    pub net: &'a Net,
    /// The data folder.
    pub root: &'a Path,
    pub out: &'a Outlet,
}

/// The description of a version, laid over the ones it inherits from. Mojang is asked only for what
/// the shared store does not have.
pub(crate) async fn describe(id: &str, from: &Sources<'_>) -> Result<Described> {
    let mut list = List::open(from.root.join(versions::FILE), from.out).await;
    let mut layers: Vec<Description> = Vec::new();
    let mut not_understood = Vec::new();
    let mut more_not_understood = 0;
    let mut store = Kept::default();
    let mut next = Some(id.to_owned());
    while let Some(layer) = next.take() {
        // Descriptions that inherit in a circle end here as well.
        if layers.len() == MOST_LAYERS {
            let fault = format!("it inherits from {layer:?}, which is one layer too many");
            return Err(unreadable(id, fault));
        }
        let (description, notes) = one(&layer, &mut list, &mut store, from).await?;
        more_not_understood += notes.more;
        let places = notes.places.into_iter();
        not_understood.extend(places.map(|place| format!("{layer}: {place}")));
        next = description.inherits_from.clone();
        layers.push(description);
    }
    let description = laid_over(layers);
    if !not_understood.is_empty() {
        let shown = not_understood.iter().take(MOST_SHOWN);
        let shown: Vec<&str> = shown.map(String::as_str).collect();
        from.out.log(
            LogLevel::Warning,
            format!(
                "the description of {id}: {} places are not understood: {}",
                not_understood.len() + more_not_understood,
                shown.join(", ")
            ),
        );
    }
    Ok(Described {
        description,
        not_understood,
        more_not_understood,
        fetched: store.fetched,
        in_doubt: store.in_doubt,
    })
}

/// The same as the shared store has it, whatever Mojang has published since. Nobody is asked, so it takes no time and
/// is right for a look. A launch goes by `describe`. It blocks.
pub(crate) fn in_the_store(id: &str, root: &Path, hosts: &[String]) -> Result<Description> {
    let mut layers: Vec<Description> = Vec::new();
    let mut next = Some(id.to_owned());
    while let Some(layer) = next.take() {
        if layers.len() == MOST_LAYERS || !safe::is_name(&layer) {
            return Err(unreadable(
                id,
                format!("it inherits from {:?}", cut(&layer)),
            ));
        }
        let kept = kept(&file_of(root, &layer))?.ok_or_else(|| unknown(&layer))?;
        let description = understood(&layer, &kept, hosts)?.0;
        next = description.inherits_from.clone();
        layers.push(description);
    }
    Ok(laid_over(layers))
}

/// One description from several, of which each inherits from the next.
fn laid_over(mut layers: Vec<Description>) -> Description {
    let mut description = layers.pop().expect("there is one at least");
    while let Some(above) = layers.pop() {
        description = above.over(description);
    }
    description
}

/// The description of this version in a file, and what of it was not understood.
fn understood(id: &str, bytes: &[u8], hosts: &[String]) -> Result<(Description, Notes)> {
    let (description, notes) = read(bytes, hosts).map_err(|fault| unreadable(id, fault))?;
    if description.id != id {
        let fault = format!("its file describes {:?}", description.id);
        return Err(unreadable(id, fault));
    }
    Ok((description, notes))
}

/// One description as its file has it, and what of it was not understood. What became of its file goes
/// into `store`.
async fn one(
    id: &str,
    list: &mut List,
    store: &mut Kept,
    from: &Sources<'_>,
) -> Result<(Description, Notes)> {
    if !safe::is_name(id) {
        return Err(unknown(id));
    }
    let file = file_of(from.root, id);
    let kept = on_the_disk(&file, kept).await?;
    let understood = |bytes: &[u8]| understood(id, bytes, &from.services.hosts);
    // A file from the store that could not be checked, when Mojang could not be asked: it is used when
    // it reads as a whole, and the log says so. When it does not, the reason that is told is the one
    // why Mojang was not asked, and why the file was of no use goes to the log.
    let mut unchecked = |kept: &[u8], not_asked: Error| match understood(kept) {
        Ok(whole) => {
            let line =
                format!("the description of {id} is used as it is in the store: {not_asked}");
            from.out.log(LogLevel::Warning, line);
            store.in_doubt.get_or_insert(not_asked);
            Ok(whole)
        }
        Err(fault) => {
            let line = format!("the description of {id} in the store is of no use: {fault}");
            from.out.log(LogLevel::Warning, line);
            Err(not_asked)
        }
    };
    match (known(id, kept.is_some(), list, from).await, kept) {
        (Known::At(published), kept) => {
            let Some(sha1) = safe::sha1(&published.sha1) else {
                return Err(unreadable(id, "the list of versions has no SHA-1 for it"));
            };
            if let Some(kept) = kept.as_deref().filter(|kept| sha1_of(kept) == sha1) {
                return understood(kept);
            }
            match (fetch(id, &published.url, &sha1, &file, from).await, kept) {
                (Ok((bytes, saved)), _) => {
                    // It was read, so the launcher can go on. The next time it is fetched again.
                    match saved {
                        Ok(()) => store.fetched.push(id.to_owned()),
                        Err(error) => {
                            let line = format!("the description of {id}: {error}");
                            from.out.log(LogLevel::Warning, line);
                            store.in_doubt.get_or_insert(error);
                        }
                    }
                    understood(&bytes)
                }
                // Mojang has published the version anew and cannot be reached. The file of before
                // still starts the game. The list cannot tell it from a file that was changed.
                (Err(error), Some(kept)) if not_reached(&error) => unchecked(&kept, error),
                (Err(error), _) => Err(error),
            }
        }
        // A mod loader's, which the launcher put there.
        (Known::NotNamed(_), Some(kept)) => understood(&kept),
        // As for a game without a network: nothing says what Mojang published.
        (Known::NoList(not_asked), Some(kept)) => unchecked(&kept, not_asked),
        (Known::NoList(not_asked), None) => Err(not_asked),
        // Without an answer of Mojang nobody knows whether there is such a version.
        (Known::NotNamed(not_asked), None) => Err(not_asked.unwrap_or_else(|| unknown(id))),
    }
}

/// What Mojang's list says about a version.
enum Known {
    At(Published),
    /// The list does not have it. With the reason, when the list is one of before because Mojang could
    /// not be asked for a newer one.
    NotNamed(Option<Error>),
    /// There is no list, and this is why Mojang gave none.
    NoList(Error),
}

/// What Mojang's list says about a version. The list in the cache answers when it can. Mojang is asked
/// when there is none, because then nothing says which file is Mojang's, and when neither the list nor
/// the store has the version, because the list can be older than the version.
async fn known(id: &str, kept: bool, list: &mut List, from: &Sources<'_>) -> Known {
    match list.about(id) {
        Listed::At(published) => return Known::At(published),
        Listed::NotNamed if kept => return Known::NotNamed(None),
        Listed::NotNamed | Listed::NoList => {}
    }
    match list.ask(from.services, from.net, from.out).await {
        Ok(not_asked) => match list.about(id) {
            Listed::At(published) => Known::At(published),
            Listed::NotNamed | Listed::NoList => Known::NotNamed(not_asked),
        },
        Err(error) => Known::NoList(error),
    }
}

/// Fetches the description that Mojang's list names and puts it into the shared store. The second answer
/// says whether it got there.
async fn fetch(
    id: &str,
    url: &str,
    sha1: &str,
    file: &Path,
    from: &Sources<'_>,
) -> Result<(Vec<u8>, Result<()>)> {
    if !safe::comes_from(url, &from.services.hosts) {
        let fault = format!(
            "{:?} is not on a server that game files come from",
            cut(url)
        );
        return Err(unreadable(id, fault));
    }
    let patience = from.services.patience_without_a_list;
    let bytes = from.net.get_described(url, sha1, patience).await?;
    let written = bytes.clone();
    let saved = on_the_disk(file, move |file| keep(file, &written)).await;
    Ok((bytes, saved))
}

/// Writes a description as it was published, in a folder that need not be there yet.
pub(crate) fn keep(file: &Path, bytes: &[u8]) -> Result<()> {
    let folder = file.parent().expect("the file is in a folder");
    std::fs::create_dir_all(folder).map_err(|error| store::not_saved(file, error))?;
    store::allow_to_replace(file);
    store::replace(file, bytes)
}

/// A description as it was kept. `None` when there is none, or one that is no description for its
/// size.
pub(crate) fn kept(file: &Path) -> Result<Option<Vec<u8>>> {
    use std::io::ErrorKind::{NotADirectory, NotFound};

    let bytes = std::fs::metadata(file).and_then(|found| {
        if found.len() > LARGEST {
            return Ok(None);
        }
        store::patiently(|| std::fs::read(file)).map(Some)
    });
    match bytes {
        // Also with a file where the folder of the version should be, on every system.
        Err(error) if matches!(error.kind(), NotFound | NotADirectory) => Ok(None),
        bytes => bytes.map_err(|error| store::unreadable(file, error)),
    }
}

fn sha1_of(bytes: &[u8]) -> String {
    let digits = Sha1::digest(bytes);
    digits.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Neither Mojang's list nor the shared store has such a version.
fn unknown(id: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        say("version.unknown"),
        format!("there is no version {:?}", cut(id)),
    )
}

/// Where the description of a version is kept. The ID is a name that is safe for a folder.
pub(crate) fn file_of(root: &Path, id: &str) -> PathBuf {
    root.join(FOLDER).join(id).join(format!("{id}.json"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use mc_launcher_test_server::{Answer, Server};
    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::*;
    use crate::event::Event;
    use crate::meta::{Arch, Computer, Os};
    use crate::net;

    const FABRIC: &str = "fabric-loader-0.20.1-1.20.1";

    /// A server in place of Mojang, and a data folder.
    struct Trial {
        server: Server,
        folder: TempDir,
        services: Services,
        net: Net,
        out: Outlet,
        logged: Arc<Mutex<Vec<String>>>,
    }

    impl Trial {
        fn new() -> Self {
            let server = Server::start();
            let settings = net::Settings {
                first_pause: Duration::from_millis(1),
                http_to_this_computer: true,
                ..net::Settings::default()
            };
            let logged = Arc::new(Mutex::new(Vec::new()));
            let log = Arc::clone(&logged);
            // The recorded files name Mojang's servers, and the server of the test is one more.
            let mut services = Services {
                versions: server.url("/versions"),
                ..Services::default()
            };
            services.hosts.push("127.0.0.1".to_owned());
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir_all(folder.path().join("cache")).unwrap();
            Self {
                services,
                folder,
                net: Net::new("unused", settings, |_, _| {}).unwrap(),
                out: Outlet::to(move |event| {
                    if let Event::Log(line) = event {
                        log.lock().unwrap().push(line.text);
                    }
                }),
                logged,
                server,
            }
        }

        /// Mojang's list names these versions, each with the hash of this content.
        fn mojang_lists(&self, versions: &[(&str, &[u8])]) {
            let versions = versions.iter();
            let versions: Vec<Value> = versions
                .map(|(id, content)| self.listed(id, &self.address(id), &sha1_of(content)))
                .collect();
            self.mojang_lists_as(&versions);
        }

        fn mojang_lists_as(&self, versions: &[Value]) {
            let list = json!({ "latest": { "release": "1.20.1" }, "versions": versions });
            let list = Answer::status(200).body(list.to_string());
            self.server.serve("/versions", [list]);
        }

        fn listed(&self, id: &str, url: &str, sha1: &str) -> Value {
            let _ = self;
            json!({ "id": id, "type": "release", "url": url, "sha1": sha1,
                "releaseTime": "2023-06-12T13:25:51+00:00" })
        }

        fn address(&self, id: &str) -> String {
            self.server.url(&self.path(id))
        }

        fn path(&self, id: &str) -> String {
            let _ = self;
            format!("/v/{}.json", id.replace(' ', "-"))
        }

        /// Mojang lists the version and has this description of it.
        fn mojang_has(&self, id: &str, content: &[u8]) {
            self.mojang_lists(&[(id, content)]);
            self.mojang_sends(id, content);
        }

        fn mojang_sends(&self, id: &str, content: &[u8]) {
            let file = Answer::status(200).body(content);
            self.server.serve(&self.path(id), [file]);
        }

        fn asked_for(&self, id: &str) -> usize {
            self.server.requests_for(&self.path(id)).len()
        }

        fn asked_for_the_list(&self) -> usize {
            self.server.requests_for("/versions").len()
        }

        fn file(&self, id: &str) -> PathBuf {
            file_of(self.folder.path(), id)
        }

        /// The shared store has this file, as if the launcher had put it there.
        fn store_has(&self, id: &str, content: &[u8]) {
            let file = self.file(id);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }

        /// The launcher asks for the list, as a screen does.
        async fn gets_the_list(&self) {
            let list = self.folder.path().join(versions::FILE);
            let listed = versions::list(&self.services, &self.net, list, &self.out);
            listed.await.unwrap();
        }

        async fn describe(&self, id: &str) -> Result<Described> {
            self.describe_in(self.folder.path(), id).await
        }

        /// As `describe`, with the data of the launcher in another folder.
        async fn describe_in(&self, root: &Path, id: &str) -> Result<Described> {
            let from = Sources {
                services: &self.services,
                net: &self.net,
                root,
                out: &self.out,
            };
            describe(id, &from).await
        }

        fn logged(&self) -> Vec<String> {
            self.logged.lock().unwrap().clone()
        }
    }

    fn recorded(folder: &str, id: &str) -> Vec<u8> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(folder)
            .join(format!("{id}.json"));
        fs::read(file).expect(id)
    }

    fn game() -> Vec<u8> {
        recorded("mojang/versions", "1.20.1")
    }

    /// A description that says little, with whatever a test adds.
    fn small(id: &str, more: Value) -> Vec<u8> {
        let mut file = json!({ "id": id, "mainClass": "Main" });
        for (key, value) in more.as_object().unwrap() {
            file[key] = value.clone();
        }
        file.to_string().into_bytes()
    }

    fn windows() -> Computer {
        Computer {
            os: Os::Windows,
            arch: Arch::X64,
            os_version: "10.0.26100".to_owned(),
        }
    }

    #[tokio::test]
    async fn a_description_is_fetched_once_and_then_read_from_the_shared_store() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());

        let first = trial.describe("1.20.1").await.unwrap();

        assert_eq!(first.description.id(), "1.20.1");
        assert_eq!(first.not_understood, [""; 0]);
        let resolved = first.description.resolve(&windows(), &[]).unwrap();
        assert_eq!(resolved.java.component, "java-runtime-gamma");
        assert_eq!(resolved.libraries.len(), 64);
        // In the store it is the file that Mojang published, byte for byte.
        assert_eq!(fs::read(trial.file("1.20.1")).unwrap(), game());
        assert_eq!(
            (trial.asked_for_the_list(), trial.asked_for("1.20.1")),
            (1, 1)
        );

        // Now nobody has to be asked, so it also works without a network.
        trial.server.serve("/versions", [Answer::status(500)]);
        trial
            .server
            .serve(&trial.path("1.20.1"), [Answer::status(500)]);
        let second = trial.describe("1.20.1").await.unwrap();

        assert_eq!(first.fetched, ["1.20.1"]);
        assert_eq!(second.fetched, [""; 0]);
        assert_eq!(second.description, first.description);
        assert_eq!(
            (trial.asked_for_the_list(), trial.asked_for("1.20.1")),
            (1, 1)
        );
        assert_eq!(trial.logged(), [""; 0]);
    }

    #[tokio::test]
    async fn a_description_that_mojang_has_changed_is_fetched_again() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &small("1.20.1", json!({})));
        trial.describe("1.20.1").await.unwrap();

        // Mojang publishes the version anew, and the launcher gets its list as a screen does.
        trial.mojang_has("1.20.1", &game());
        trial.gets_the_list().await;
        let changed = trial.describe("1.20.1").await.unwrap();

        let resolved = changed.description.resolve(&windows(), &[]).unwrap();
        assert_eq!(resolved.main_class, "net.minecraft.client.main.Main");
        assert_eq!(fs::read(trial.file("1.20.1")).unwrap(), game());
        assert_eq!(trial.asked_for("1.20.1"), 2);
    }

    #[tokio::test]
    async fn a_file_in_the_store_that_is_no_longer_what_mojang_published_is_fetched_again() {
        for damaged in [&b"{ \"id\": \"1.20.1\""[..], &vec![b' '; 9 * 1024 * 1024]] {
            let trial = Trial::new();
            trial.mojang_has("1.20.1", &game());
            trial.describe("1.20.1").await.unwrap();
            trial.store_has("1.20.1", damaged);

            let again = trial.describe("1.20.1").await.unwrap();

            assert_eq!(again.description.id(), "1.20.1");
            assert_eq!(fs::read(trial.file("1.20.1")).unwrap(), game());
            assert_eq!(trial.asked_for("1.20.1"), 2);
        }
    }

    #[tokio::test]
    async fn a_file_that_is_too_large_for_a_description_is_not_read() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        let mut large = small("loader", json!({ "inheritsFrom": "1.20.1" }));
        // 8 MB, where the largest of Mojang has less than 1 MB.
        large.resize(8 * 1024 * 1024, b' ');
        trial.store_has("loader", &large);

        let largest = trial.describe("loader").await.unwrap();
        large.push(b' ');
        trial.store_has("loader", &large);
        let too_large = trial.describe("loader").await.unwrap_err();

        assert_eq!(largest.description.id(), "loader");
        // Mojang does not have it, so there is no such version.
        assert_eq!(too_large.code, ErrorCode::InvalidInput);
        assert_eq!(too_large.detail, "there is no version \"loader\"");
    }

    /// As a virus scanner does that looks at a new file.
    #[tokio::test]
    async fn a_file_in_the_store_that_is_open_elsewhere_for_a_moment_is_still_read() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.describe("1.20.1").await.unwrap();
        let holder = store::hold(&trial.file("1.20.1"));

        let described = trial.describe("1.20.1").await.unwrap();

        holder.join().unwrap();
        assert_eq!(described.description.id(), "1.20.1");
        assert_eq!(trial.asked_for("1.20.1"), 1);
    }

    /// The list is gone or damaged, and so nothing says what Mojang published.
    #[tokio::test]
    async fn without_a_list_mojang_is_asked_before_a_file_in_the_store_is_believed() {
        let changed = String::from_utf8(game()).unwrap().replace(
            "net.minecraft.client.main.Main",
            "net.minecraft.client.main.Other",
        );
        for in_the_store in [&game()[..2000], changed.as_bytes()] {
            for list in [None, Some("{ damaged")] {
                let trial = Trial::new();
                trial.mojang_has("1.20.1", &game());
                trial.describe("1.20.1").await.unwrap();
                trial.store_has("1.20.1", in_the_store);
                let file = trial.folder.path().join(versions::FILE);
                match list {
                    Some(damaged) => fs::write(file, damaged).unwrap(),
                    None => fs::remove_file(file).unwrap(),
                }

                let repaired = trial.describe("1.20.1").await.unwrap();

                let resolved = repaired.description.resolve(&windows(), &[]).unwrap();
                assert_eq!(resolved.main_class, "net.minecraft.client.main.Main");
                assert_eq!(fs::read(trial.file("1.20.1")).unwrap(), game());
                assert_eq!(
                    (trial.asked_for_the_list(), trial.asked_for("1.20.1")),
                    (2, 2)
                );
            }
        }
    }

    #[tokio::test]
    async fn without_a_list_and_without_mojang_the_file_in_the_store_is_used_and_the_log_says_so() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.describe("1.20.1").await.unwrap();
        fs::remove_file(trial.folder.path().join(versions::FILE)).unwrap();
        trial.server.serve("/versions", [Answer::status(404)]);

        let described = trial.describe("1.20.1").await.unwrap();

        assert_eq!(described.description.id(), "1.20.1");
        assert_eq!(described.in_doubt.unwrap().code, ErrorCode::Unavailable);
        let logged = trial.logged();
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert!(
            logged[0].starts_with(
                "the description of 1.20.1 is used as it is in the store: Unavailable: "
            ),
            "{logged:?}"
        );
        assert_eq!(trial.asked_for_the_list(), 2);
    }

    #[tokio::test]
    async fn a_version_that_mojang_published_anew_is_the_one_of_before_while_mojang_is_away() {
        let trial = Trial::new();
        let before = small("1.20.1", json!({}));
        trial.mojang_has("1.20.1", &before);
        trial.describe("1.20.1").await.unwrap();
        // The list names the new file, and then the connection is gone.
        trial.mojang_lists(&[("1.20.1", &game())]);
        trial.gets_the_list().await;
        let away = || Answer::status(503);
        trial
            .server
            .serve(&trial.path("1.20.1"), [away(), away(), away()]);

        let described = trial.describe("1.20.1").await.unwrap();

        let resolved = described.description.resolve(&windows(), &[]);
        assert_eq!(
            resolved.unwrap_err().detail,
            "the description of 1.20.1: assetIndex is missing"
        );
        assert_eq!(fs::read(trial.file("1.20.1")).unwrap(), before);
        let logged = trial.logged();
        assert!(
            logged
                .last()
                .unwrap()
                .starts_with("the description of 1.20.1 is used as it is in the store: Network: "),
            "{logged:?}"
        );

        // A file that is cut off is no description of before, and the reason is the network. Why
        // the file was of no use is in the log.
        trial.store_has("1.20.1", &before[..10]);
        let error = trial.describe("1.20.1").await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Network);
        let logged = trial.logged();
        assert!(
            logged
                .last()
                .unwrap()
                .starts_with("the description of 1.20.1 in the store is of no use: WrongContent: "),
            "{logged:?}"
        );

        // And a file that Mojang answers with, but which is not the listed one, is never a reason to
        // fall back.
        trial.store_has("1.20.1", &before);
        trial.mojang_sends("1.20.1", &small("1.20.1", json!({ "type": "other" })));
        let error = trial.describe("1.20.1").await.unwrap_err();
        assert_eq!(error.code, ErrorCode::WrongContent);
    }

    /// 404 is what a server says that is not Mojang's own, as the page of a hotel's network.
    #[tokio::test]
    async fn the_file_of_before_also_counts_when_the_new_one_is_not_to_be_had() {
        let trial = Trial::new();
        let before = small("1.20.1", json!({}));
        trial.mojang_has("1.20.1", &before);
        trial.describe("1.20.1").await.unwrap();
        trial.mojang_lists(&[("1.20.1", &game())]);
        trial.gets_the_list().await;
        trial
            .server
            .serve(&trial.path("1.20.1"), [Answer::status(404)]);

        let described = trial.describe("1.20.1").await.unwrap();

        assert_eq!(fs::read(trial.file("1.20.1")).unwrap(), before);
        assert_eq!(described.description.id(), "1.20.1");
        let logged = trial.logged();
        assert!(
            logged.last().unwrap().starts_with(
                "the description of 1.20.1 is used as it is in the store: Unavailable: "
            ),
            "{logged:?}"
        );
    }

    #[tokio::test]
    async fn without_a_list_a_file_that_is_cut_off_fails_for_the_reason_that_mojang_was_not_asked()
    {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.describe("1.20.1").await.unwrap();
        trial.store_has("1.20.1", &game()[..2000]);
        fs::remove_file(trial.folder.path().join(versions::FILE)).unwrap();
        let away = || Answer::status(503);
        trial.server.serve("/versions", [away(), away(), away()]);

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Network);
        // Nothing was used, so the log does not say so. It says why the file was of no use.
        let logged = trial.logged();
        assert!(
            logged
                .last()
                .unwrap()
                .starts_with("the description of 1.20.1 in the store is of no use: WrongContent: "),
            "{logged:?}"
        );
        assert!(
            !logged.iter().any(|line| line.contains("is used as it is")),
            "{logged:?}"
        );
    }

    /// Mojang answers, but not with a list. The game of before still starts, and the log says why.
    #[tokio::test]
    async fn without_a_list_an_answer_that_is_no_list_leaves_the_file_in_the_store_to_be_used() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.describe("1.20.1").await.unwrap();
        fs::remove_file(trial.folder.path().join(versions::FILE)).unwrap();
        let page = Answer::status(200).body("<html>Sign in to the network</html>");
        trial.server.serve("/versions", [page]);

        let described = trial.describe("1.20.1").await.unwrap();

        assert_eq!(described.description.id(), "1.20.1");
        let logged = trial.logged();
        assert!(
            logged.last().unwrap().starts_with(
                "the description of 1.20.1 is used as it is in the store: WrongContent: "
            ),
            "{logged:?}"
        );
    }

    #[tokio::test]
    async fn a_version_that_an_old_list_does_not_have_is_not_called_unknown_while_mojang_is_away() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.gets_the_list().await;
        let away = || Answer::status(503);
        trial.server.serve("/versions", [away(), away(), away()]);
        trial.store_has(
            "loader",
            &small("loader", json!({ "inheritsFrom": "1.20.2" })),
        );

        let alone = trial.describe("1.20.2").await.unwrap_err();
        let below_a_loader = trial.describe("loader").await.unwrap_err();

        assert_eq!(alone.code, ErrorCode::Network);
        assert_eq!(below_a_loader.code, ErrorCode::Network);
        assert_eq!(
            &*alone.message,
            "The download server has a problem. Try again later."
        );
    }

    #[tokio::test]
    async fn what_mojang_sends_in_place_of_the_listed_file_is_not_kept() {
        let trial = Trial::new();
        trial.mojang_lists(&[("1.20.1", &game())]);
        trial.mojang_sends("1.20.1", &small("1.20.1", json!({})));

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent);
        assert!(
            error
                .message
                .starts_with("A file from the download server is not the one")
        );
        assert!(!trial.file("1.20.1").exists());
        assert!(!trial.file("1.20.1").parent().unwrap().exists());
    }

    #[tokio::test]
    async fn a_version_that_neither_mojang_nor_the_store_has_is_not_known() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());

        let error = trial.describe("1.20.2").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            &*error.message,
            "MC Launcher does not know this game version. Choose another one."
        );
        assert_eq!(error.detail, "there is no version \"1.20.2\"");
        // The list was asked for, because it could have been older than the version.
        assert_eq!(trial.asked_for_the_list(), 1);
    }

    #[tokio::test]
    async fn a_list_that_does_not_have_the_version_is_not_sent_again_when_it_has_not_changed() {
        let trial = Trial::new();
        let listed = trial.listed("1.20.1", &trial.address("1.20.1"), &sha1_of(&game()));
        let list = json!({ "latest": { "release": "1.20.1" }, "versions": [listed] });
        let list = Answer::status(200)
            .header("ETag", "0x8D")
            .body(list.to_string());
        trial.server.serve("/versions", [list, Answer::status(304)]);
        trial.gets_the_list().await;

        let error = trial.describe("1.20.2").await.unwrap_err();

        assert_eq!(error.detail, "there is no version \"1.20.2\"");
        let asked = trial.server.requests_for("/versions");
        assert_eq!(asked[1].header("if-none-match"), Some("0x8D"));
    }

    #[tokio::test]
    async fn an_id_that_cannot_be_the_name_of_a_folder_is_not_looked_for() {
        let trial = Trial::new();
        let outside = trial.folder.path().join("shared/outside/outside.json");
        fs::create_dir_all(outside.parent().unwrap()).unwrap();
        fs::write(&outside, small("outside", json!({}))).unwrap();
        trial.mojang_lists_as(&[trial.listed("../outside", &trial.address("x"), &"0".repeat(40))]);

        for id in ["../outside", "..", "", "a/b", "C:", "nul", "1.20.1 "] {
            let error = trial.describe(id).await.unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{id:?}");
            assert_eq!(error.detail, format!("there is no version {id:?}"));
        }
        assert!(trial.server.requests().is_empty());
    }

    #[tokio::test]
    async fn an_id_with_a_space_is_a_folder_with_a_space() {
        let trial = Trial::new();
        let id = "1.14 Pre-Release 5";
        trial.mojang_has(id, &small(id, json!({})));

        let described = trial.describe(id).await.unwrap();

        assert_eq!(described.description.id(), id);
        let file = trial
            .folder
            .path()
            .join(format!("shared/versions/{id}/{id}.json"));
        assert!(file.exists());
    }

    #[tokio::test]
    async fn a_description_on_another_server_than_mojangs_is_not_asked_for() {
        let trial = Trial::new();
        let elsewhere = trial.address("1.20.1").replace("127.0.0.1", "localhost");
        trial.mojang_lists_as(&[trial.listed("1.20.1", &elsewhere, &sha1_of(&game()))]);
        trial.mojang_sends("1.20.1", &game());

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent);
        assert_eq!(
            &*error.message,
            "MC Launcher does not understand the files of this game version. Update MC Launcher, \
             or choose another game version."
        );
        assert_eq!(
            error.detail,
            format!(
                "the description of 1.20.1: {elsewhere:?} is not on a server that game files \
                 come from"
            )
        );
        assert_eq!(trial.asked_for("1.20.1"), 0);
    }

    #[tokio::test]
    async fn the_first_of_two_versions_with_the_same_id_counts() {
        let trial = Trial::new();
        let sha1 = sha1_of(&game());
        trial.mojang_lists_as(&[
            trial.listed("1.20.1", &trial.address("1.20.1"), &sha1),
            trial.listed("1.20.1", "https://example.org/1.20.1.json", &sha1),
        ]);
        trial.mojang_sends("1.20.1", &game());

        let described = trial.describe("1.20.1").await.unwrap();

        assert_eq!(described.description.id(), "1.20.1");
    }

    #[tokio::test]
    async fn a_list_without_a_hash_for_the_version_is_no_reason_to_trust_a_file() {
        let trial = Trial::new();
        trial.mojang_lists_as(&[trial.listed("1.20.1", &trial.address("1.20.1"), "2e78")]);
        trial.mojang_sends("1.20.1", &game());
        trial.store_has("1.20.1", &game());
        trial.gets_the_list().await;

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent);
        assert_eq!(
            error.detail,
            "the description of 1.20.1: the list of versions has no SHA-1 for it"
        );
        assert_eq!(trial.asked_for("1.20.1"), 0);
    }

    #[tokio::test]
    async fn a_fabric_profile_in_the_store_is_laid_over_mojangs_version() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.store_has(FABRIC, &recorded("fabric/profiles", FABRIC));

        let described = trial.describe(FABRIC).await.unwrap();

        assert_eq!(described.not_understood, [""; 0]);
        let resolved = described.description.resolve(&windows(), &[]).unwrap();
        assert_eq!(resolved.id, FABRIC);
        assert_eq!(
            resolved.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert_eq!(resolved.java.component, "java-runtime-gamma");
        assert_eq!(resolved.libraries.len(), 8 + 64);
        assert_eq!(
            resolved.jvm.last().unwrap(),
            "-DFabricMcEmu= net.minecraft.client.main.Main "
        );
        // Mojang knows nothing of the profile, and was asked for its own version only.
        assert_eq!(
            (trial.asked_for_the_list(), trial.asked_for("1.20.1")),
            (1, 1)
        );
        assert_eq!(trial.asked_for(FABRIC), 0);

        // The second time nobody is asked.
        trial.describe(FABRIC).await.unwrap();
        assert_eq!(
            (trial.asked_for_the_list(), trial.asked_for("1.20.1")),
            (1, 1)
        );
    }

    #[tokio::test]
    async fn descriptions_that_inherit_in_a_circle_are_refused() {
        let trial = Trial::new();
        trial.store_has("a", &small("a", json!({ "inheritsFrom": "b" })));
        trial.store_has("b", &small("b", json!({ "inheritsFrom": "a" })));
        trial.store_has("self", &small("self", json!({ "inheritsFrom": "self" })));

        let circle = trial.describe("a").await.unwrap_err();
        let alone = trial.describe("self").await.unwrap_err();

        assert_eq!(circle.code, ErrorCode::WrongContent);
        assert_eq!(
            circle.detail,
            "the description of a: it inherits from \"a\", which is one layer too many"
        );
        assert_eq!(
            alone.detail,
            "the description of self: it inherits from \"self\", which is one layer too many"
        );
    }

    #[test]
    fn a_look_takes_from_the_store_only_what_is_the_version_that_was_asked_for() {
        let trial = Trial::new();
        trial.store_has("a", &small("a", json!({ "inheritsFrom": "b" })));
        trial.store_has("b", &small("b", json!({})));
        trial.store_has("other", &small("a", json!({})));
        trial.store_has("away", &small("away", json!({ "inheritsFrom": "../b" })));
        trial.store_has("alone", &small("alone", json!({ "inheritsFrom": "none" })));
        trial.store_has("self", &small("self", json!({ "inheritsFrom": "self" })));
        let look = |id: &str| in_the_store(id, trial.folder.path(), &trial.services.hosts);

        assert_eq!(look("a").unwrap().id, "a");
        let refused = ["other", "away", "alone", "self", "none", "../b"];
        let codes = refused.map(|id| look(id).unwrap_err().code);

        use ErrorCode::{InvalidInput, WrongContent};
        let [wrong, invalid] = [WrongContent, InvalidInput];
        assert_eq!(codes, [wrong, wrong, invalid, wrong, invalid, wrong]);
        assert_eq!(trial.server.requests().len(), 0);
    }

    #[tokio::test]
    async fn eight_descriptions_may_build_on_one_another_and_no_more() {
        let trial = Trial::new();
        let layer = |number: usize| format!("layer-{number}");
        for number in 1..=9 {
            let below = json!({ "inheritsFrom": layer(number + 1),
                "arguments": { "game": [format!("--{number}")] } });
            let more = if number == 9 { json!({}) } else { below };
            trial.store_has(&layer(number), &small(&layer(number), more));
        }

        let eight = trial.describe("layer-2").await.unwrap();
        let nine = trial.describe("layer-1").await.unwrap_err();

        assert_eq!(eight.description.id(), "layer-2");
        assert_eq!(
            nine.detail,
            "the description of layer-1: it inherits from \"layer-9\", which is one layer too many"
        );
    }

    #[tokio::test]
    async fn a_description_whose_parent_is_missing_says_which_version_is_not_known() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.store_has(
            "loader",
            &small("loader", json!({ "inheritsFrom": "1.19.4" })),
        );

        let error = trial.describe("loader").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.detail, "there is no version \"1.19.4\"");
    }

    #[tokio::test]
    async fn a_file_that_describes_another_version_than_its_name_says_is_refused() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &small("1.20.2", json!({})));
        trial.store_has("loader", &small("other", json!({})));

        let from_mojang = trial.describe("1.20.1").await.unwrap_err();
        let from_the_store = trial.describe("loader").await.unwrap_err();

        assert_eq!(from_mojang.code, ErrorCode::WrongContent);
        assert_eq!(
            from_mojang.detail,
            "the description of 1.20.1: its file describes \"1.20.2\""
        );
        assert_eq!(
            from_the_store.detail,
            "the description of loader: its file describes \"other\""
        );
    }

    #[tokio::test]
    async fn a_description_that_cannot_be_read_is_refused_with_the_place_of_the_fault() {
        let trial = Trial::new();
        let faulty = small("1.20.1", json!({ "libraries": [{ "name": "a:b" }] }));
        trial.mojang_has("1.20.1", &faulty);

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent);
        assert_eq!(
            &*error.message,
            "MC Launcher does not understand the files of this game version. Update MC Launcher, \
             or choose another game version."
        );
        assert_eq!(
            error.detail,
            "the description of 1.20.1: libraries[0].name: \"a:b\" is no name of a library"
        );
    }

    #[tokio::test]
    async fn what_was_not_understood_is_said_with_its_version_and_goes_to_the_log() {
        let trial = Trial::new();
        let newer = small(
            "27.1",
            json!({ "agents": [], "downloads": { "bundle": {} } }),
        );
        trial.mojang_has("27.1", &newer);
        let loader = small("loader", json!({ "inheritsFrom": "27.1", "mods": [] }));
        trial.store_has("loader", &loader);

        let described = trial.describe("loader").await.unwrap();

        assert_eq!(
            described.not_understood,
            ["loader: mods", "27.1: agents", "27.1: downloads.bundle"]
        );
        assert_eq!(
            trial.logged(),
            [
                "the description of loader: 3 places are not understood: loader: mods, 27.1: \
              agents, 27.1: downloads.bundle"
            ]
        );
    }

    #[tokio::test]
    async fn a_single_place_that_is_not_understood_goes_to_the_log_as_well() {
        let trial = Trial::new();
        trial.mojang_has("27.1", &small("27.1", json!({ "agents": [] })));

        trial.describe("27.1").await.unwrap();

        assert_eq!(
            trial.logged(),
            ["the description of 27.1: 1 places are not understood: 27.1: agents"]
        );
    }

    #[tokio::test]
    async fn the_log_names_ten_places_at_most() {
        let trial = Trial::new();
        let mut more = json!({});
        for number in 10..25 {
            more[format!("new-{number}")] = json!(1);
        }
        trial.mojang_has("27.1", &small("27.1", more));

        let described = trial.describe("27.1").await.unwrap();

        assert_eq!(described.not_understood.len(), 15);
        let logged = trial.logged();
        assert!(
            logged[0].starts_with(
                "the description of 27.1: 15 places are not understood: 27.1: new-10, "
            ),
            "{logged:?}"
        );
        assert!(logged[0].ends_with(", 27.1: new-19"), "{logged:?}");
    }

    #[tokio::test]
    async fn the_log_has_the_number_of_all_places_of_a_file_that_has_more_than_are_kept() {
        let trial = Trial::new();
        trial.mojang_has("27.1", &small("27.1", json!({ "agents": [] })));
        let mut many = json!({ "inheritsFrom": "27.1" });
        for number in 0..250 {
            many[format!("new-{number:03}")] = json!(1);
        }
        trial.store_has("loader", &small("loader", many));

        let described = trial.describe("loader").await.unwrap();

        assert_eq!(described.not_understood.len(), 101);
        assert_eq!(described.not_understood[99], "loader: new-099");
        assert_eq!(described.not_understood[100], "27.1: agents");
        assert_eq!(described.more_not_understood, 150);
        let logged = trial.logged();
        assert!(
            logged[0].starts_with(
                "the description of loader: 251 places are not understood: loader: new-000, "
            ),
            "{logged:?}"
        );
        assert!(logged[0].ends_with(", loader: new-009"), "{logged:?}");
    }

    #[tokio::test]
    async fn a_description_is_waited_for_as_long_as_a_list_that_is_missing() {
        const LONG: Duration = Duration::from_secs(10);
        const SHORT: Duration = Duration::from_millis(200);
        let mut trial = Trial::new();
        trial.mojang_lists(&[("1.20.1", &game())]);
        trial.gets_the_list().await;
        // Nothing can be shown or started without it, so the patience of a list on a screen is not
        // the one that counts.
        trial.services.patience = LONG;
        trial.services.patience_without_a_list = SHORT;
        let slow = Answer::status(200).after(LONG);
        trial.server.serve(&trial.path("1.20.1"), [slow]);

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert!(error.detail.starts_with("no answer in 200ms"), "{error}");
    }

    #[tokio::test]
    async fn a_store_that_cannot_be_looked_into_is_not_taken_for_an_empty_one() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        // No system has a folder of this name, and none says that the file is missing.
        let nowhere = trial.folder.path().join("no\0folder");

        let error = trial.describe_in(&nowhere, "1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(trial.asked_for("1.20.1"), 0);
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_read_is_asked_for_again() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        fs::write(trial.folder.path().join(versions::FILE), "{ damaged").unwrap();

        let described = trial.describe("1.20.1").await.unwrap();

        assert_eq!(described.description.id(), "1.20.1");
        assert_eq!(trial.asked_for_the_list(), 1);
        let logged = trial.logged();
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert!(
            logged[0].starts_with("the list of versions: "),
            "{logged:?}"
        );
    }

    /// Each layer looks at the list, and without an answer of Mojang the damaged one stays.
    #[tokio::test]
    async fn a_list_that_cannot_be_read_is_in_the_log_once_for_all_layers() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.store_has("1.20.1", &game());
        trial.store_has(FABRIC, &recorded("fabric/profiles", FABRIC));
        trial.server.serve("/versions", [Answer::status(404)]);
        fs::write(trial.folder.path().join(versions::FILE), "{ damaged").unwrap();

        let described = trial.describe(FABRIC).await.unwrap();

        assert_eq!(described.description.id(), FABRIC);
        let logged = trial.logged();
        let starts = [
            "the list of versions: ".to_owned(),
            format!("the description of {FABRIC} is used as it is in the store: Unavailable: "),
            "the description of 1.20.1 is used as it is in the store: Unavailable: ".to_owned(),
        ];
        assert_eq!(logged.len(), starts.len(), "{logged:?}");
        for (line, start) in logged.iter().zip(&starts) {
            assert!(line.starts_with(start), "{logged:?}");
        }
    }

    /// The list that Mojang gave for one layer also answers for the next, when it cannot be kept.
    #[tokio::test]
    async fn a_list_that_cannot_be_kept_is_asked_for_once_for_all_layers() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        trial.store_has(FABRIC, &recorded("fabric/profiles", FABRIC));
        // A folder where the list should be: nothing reads it, and nothing takes its place.
        fs::create_dir(trial.folder.path().join(versions::FILE)).unwrap();

        let described = trial.describe(FABRIC).await.unwrap();

        assert_eq!(described.description.id(), FABRIC);
        assert_eq!(
            (trial.asked_for_the_list(), trial.asked_for("1.20.1")),
            (1, 1)
        );
        // It cannot be read, and it cannot be written.
        let logged = trial.logged();
        assert_eq!(logged.len(), 2, "{logged:?}");
    }

    #[tokio::test]
    async fn without_a_list_and_without_mojang_the_reason_is_the_network() {
        let trial = Trial::new();
        trial.server.serve("/versions", [Answer::status(404)]);

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Unavailable);
    }

    #[tokio::test]
    async fn a_description_that_cannot_be_saved_is_used_all_the_same() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        // A file where the folder of the version should be.
        let folder = trial.file("1.20.1").parent().unwrap().to_owned();
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        fs::write(&folder, "in the way").unwrap();

        let described = trial.describe("1.20.1").await.unwrap();

        assert_eq!(described.description.id(), "1.20.1");
        let logged = trial.logged();
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert!(
            logged[0].starts_with("the description of 1.20.1: Storage: "),
            "{logged:?}"
        );
        assert_eq!(described.fetched, [""; 0]);
        assert_eq!(described.in_doubt.unwrap().code, ErrorCode::Storage);
        // The next time it is fetched again.
        trial.describe("1.20.1").await.unwrap();
        assert_eq!(trial.asked_for("1.20.1"), 2);
    }

    #[tokio::test]
    async fn a_description_in_the_store_that_cannot_be_opened_is_not_taken_for_a_missing_one() {
        let trial = Trial::new();
        trial.mojang_has("1.20.1", &game());
        // A folder where the file should be: it is there, and nothing reads it.
        fs::create_dir_all(trial.file("1.20.1")).unwrap();

        let error = trial.describe("1.20.1").await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(trial.asked_for("1.20.1"), 0);
    }

    #[tokio::test]
    async fn a_long_text_of_somebody_else_is_shown_by_its_beginning() {
        let trial = Trial::new();
        let long = "a".repeat(5000);
        let elsewhere = format!("https://example.org/{long}");
        trial.mojang_lists_as(&[trial.listed("1.20.1", &elsewhere, &sha1_of(&game()))]);

        let on_another_server = trial.describe("1.20.1").await.unwrap_err();
        let unknown = trial.describe(&long).await.unwrap_err();

        assert_eq!(
            on_another_server.detail,
            format!(
                "the description of 1.20.1: {:?} is not on a server that game files come from",
                &elsewhere[..200]
            )
        );
        assert_eq!(
            unknown.detail,
            format!("there is no version {:?}", &long[..200])
        );
    }
}
