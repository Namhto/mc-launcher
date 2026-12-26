//! The list of every version of the game, which Mojang calls the version manifest. It is kept in the
//! cache, so that there is one to show without a network, and Mojang is asked each time whether it has
//! changed.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::Services;
use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::net::{Fetched, Net};
use crate::store::{self, Document};
use crate::text::say;

/// Where the list is kept, inside the data folder.
pub(crate) const FILE: &str = "cache/versions.json";

/// What sort of version it is, for the player to filter by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Release,
    /// Snapshots, pre-releases and release candidates.
    Snapshot,
    /// From before the first release: alpha and beta.
    Old,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GameVersion {
    /// The name that Mojang and the player use: "26.4.1".
    pub id: String,
    pub kind: Kind,
    /// When it came out, in seconds since 1970.
    pub released: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GameVersions {
    /// The ID of the latest release, which is always one of `versions`.
    pub latest: String,
    /// The newest first.
    pub versions: Vec<GameVersion>,
    /// When Mojang last said that this is the list, in seconds since 1970.
    pub updated: i64,
    /// Why Mojang could not be asked now. The list is then the one from before.
    pub problem: Option<Error>,
}

/// The list as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    etag: Option<String>,
    updated: i64,
    latest: String,
    versions: Vec<Entry>,
}

impl Document for Kept {
    const SCHEMA: u32 = 1;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    id: String,
    kind: Kind,
    released: i64,
    /// Where the description of the version is, and its hash.
    url: String,
    sha1: String,
}

impl Kept {
    /// Where the description of a version is. `None` for a version that the list does not have.
    fn about(&self, id: &str) -> Option<Published> {
        let entry = self.versions.iter().find(|version| version.id == id)?;
        Some(Published {
            url: entry.url.clone(),
            sha1: entry.sha1.clone(),
        })
    }

    fn shown(self, problem: Option<Error>) -> GameVersions {
        let versions = self.versions.into_iter();
        GameVersions {
            latest: self.latest,
            versions: versions
                .map(
                    |Entry {
                         id, kind, released, ..
                     }| GameVersion { id, kind, released },
                )
                .collect(),
            updated: self.updated,
            problem,
        }
    }
}

/// The list as Mojang has it now, or else the one from before with the reason.
pub(crate) async fn list(
    services: &Services,
    net: &Net,
    file: PathBuf,
    out: &Outlet,
) -> Result<GameVersions> {
    let kept = in_the_cache(&file, out).await;
    let (list, problem) = asked(services, net, &file, kept, out).await?;
    Ok(list.shown(problem))
}

/// The list in the cache. `None` when there is none, or one that cannot be read, which the log says.
/// Mojang has it all, so nothing is lost then.
async fn in_the_cache(file: &Path, out: &Outlet) -> Option<Kept> {
    let kept = on_the_disk(file, store::read::<Kept>).await;
    kept.unwrap_or_else(|error| {
        out.log(LogLevel::Warning, format!("the list of versions: {error}"));
        None
    })
}

/// The list as Mojang has it now, or else `kept`, the one from before, with the reason.
async fn asked(
    services: &Services,
    net: &Net,
    file: &Path,
    kept: Option<Kept>,
    out: &Outlet,
) -> Result<(Kept, Option<Error>)> {
    let patience = match kept {
        Some(_) => services.patience,
        None => services.patience_without_a_list,
    };
    let etag = kept.as_ref().and_then(|kept| kept.etag.as_deref());

    let answer = net.get_list(&services.versions, etag, patience).await;
    let new = match (answer, &kept) {
        (Ok(Fetched::Same), Some(kept)) => Ok(Kept {
            updated: now(),
            ..kept.clone()
        }),
        (Ok(Fetched::Same), None) => Err(unreadable("nothing has changed, but there is no list")),
        (Ok(Fetched::New { body, etag }), _) => read(&body, etag, out),
        (Err(error), _) => Err(error),
    };
    match (new, kept) {
        (Ok(new), _) => {
            let written = new.clone();
            let saved = on_the_disk(file, move |file| store::write(file, &written)).await;
            if let Err(error) = saved {
                out.log(LogLevel::Warning, format!("the list of versions: {error}"));
            }
            Ok((new, None))
        }
        (Err(problem), Some(kept)) => {
            out.log(
                LogLevel::Warning,
                format!("the list of versions: {problem}"),
            );
            Ok((kept, Some(problem)))
        }
        (Err(problem), None) => Err(problem),
    }
}

