//! The Java runtimes that Mojang publishes: which there are, for which computers, and where the list of
//! the files of each one is. A version of the game names the one it runs on.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use super::description::kept::Sources;
use super::description::{comes_from, cut, is_part, sha1};
use super::list::{self, Listing, now};
use super::{Arch, Computer, Os, Services};
use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::store::{self, Document};
use crate::text::say;

/// Where the list is kept, inside the data folder.
const FILE: &str = "cache/java-runtimes.json";

/// How long the list is used before Mojang is asked for it again, in seconds. A runtime changes a few
/// times a year, and a player who starts a game does not wait for the answer each time.
const FRESH: i64 = 24 * 60 * 60;

/// The largest list of files that is read. Mojang's have less than 200 kB.
const LARGEST: u64 = 16 * 1024 * 1024;

/// One runtime for one kind of computer. The names in it are safe for a folder, and the address is on a
/// server that game files come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Published {
    /// What a version of the game calls it, such as "java-runtime-epsilon".
    pub component: String,
    /// The computers it is for, such as "windows-x64".
    pub platform: String,
    /// The build, such as "25.0.5.1-1".
    pub version: String,
    /// The list of its files.
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

impl Published {
    /// Whether the names can be those of folders.
    fn has_safe_names(&self) -> bool {
        let names = [&self.component, &self.platform, &self.version];
        names.into_iter().all(|name| is_part(name))
    }

    /// The same when it can be used, or why it cannot. Mojang's list and the one in the cache, which can
    /// have been changed since, go through this alike.
    fn checked(self, hosts: &[String]) -> std::result::Result<Self, String> {
        for name in [&self.component, &self.platform, &self.version] {
            if !is_part(name) {
                return Err(format!("{:?} is no name for a folder", cut(name)));
            }
        }
        if !comes_from(&self.url, hosts) {
            let url = cut(&self.url);
            return Err(format!(
                "{url:?} is not on a server that game files come from"
            ));
        }
        if self.size > LARGEST {
            return Err(format!("the list of its files has {} bytes", self.size));
        }
        let sha1 = sha1(&self.sha1).ok_or("the list of its files has no SHA-1")?;
        Ok(Self { sha1, ..self })
    }
}

/// The versions of the game that a Java serves. Each is a generation of Java that Mojang has moved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Serves {
    /// Java 25.
    Since26_1,
    /// Java 21.
    From1_20_5To1_21_11,
    /// Java 17.
    From1_18To1_20_4,
    /// Java 16.
    Only1_17,
    /// Java 8.
    UpTo1_16_5,
    /// One that Mojang brought out after this launcher.
    Others,
}

/// A Java as the player sees it on the Settings screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntime {
    /// The version, such as "25.0.5". While it is not known, the number of the generation: "25".
    pub version: String,
    pub serves: Serves,
    pub installed: bool,
}

/// The runtimes of each generation, the newest first, with the number of its Java. Mojang has several
/// names for one generation: they were made for snapshots, or replaced later.
pub(crate) const GENERATIONS: [(Serves, &str, &[&str]); 5] = [
    (Serves::Since26_1, "25", &["java-runtime-epsilon"]),
    (Serves::From1_20_5To1_21_11, "21", &["java-runtime-delta"]),
    (
        Serves::From1_18To1_20_4,
        "17",
        &[
            "java-runtime-gamma",
            "java-runtime-beta",
            "java-runtime-gamma-snapshot",
        ],
    ),
    (Serves::Only1_17, "16", &["java-runtime-alpha"]),
    (Serves::UpTo1_16_5, "8", &["jre-legacy"]),
];

/// The version that a player knows, from the name of a build: "25.0.5" from "25.0.5.1-1", and "8u51"
/// from "8u51-cacert462b08".
pub(crate) fn shown(build: &str) -> String {
    let version = build.split('-').next().unwrap_or(build);
    let parts: Vec<&str> = version.split('.').take(3).collect();
    parts.join(".")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    etag: Option<String>,
    /// When Mojang last said that this is the list, in seconds since 1970.
    updated: i64,
    runtimes: Vec<Published>,
}