/// Where Mojang has the description of one version, and the hash of that file. Both are as Mojang sent
/// them: whoever uses them looks at them first.
pub(super) struct Published {
    pub url: String,
    pub sha1: String,
}

/// What a list of versions says about one of them.
pub(super) enum Listed {
    /// There is no list, or one that cannot be read. The next answer of Mojang replaces it.
    NoList,
    /// The list does not have the version: it is not Mojang's, or newer than the list.
    NotNamed,
    At(Published),
}

/// The list during one piece of work that looks at it more than once. It is read from the cache once,
/// so that the log says once that it is damaged.
pub(super) struct List {
    file: PathBuf,
    kept: Option<Kept>,
}

impl List {
    /// The list in the cache. Mojang is not asked.
    pub async fn open(file: PathBuf, out: &Outlet) -> Self {
        let kept = in_the_cache(&file, out).await;
        Self { file, kept }
    }

    pub fn about(&self, id: &str) -> Listed {
        match &self.kept {
            Some(kept) => kept.about(id).map_or(Listed::NotNamed, Listed::At),
            None => Listed::NoList,
        }
    }

    /// Asks Mojang for its list and keeps it. When Mojang could not be asked, the list is the one of
    /// before, and the answer is the reason. It is an error when there is none of before either.
    pub async fn ask(
        &mut self,
        services: &Services,
        net: &Net,
        out: &Outlet,
    ) -> Result<Option<Error>> {
        let before = self.kept.take();
        let (kept, problem) = asked(services, net, &self.file, before, out).await?;
        self.kept = Some(kept);
        Ok(problem)
    }
}

/// Work with a file blocks, so it runs where that holds up nobody.
pub(super) async fn on_the_disk<T: Send + 'static>(
    file: &Path,
    work: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T> {
    let file = file.to_owned();
    match tokio::task::spawn_blocking(move || work(&file)).await {
        Ok(done) => done,
        Err(ended) => std::panic::resume_unwind(ended.into_panic()),
    }
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs().try_into().unwrap_or(i64::MAX))
}

/// Mojang's answer. What it has beside the parts named here is left aside.
#[derive(Deserialize)]
struct Manifest {
    latest: Latest,
    versions: Vec<Value>,
}

#[derive(Deserialize)]
struct Latest {
    release: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Described {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    url: String,
    sha1: String,
    release_time: String,
}

/// A version that cannot be read is left out, so that the player still has the others.
fn read(body: &[u8], etag: Option<String>, out: &Outlet) -> Result<Kept> {
    let Manifest { latest, versions } = serde_json::from_slice(body).map_err(unreadable)?;
    let all = versions.len();
    let versions: Vec<Entry> = versions.into_iter().filter_map(entry).collect();
    if versions.len() < all {
        let left_out = all - versions.len();
        out.log(
            LogLevel::Warning,
            format!("the list of versions: {left_out} of {all} cannot be read"),
        );
    }
    let is_there = versions.iter().any(|version| version.id == latest.release);
    let latest = if is_there {
        latest.release
    } else {
        let first = versions
            .iter()
            .find(|version| version.kind == Kind::Release);
        first
            .ok_or_else(|| unreadable("it has no release"))?
            .id
            .clone()
    };
    Ok(Kept {
        etag,
        updated: now(),
        latest,
        versions,
    })
}

fn entry(described: Value) -> Option<Entry> {
    let described: Described = serde_json::from_value(described).ok()?;
    let released = OffsetDateTime::parse(&described.release_time, &Rfc3339).ok()?;
    Some(Entry {
        id: described.id,
        kind: match &*described.kind {
            "release" => Kind::Release,
            "old_beta" | "old_alpha" => Kind::Old,
            // Also a kind that Mojang may add one day: it is no release.
            _ => Kind::Snapshot,
        },
        released: released.unix_timestamp(),
        url: described.url,
        sha1: described.sha1,
    })
}

fn unreadable(reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::WrongContent,
        say("versions.unreadable"),
        format!("the version manifest: {reason}"),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use mc_launcher_test_server::{Answer, Server};
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::event::Event;
    use crate::net;

    /// A server in place of Mojang, and a folder for the list.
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
            Self {
                services: Services {
                    versions: server.url("/versions"),
                    ..Services::default()
                },
                folder: tempfile::tempdir().unwrap(),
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

        fn mojang_says(&self, answers: impl IntoIterator<Item = Answer>) {
            self.server.serve("/versions", answers);
        }

        fn file(&self) -> PathBuf {
            self.folder.path().join("versions.json")
        }

        async fn list(&self) -> Result<GameVersions> {
            list(&self.services, &self.net, self.file(), &self.out).await
        }

        /// The list was last updated at this moment.
        fn was_updated(&self, updated: i64) {
            let mut kept = store::read::<Kept>(&self.file()).unwrap().unwrap();
            kept.updated = updated;
            store::write(&self.file(), &kept).unwrap();
        }
    }

    fn described(id: &str, kind: &str, time: &str) -> Value {
        json!({ "id": id, "type": kind, "url": format!("https://piston-meta.mojang.com/{id}.json"),
            "time": "2026-12-17T14:42:22+00:00", "releaseTime": time, "sha1": "2e78",
            "complianceLevel": 1 })
    }

    fn manifest(latest: &str, versions: &[Value]) -> Answer {
        let latest = json!({ "release": latest, "snapshot": "26.4.1-rc-4" });
        Answer::status(200)
            .header("ETag", "0x8D")
            .body(json!({ "latest": latest, "versions": versions }).to_string())
    }

    fn four() -> Vec<Value> {
        vec![
            described("26.4.1-rc-4", "snapshot", "2026-12-16T13:12:00+00:00"),
            described("26.3", "release", "2026-09-15T12:00:00+00:00"),
            described("b1.7.3", "old_beta", "2011-07-07T22:00:00+00:00"),
            described("a1.0.4", "old_alpha", "2010-07-08T22:00:00+02:00"),
        ]
    }

    fn ids(list: &GameVersions) -> Vec<(&str, Kind)> {
        let versions = list.versions.iter();
        versions.map(|one| (&*one.id, one.kind)).collect()
    }

    #[tokio::test]
    async fn the_player_gets_every_version_in_mojangs_order() {
        let trial = Trial::new();
        trial.mojang_says([manifest("26.3", &four())]);

        let list = trial.list().await.unwrap();

        assert_eq!(list.latest, "26.3");
        assert_eq!(
            ids(&list),
            [
                ("26.4.1-rc-4", Kind::Snapshot),
                ("26.3", Kind::Release),
                ("b1.7.3", Kind::Old),
                ("a1.0.4", Kind::Old),
            ]
        );
        assert_eq!(list.versions[0].released, 1_797_426_720);
        assert_eq!(list.versions[3].released, 1_278_619_200);
        assert!((now() - list.updated).abs() < 60);
        assert_eq!(list.problem, None);
        // The next stories fetch the description of a version with these.
        let kept = store::read::<Kept>(&trial.file()).unwrap().unwrap();
        assert_eq!(
            kept.versions[1].url,
            "https://piston-meta.mojang.com/26.3.json"
        );
        assert_eq!(kept.versions[1].sha1, "2e78");
    }

    #[tokio::test]
    async fn a_list_that_has_not_changed_is_not_sent_again() {
        let trial = Trial::new();
        trial.mojang_says([manifest("26.3", &four()), Answer::status(304)]);
        let first = trial.list().await.unwrap();
        trial.was_updated(5);

        let second = trial.list().await.unwrap();

        assert_eq!(second.versions, first.versions);
        assert_eq!(second.problem, None);
        assert_eq!(
            trial.server.requests()[1].header("if-none-match"),
            Some("0x8D")
        );
        // Mojang has just said that this is the list.
        assert!(second.updated > 5);
        let kept = store::read::<Kept>(&trial.file()).unwrap().unwrap();
        assert_eq!(kept.updated, second.updated);
        assert_eq!(kept.etag.as_deref(), Some("0x8D"));
    }

    #[tokio::test]
    async fn a_newer_list_takes_the_place_of_the_one_before() {
        let trial = Trial::new();
        let mut five = four();
        five.insert(
            0,
            described("26.4.1", "release", "2026-12-17T14:36:40+00:00"),
        );
        trial.mojang_says([manifest("26.3", &four()), manifest("26.4.1", &five)]);
        trial.list().await.unwrap();

        assert_eq!(trial.list().await.unwrap().latest, "26.4.1");

        let kept = store::read::<Kept>(&trial.file()).unwrap().unwrap();
        assert_eq!(kept.latest, "26.4.1");
    }

    #[tokio::test]
    async fn without_an_answer_the_list_from_before_says_how_old_it_is() {
        for answer in [
            Answer::status(404),
            Answer::status(200).body("<html>"),
            Answer::status(200).after(Duration::from_secs(20)),
        ] {
            let mut trial = Trial::new();
            trial.mojang_says([manifest("26.3", &four()), answer]);
            trial.list().await.unwrap();
            trial.was_updated(1_797_518_200);
            trial.services.patience = Duration::from_millis(500);

            let list = trial.list().await.unwrap();

            assert_eq!(list.latest, "26.3");
            assert_eq!(list.versions.len(), 4);
            assert_eq!(list.updated, 1_797_518_200);
            let problem = list.problem.unwrap();
            assert_eq!(
                *trial.logged.lock().unwrap(),
                [format!("the list of versions: {problem}")]
            );
            // The good list is still there for the next time.
            let kept = store::read::<Kept>(&trial.file()).unwrap().unwrap();
            assert_eq!(kept.updated, 1_797_518_200);
        }
    }

    #[tokio::test]
    async fn a_player_who_sees_a_list_waits_less_than_one_without() {
        const LONG: Duration = Duration::from_secs(10);
        const SHORT: Duration = Duration::from_millis(200);
        let slow = || Answer::status(200).after(LONG);

        let mut trial = Trial::new();
        trial.services.patience = LONG;
        trial.services.patience_without_a_list = SHORT;
        trial.mojang_says([slow()]);
        let error = trial.list().await.unwrap_err();
        assert!(error.detail.starts_with("no answer in 200ms"), "{error}");

        let mut trial = Trial::new();
        trial.mojang_says([manifest("26.3", &four()), slow()]);
        trial.list().await.unwrap();
        trial.services.patience = SHORT;
        let problem = trial.list().await.unwrap().problem.unwrap();
        assert!(
            problem.detail.starts_with("no answer in 200ms"),
            "{problem}"
        );

        let usual = Services::default();
        assert!(usual.patience < usual.patience_without_a_list);
    }

    #[tokio::test]
    async fn without_an_answer_and_without_a_list_there_is_an_error() {
        let trial = Trial::new();
        trial.mojang_says([Answer::status(404)]);

        let error = trial.list().await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Unavailable);
        assert!(!trial.file().exists());
    }