impl Document for Kept {
    const SCHEMA: u32 = 1;
}

impl Kept {
    /// The runtime for this computer, or one for another that runs here as well.
    fn of(&self, component: &str, computer: &Computer) -> Option<&Published> {
        platforms(computer).iter().find_map(|platform| {
            let mut runtimes = self.runtimes.iter();
            runtimes.find(|one| one.component == component && one.platform == *platform)
        })
    }
}

impl Listing for Kept {
    const NAME: &str = "the list of Java runtimes";

    fn address(services: &Services) -> &str {
        &services.java
    }

    fn read(body: &[u8], etag: Option<String>, services: &Services, out: &Outlet) -> Result<Self> {
        let platforms: BTreeMap<String, BTreeMap<String, Vec<Value>>> =
            serde_json::from_slice(body).map_err(|error| unreadable(Self::NAME, error))?;
        let mut runtimes = Vec::new();
        for (platform, components) in platforms {
            for (component, builds) in components {
                // There is one build or none.
                let Some(build) = builds.into_iter().next() else {
                    continue;
                };
                match published(&component, &platform, build, &services.hosts) {
                    Ok(runtime) => runtimes.push(runtime),
                    // The player still has the others.
                    Err(fault) => {
                        let (component, platform) = (cut(&component), cut(&platform));
                        let line = format!("{}: {component} for {platform}: {fault}", Self::NAME);
                        out.log(LogLevel::Warning, line);
                    }
                }
            }
        }
        if runtimes.is_empty() {
            return Err(<Self as Listing>::unreadable("it has no runtime"));
        }
        Ok(Self {
            etag,
            updated: now(),
            runtimes,
        })
    }

    fn unreadable(reason: &str) -> Error {
        unreadable(Self::NAME, reason)
    }

    fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    fn confirmed(self) -> Self {
        Self {
            updated: now(),
            ..self
        }
    }
}

/// One build in Mojang's answer. What it has beside the parts named here is left aside.
#[derive(Deserialize)]
struct Build {
    manifest: Manifest,
    version: Version,
}

#[derive(Deserialize)]
struct Manifest {
    url: String,
    sha1: String,
    size: u64,
}

#[derive(Deserialize)]
struct Version {
    name: String,
}

fn published(
    component: &str,
    platform: &str,
    build: Value,
    hosts: &[String],
) -> std::result::Result<Published, String> {
    let Build { manifest, version } =
        serde_json::from_value(build).map_err(|error| error.to_string())?;
    let published = Published {
        component: component.to_owned(),
        platform: platform.to_owned(),
        version: version.name,
        url: manifest.url,
        sha1: manifest.sha1,
        size: manifest.size,
    };
    published.checked(hosts)
}

/// What Mojang calls a kind of computer, the best fit first. Mojang has the older runtimes for few of
/// them: a computer with an ARM processor runs those that are made for the usual one.
pub(crate) fn platforms(computer: &Computer) -> &'static [&'static str] {
    match (computer.os, computer.arch) {
        (Os::Windows, Arch::X64) => &["windows-x64"],
        (Os::Windows, Arch::X86) => &["windows-x86"],
        (Os::Windows, Arch::Arm64) => &["windows-arm64", "windows-x64"],
        (Os::MacOs, Arch::Arm64) => &["mac-os-arm64", "mac-os"],
        (Os::MacOs, _) => &["mac-os"],
        (Os::Linux, Arch::X64) => &["linux"],
        (Os::Linux, Arch::X86) => &["linux-i386"],
        (Os::Linux, Arch::Arm64) => &[],
    }
}