    #[tokio::test]
    async fn a_list_that_was_damaged_is_fetched_as_a_whole() {
        let trial = Trial::new();
        std::fs::write(trial.file(), "{").unwrap();
        trial.mojang_says([manifest("26.3", &four())]);

        assert_eq!(trial.list().await.unwrap().latest, "26.3");

        assert_eq!(trial.server.requests()[0].header("if-none-match"), None);
        assert!(store::read::<Kept>(&trial.file()).unwrap().is_some());
    }

    #[tokio::test]
    async fn a_list_that_cannot_be_kept_is_still_shown() {
        let mut trial = Trial::new();
        trial.mojang_says([manifest("26.3", &four())]);
        trial.folder = tempfile::tempdir().unwrap();
        std::fs::remove_dir(trial.folder.path()).unwrap();

        assert_eq!(trial.list().await.unwrap().problem, None);

        assert_eq!(trial.logged.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_version_that_cannot_be_read_costs_only_itself() {
        let trial = Trial::new();
        let mut versions = four();
        versions.push(json!({ "id": "strange" }));
        versions.push(described("no-time", "release", "yesterday"));
        versions.push(described("new-kind", "experiment", "2026-12-16T13:12:00Z"));
        // The latest release is one of those that cannot be read.
        trial.mojang_says([manifest("no-time", &versions)]);

        let list = trial.list().await.unwrap();

        assert_eq!(list.latest, "26.3");
        assert_eq!(list.versions.len(), 5);
        assert_eq!(ids(&list)[4], ("new-kind", Kind::Snapshot));
        let logged = trial.logged.lock().unwrap();
        assert_eq!(*logged, ["the list of versions: 2 of 7 cannot be read"]);
    }

    #[tokio::test]
    async fn an_answer_without_a_release_is_no_list() {
        for answer in [
            manifest("26.3", &four()[2..]),
            Answer::status(200).body("[]"),
        ] {
            let trial = Trial::new();
            trial.mojang_says([answer]);

            let error = trial.list().await.unwrap_err();

            assert_eq!(error.code, ErrorCode::WrongContent);
            assert!(!trial.file().exists());
        }
    }
}