/// The runtime that Mojang has for this computer now. Without an answer of Mojang it is the one that the
/// list from before names.
pub(crate) async fn find(
    component: &str,
    computer: &Computer,
    from: &Sources<'_>,
) -> Result<Published> {
    let file = from.root.join(FILE);
    let mut kept: Option<Kept> = list::in_the_cache(&file, from.out).await;
    let is_right = |one: &Published| one.clone().checked(&from.services.hosts).is_ok();
    if kept
        .as_ref()
        .is_some_and(|kept| !kept.runtimes.iter().all(is_right))
    {
        let line = format!("{}: the one in the cache was changed", Kept::NAME);
        from.out.log(LogLevel::Warning, line);
        kept = None;
    }
    if let Some(kept) = &kept
        // A list from the future was kept while the clock was wrong.
        && (0..FRESH).contains(&(now() - kept.updated))
        && let Some(found) = kept.of(component, computer)
    {
        return Ok(found.clone());
    }
    let (list, problem) = list::asked(from.services, from.net, &file, kept, from.out).await?;
    let found = list.of(component, computer).cloned();
    found.ok_or_else(|| problem.unwrap_or_else(|| none(component, computer)))
}

/// The builds that the list in the cache has for this computer, by the names of the runtimes. Mojang is
/// not asked. It blocks.
pub(crate) fn known(root: &Path, computer: &Computer) -> BTreeMap<String, String> {
    let Ok(Some(kept)) = store::read::<Kept>(&root.join(FILE)) else {
        return BTreeMap::new();
    };
    if !kept.runtimes.iter().all(Published::has_safe_names) {
        return BTreeMap::new();
    }
    let names = kept.runtimes.iter().map(|one| &one.component);
    let found = names.filter_map(|name| kept.of(name, computer));
    let found = found.map(|one| (one.component.clone(), one.version.clone()));
    found.collect()
}

/// What Mojang sent about Java makes no sense.
pub(crate) fn unreadable(what: &str, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::WrongContent,
        say("java.unreadable"),
        format!("{what}: {reason}"),
    )
}

fn none(component: &str, computer: &Computer) -> Error {
    let Computer { os, arch, .. } = computer;
    Error::new(
        ErrorCode::Unavailable,
        say("java.none"),
        format!("Mojang has no {component} for {os:?} on {arch:?}"),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use mc_launcher_test_server::{Answer, Server};
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::event::Event;
    use crate::net::{Net, Settings};

    const EPSILON: &str = "java-runtime-epsilon";

    /// A server in place of Mojang, and a data folder.
    struct Trial {
        server: Server,
        folder: TempDir,
        services: Services,
        net: Net,
        out: Outlet,
        logged: std::sync::Arc<Mutex<Vec<String>>>,
    }

    impl Trial {
        fn new() -> Self {
            let server = Server::start();
            let settings = Settings {
                tries: 1,
                http_to_this_computer: true,
                ..Settings::default()
            };
            let folder = tempfile::tempdir().unwrap();
            std::fs::create_dir(folder.path().join("cache")).unwrap();
            let logged = std::sync::Arc::new(Mutex::new(Vec::new()));
            let log = std::sync::Arc::clone(&logged);
            Self {
                services: Services {
                    java: server.url("/java"),
                    ..Services::default()
                },
                net: Net::new(folder.path().join("cache/downloads"), settings, |_, _| {}).unwrap(),
                out: Outlet::to(move |event| {
                    if let Event::Log(line) = event {
                        log.lock().unwrap().push(line.text);
                    }
                }),
                folder,
                server,
                logged,
            }
        }

        fn mojang_says(&self, list: &Value) {
            let answer = Answer::status(200)
                .header("ETag", "one")
                .body(list.to_string());
            self.server.serve("/java", [answer]);
        }

        async fn find(&self, component: &str, computer: &Computer) -> Result<Published> {
            let from = Sources {
                services: &self.services,
                net: &self.net,
                root: self.folder.path(),
                out: &self.out,
            };
            find(component, computer, &from).await
        }

        fn file(&self) -> std::path::PathBuf {
            self.folder.path().join(FILE)
        }

        /// The list was last confirmed so many seconds ago.
        fn was_updated(&self, ago: i64) {
            let mut kept: Kept = store::read(&self.file()).unwrap().unwrap();
            kept.updated = now() - ago;
            store::write(&self.file(), &kept).unwrap();
        }

        fn asked(&self) -> usize {
            self.server.requests_for("/java").len()
        }
    }

    fn on(os: Os, arch: Arch) -> Computer {
        Computer {
            os,
            arch,
            os_version: "10.0".to_owned(),
        }
    }

    fn windows() -> Computer {
        on(Os::Windows, Arch::X64)
    }

    fn build(version: &str) -> Value {
        json!([{
            "availability": { "group": 1741, "progress": 100 },
            "manifest": {
                "sha1": "24DA0F69072F1C2A97918923D89E78FF75E0D6D6",
                "size": 152_710,
                "url": format!("https://piston-meta.mojang.com/v1/packages/{version}/manifest.json"),
            },
            "version": { "name": version, "released": "2026-11-30T11:53:57+00:00" },
        }])
    }

    /// The runtimes that Mojang had on 27 Dec 2026, as far as a computer of today can run them.
    fn mojangs_list() -> Value {
        json!({
            "gamecore": { EPSILON: [] },
            "windows-x64": {
                "java-runtime-alpha": build("16.0.1.9.1"),
                "java-runtime-beta": build("17.0.21.1-1"),
                "java-runtime-gamma": build("17.0.21.1-1"),
                "java-runtime-delta": build("21.0.13.1-1"),
                EPSILON: build("25.0.5.1-1"),
                "jre-legacy": build("8u51-cacert462b08"),
            },
            "windows-arm64": { EPSILON: build("25.0.5.1-1"), "jre-legacy": [] },
            "mac-os": { "jre-legacy": build("8u74-cacert462b08") },
            "mac-os-arm64": { EPSILON: build("25.0.5.1-1"), "jre-legacy": [] },
            "linux": { EPSILON: build("25.0.5.1-1") },
        })
    }

    #[tokio::test]
    async fn each_generation_of_the_game_gets_its_java() {
        let trial = Trial::new();
        trial.mojang_says(&mojangs_list());
        // The names are those of Mojang's descriptions: the first and the last release of each.
        for (versions, component, expected) in [
            (["26.1", "26.4.1"], EPSILON, "25.0.5"),
            (["1.20.5", "1.21.11"], "java-runtime-delta", "21.0.13"),
            (["1.19", "1.20.4"], "java-runtime-gamma", "17.0.21"),
            (["1.18", "1.18.2"], "java-runtime-beta", "17.0.21"),
            (["1.17", "1.17.1"], "java-runtime-alpha", "16.0.1"),
            (["1.0", "1.16.5"], "jre-legacy", "8u51"),
        ] {
            let found = trial.find(component, &windows()).await.unwrap();

            assert_eq!(shown(&found.version), expected, "{versions:?}");
            assert_eq!(found.platform, "windows-x64", "{versions:?}");
        }
        assert_eq!(trial.asked(), 1);
    }

    #[test]
    fn every_kind_of_computer_has_the_name_that_mojang_gives_it() {
        // As Mojang's list had them on 27 Dec 2026.
        for (os, arch, names) in [
            (Os::Windows, Arch::X64, &["windows-x64"][..]),
            (Os::Windows, Arch::X86, &["windows-x86"]),
            (Os::Windows, Arch::Arm64, &["windows-arm64", "windows-x64"]),
            (Os::MacOs, Arch::X64, &["mac-os"]),
            (Os::MacOs, Arch::Arm64, &["mac-os-arm64", "mac-os"]),
            (Os::Linux, Arch::X64, &["linux"]),
            (Os::Linux, Arch::X86, &["linux-i386"]),
            // Mojang has none, and Linux does not run the usual one there.
            (Os::Linux, Arch::Arm64, &[]),
        ] {
            assert_eq!(platforms(&on(os, arch)), names, "{os:?} {arch:?}");
        }
    }

    #[tokio::test]
    async fn each_computer_gets_the_java_that_runs_on_it() {
        let trial = Trial::new();
        trial.mojang_says(&mojangs_list());
        for (component, computer, expected) in [
            (EPSILON, on(Os::Windows, Arch::Arm64), "windows-arm64"),
            // Mojang has none of its own for these, and they run the usual one.
            ("jre-legacy", on(Os::Windows, Arch::Arm64), "windows-x64"),
            ("jre-legacy", on(Os::MacOs, Arch::Arm64), "mac-os"),
            (EPSILON, on(Os::MacOs, Arch::Arm64), "mac-os-arm64"),
            (EPSILON, on(Os::Linux, Arch::X64), "linux"),
        ] {
            let found = trial.find(component, &computer).await.unwrap();

            assert_eq!(found.platform, expected, "{component} on {computer:?}");
        }
        for (component, computer) in [
            (EPSILON, on(Os::Linux, Arch::Arm64)),
            (EPSILON, on(Os::Windows, Arch::X86)),
            ("java-runtime-omega", windows()),
        ] {
            let error = trial.find(component, &computer).await.unwrap_err();

            assert_eq!(error.code, ErrorCode::Unavailable);
            assert_eq!(
                error.message,
                "Mojang has no Java for this computer that this version of the game runs on."
            );
            assert!(error.detail.contains(component), "{error}");
        }
    }

    #[tokio::test]
    async fn mojang_is_asked_again_after_a_day() {
        let trial = Trial::new();
        trial.mojang_says(&json!({ "windows-x64": { EPSILON: build("25.0.5.1-1") } }));
        trial.find(EPSILON, &windows()).await.unwrap();
        trial.mojang_says(&json!({ "windows-x64": { EPSILON: build("25.0.6.1-1") } }));

        for (ago, expected, asked) in [
            (FRESH - 60, "25.0.5.1-1", 1),
            (FRESH, "25.0.6.1-1", 2),
            // The clock was ahead when the list was kept.
            (-60, "25.0.6.1-1", 3),
        ] {
            trial.was_updated(ago);
            let found = trial.find(EPSILON, &windows()).await.unwrap();

            assert_eq!(found.version, expected, "{ago}");
            assert_eq!(trial.asked(), asked, "{ago}");
        }
    }

    #[tokio::test]
    async fn a_runtime_that_a_fresh_list_does_not_have_is_asked_for() {
        let trial = Trial::new();
        trial.mojang_says(&json!({ "windows-x64": { "jre-legacy": build("8u51") } }));
        trial.find("jre-legacy", &windows()).await.unwrap();
        trial.mojang_says(&mojangs_list());

        let found = trial.find(EPSILON, &windows()).await.unwrap();

        assert_eq!(found.version, "25.0.5.1-1");
        assert_eq!(trial.asked(), 2);
    }

    #[tokio::test]
    async fn a_list_that_has_not_changed_is_good_for_another_day() {
        let trial = Trial::new();
        trial.mojang_says(&mojangs_list());
        trial.find(EPSILON, &windows()).await.unwrap();
        trial.was_updated(FRESH);
        trial.server.serve("/java", [Answer::status(304)]);

        trial.find(EPSILON, &windows()).await.unwrap();
        trial.find(EPSILON, &windows()).await.unwrap();

        assert_eq!(trial.asked(), 2);
        let asked = trial.server.requests_for("/java");
        assert_eq!(asked[1].header("if-none-match"), Some("one"));
    }

    #[tokio::test]
    async fn without_an_answer_the_list_of_before_is_used() {
        let trial = Trial::new();
        trial.server.serve("/java", [Answer::status(503)]);
        let services = &trial.services;
        assert!(services.patience < services.patience_without_a_list);
        trial.mojang_says(&json!({ "windows-x64": { EPSILON: build("25.0.5.1-1") } }));
        trial.find(EPSILON, &windows()).await.unwrap();
        trial.was_updated(FRESH);
        trial.server.serve("/java", [Answer::status(404)]);

        let found = trial.find(EPSILON, &windows()).await.unwrap();
        assert_eq!(found.version, "25.0.5.1-1");

        // The list of before does not have it, and may be too old for it.
        let error = trial.find("jre-legacy", &windows()).await.unwrap_err();
        assert!(error.detail.contains("404"), "{error}");
        let logged = trial.logged.lock().unwrap();
        assert!(logged[0].starts_with("the list of Java runtimes: "));
    }

    #[tokio::test]
    async fn a_runtime_that_cannot_be_used_is_left_out() {
        let trial = Trial::new();
        let broken = |change: fn(&mut Value)| {
            let mut build = build("25.0.5.1-1");
            change(&mut build[0]);
            build
        };
        let list = json!({
            "windows-x64": {
                EPSILON: build("25.0.5.1-1"),
                "a": broken(|build| build["version"]["name"] = json!("../evil")),
                "b": broken(|build| build["manifest"]["sha1"] = json!("24da")),
                "c": broken(|build| build["manifest"]["url"] = json!("https://example.org/b.json")),
                "d": broken(|build| build["manifest"]["size"] = json!(LARGEST + 1)),
                "e": broken(|build| build["manifest"] = json!("none")),
                "../f": build("25.0.5.1-1"),
            },
            "../windows-x64": { "g": build("25.0.5.1-1") },
        });
        trial.mojang_says(&list);

        let found = trial.find(EPSILON, &windows()).await.unwrap();

        assert_eq!(found.sha1, "24da0f69072f1c2a97918923d89e78ff75e0d6d6");
        let kept: Kept = store::read(&trial.file()).unwrap().unwrap();
        assert_eq!(kept.runtimes, [found]);
        let logged = trial.logged.lock().unwrap();
        assert_eq!(logged.len(), 7, "{logged:?}");
    }

    #[tokio::test]
    async fn a_list_that_was_changed_in_the_cache_counts_as_missing() {
        type Change = fn(&mut Published);
        let changes: [(Change, bool); 6] = [
            (|one| one.component = "../evil".to_owned(), false),
            (|one| one.platform = "a/b".to_owned(), false),
            (|one| one.version = "..".to_owned(), false),
            // The Settings screen shows the names alone.
            (
                |one| one.url = "https://example.org/a.json".to_owned(),
                true,
            ),
            (|one| one.sha1 = "24da".to_owned(), true),
            (|one| one.size = LARGEST + 1, true),
        ];
        for (at, (change, is_shown)) in changes.into_iter().enumerate() {
            let trial = Trial::new();
            trial.mojang_says(&mojangs_list());
            let good = trial.find(EPSILON, &windows()).await.unwrap();
            let mut kept: Kept = store::read(&trial.file()).unwrap().unwrap();
            change(&mut kept.runtimes[0]);
            store::write(&trial.file(), &kept).unwrap();

            let shown = known(trial.folder.path(), &windows());
            assert_eq!(shown.contains_key(EPSILON), is_shown, "{at}");
            assert_eq!(trial.find(EPSILON, &windows()).await.unwrap(), good);

            // Mojang was asked for all of it.
            let asked = trial.server.requests_for("/java");
            assert_eq!(asked.len(), 2, "{at}");
            assert_eq!(asked[1].header("if-none-match"), None, "{at}");
            assert_eq!(trial.logged.lock().unwrap().len(), 1, "{at}");
        }
    }

    #[tokio::test]
    async fn a_list_that_makes_no_sense_is_not_kept() {
        for list in [
            json!([]),
            json!({}),
            json!({ "windows-x64": { EPSILON: [] } }),
        ] {
            let trial = Trial::new();
            trial.mojang_says(&list);

            let error = trial.find(EPSILON, &windows()).await.unwrap_err();

            assert_eq!(error.code, ErrorCode::WrongContent, "{list}");
            assert!(!trial.file().exists());
        }
    }

    #[test]
    fn a_build_has_the_version_that_players_know() {
        for (build, expected) in [
            ("25.0.5.1-1", "25.0.5"),
            ("16.0.1.9.1", "16.0.1"),
            ("16.0.1.9.1_3", "16.0.1"),
            ("8u51-cacert462b08", "8u51"),
            ("8u202", "8u202"),
            ("27", "27"),
        ] {
            assert_eq!(shown(build), expected);
        }
    }
}
