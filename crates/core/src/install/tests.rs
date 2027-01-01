//! Installs against a server on this computer that stands in for Mojang.

use std::collections::BTreeMap;
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver};
use std::thread::sleep;
use std::time::{Duration, Instant};

use mc_launcher_test_server::{Answer, STAND_IN_JAVA, Server};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use tempfile::TempDir;

use super::*;
use crate::busy::InstanceWork;
use crate::error::Error;
use crate::event::{Event, LogLine};
use crate::instance::{Game, NewInstance};
use crate::launch::{Launch, WindowForAGame};
use crate::loader::{Loader, LoaderKind};
use crate::meta::{Kind, description};
use crate::store::DataFolder;
use crate::task::{Task, TaskState};
use crate::{Core, Outside};

/// Far longer than anything here takes, and short enough for a test that hangs to fail.
const TOO_LONG: Duration = Duration::from_secs(30);

/// What the player calls the instance.
pub(crate) const NAME: &str = "Snapshot testing";

pub(crate) const CLIENT: &[u8] = b"the game itself";
pub(crate) const ASM: &[u8] = b"a library";
const BRIGADIER: &[u8] = b"another library";
const LWJGL: &[u8] = b"an archive with native code";

pub(crate) const SOUND: &[u8] = b"a sound";
pub(crate) const LANGUAGE: &[u8] = b"a language";

pub(crate) const ASM_PATH: &str = "org/ow2/asm/asm/9.6/asm-9.6.jar";
const BRIGADIER_PATH: &str = "com/mojang/brigadier/1.1.8/brigadier-1.1.8.jar";
const LWJGL_PATH: &str = "org/lwjgl/lwjgl/3.2.2/lwjgl-3.2.2-natives.jar";

/// What Fabric adds to the game.
pub(crate) const LOADER: &str = "0.20.1";
pub(crate) const LOADER_PATH: &str = "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar";
pub(crate) const THE_LOADER: &[u8] = b"the loader";
const FABRICS_LIBRARY_PATH: &str = "net/fabricmc/tiny-remapper/1/tiny-remapper-1.jar";
const FABRICS_LIBRARY: &[u8] = b"a library of the loader";

/// The Java that a version names when its description names none.
pub(crate) const OLD_JAVA: &str = "jre-legacy";
pub(crate) const OLD_BUILD: &str = "8u51-cacert462b08";

/// A build whose program does not start.
pub(crate) const BROKEN_BUILD: &str = "8u51-broken";

/// A Java that starts and gives up.
pub(crate) const LOST_BUILD: &str = "8u51-lost";

/// Where the server has the file that belongs at a path of the libraries.
fn at(path: &str) -> String {
    format!("/libraries/{path}")
}

pub(crate) fn sha1_of(content: &[u8]) -> String {
    let digits = Sha1::digest(content);
    digits.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The assets of the small version: a sound under two names, and a language.
pub(crate) fn index() -> Value {
    let object = |content: &[u8]| json!({ "hash": sha1_of(content), "size": content.len() });
    json!({ "objects": {
        "sounds/wood click.ogg": object(SOUND),
        "sounds/step/wood.ogg": object(SOUND),
        "lang/de_DE.lang": object(LANGUAGE),
    } })
}

/// Where the store and the server have an asset, below their folders.
pub(crate) fn object(content: &[u8]) -> String {
    let hash = sha1_of(content);
    format!("{}/{hash}", &hash[..2])
}

/// The files of a build of Java, with what is in them.
pub(crate) fn java_files(version: &str) -> Vec<(String, Vec<u8>)> {
    let program = java::program(java::platforms(&Computer::this())[0]);
    // What stands behind a program does not keep it from running.
    let starts = if version == BROKEN_BUILD {
        b""
    } else {
        STAND_IN_JAVA
    };
    let content = [starts, format!("the program of {version}").as_bytes()].concat();
    vec![
        (program.to_owned(), content),
        (
            "lib/splash@2x.gif".to_owned(),
            format!("a picture of {version}").into_bytes(),
        ),
    ]
}

pub(crate) struct Bench {
    pub server: Server,
    /// It goes before the folder, into which it could write otherwise.
    pub core: Core,
    pub folder: TempDir,
    tasks: Mutex<Receiver<Task>>,
    launches: Mutex<Receiver<Launch>>,
    windows: Mutex<Receiver<WindowForAGame>>,
    logged: Mutex<Receiver<LogLine>>,
}

impl Bench {
    pub fn new() -> Self {
        let server = Server::start();
        let folder = tempfile::tempdir().unwrap();
        let mut outside = Outside {
            // Of these a game gets 3 GB while nobody has set any memory.
            memory_mb: 12_200,
            ..Outside::default()
        };
        outside.net.first_pause = Duration::from_millis(1);
        outside.net.tries = 2;
        outside.net.http_to_this_computer = true;
        // Nobody outside is asked, whatever a test does.
        outside.sign_in.token = server.url("/token");
        outside.meta.versions = server.url("/versions");
        outside.meta.assets = server.url("/assets");
        outside.meta.java = server.url("/v/java");
        outside.meta.fabric = server.url("/v/fabric");
        outside.meta.hosts.push("127.0.0.1".to_owned());
        outside.recycle = Box::new(|folder| fs::remove_dir_all(folder));
        let (told, tasks) = mpsc::channel();
        let (said, logged) = mpsc::channel();
        let (got_on, launches) = mpsc::channel();
        let (makes_way, windows) = mpsc::channel();
        let data = DataFolder::open(folder.path().join("data")).unwrap();
        let core = Core::with_outside(data, outside, move |event| {
            let _ = match event {
                Event::Task(task) => told.send(task).is_ok(),
                Event::Launch(launch) => got_on.send(launch).is_ok(),
                Event::Window(window) => makes_way.send(window).is_ok(),
                Event::Log(line) => said.send(line).is_ok(),
                _ => true,
            };
        });
        Self {
            server,
            folder,
            core,
            tasks: Mutex::new(tasks),
            launches: Mutex::new(launches),
            windows: Mutex::new(windows),
            logged: Mutex::new(logged),
        }
    }

    /// A file as a description names it.
    pub fn file(&self, at: &str, content: &[u8]) -> Value {
        json!({ "url": self.server.url(at), "sha1": sha1_of(content), "size": content.len() })
    }

    fn library(&self, path: &str, content: &[u8]) -> Value {
        let mut file = self.file(&at(path), content);
        file["path"] = json!(path);
        file
    }

    /// A small version of the game: two libraries, one that only another system needs, and native code.
    pub fn game(&self, id: &str) -> Value {
        let index = index().to_string();
        let mut asset_index = self.file("/index.json", index.as_bytes());
        asset_index["id"] = json!("5");
        let other = if cfg!(windows) { "linux" } else { "windows" };
        json!({
            "id": id,
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "assetIndex": asset_index,
            "downloads": { "client": self.file("/client.jar", CLIENT) },
            "libraries": [
                { "name": "org.ow2.asm:asm:9.6",
                    "downloads": { "artifact": self.library(ASM_PATH, ASM) } },
                { "name": "com.mojang:brigadier:1.1.8",
                    "downloads": { "artifact": self.library(BRIGADIER_PATH, BRIGADIER) } },
                { "name": "org.example:elsewhere:1",
                    "rules": [{ "action": "allow", "os": { "name": other } }],
                    "downloads": { "artifact": self.library("org/example/elsewhere.jar", b"no") } },
                { "name": "org.lwjgl:lwjgl:3.2.2",
                    "natives": { "windows": "natives", "linux": "natives", "osx": "natives" },
                    "downloads": { "classifiers": { "natives": self.library(LWJGL_PATH, LWJGL) } } },
            ],
            "minecraftArguments": "--username ${auth_player_name}",
        })
    }

    /// The server lists these versions and has their descriptions.
    pub fn mojang_describes(&self, versions: &[Value]) {
        let listed: Vec<Value> = versions
            .iter()
            .map(|version| {
                let (id, content) = (version["id"].as_str().unwrap(), version.to_string());
                let path = format!("/v/{id}.json");
                let answer = Answer::status(200).body(content.as_bytes());
                self.server.serve(&path, [answer]);
                json!({ "id": id, "type": "release", "url": self.server.url(&path),
                    "sha1": sha1_of(content.as_bytes()),
                    "releaseTime": "2023-06-12T13:25:51+00:00" })
            })
            .collect();
        let latest = &listed[0]["id"];
        let list = json!({ "latest": { "release": latest }, "versions": listed });
        let list = Answer::status(200).body(list.to_string());
        self.server.serve("/versions", [list]);
    }

    /// Mojang has these builds of Java for this computer: the name of each runtime and its version.
    pub fn mojang_has_java(&self, builds: &[(&str, &str)]) {
        let platform = java::platforms(&Computer::this())[0];
        let mut components = serde_json::Map::new();
        for (component, version) in builds {
            let content = java_files(version);
            let mut files = serde_json::Map::new();
            for (path, content) in &content {
                // Mojang leaves the sign out of the address.
                let at = format!("/java/{version}/{}", path.replace('@', ""));
                self.server.serve(&at, [Answer::file(content.as_slice())]);
                let file = self.file(&at, content);
                let is_program = path.starts_with("bin/");
                files.insert(
                    path.clone(),
                    json!({ "type": "file", "executable": is_program,
                    "downloads": { "raw": file, "lzma": self.file("/packed", b"packed") } }),
                );
            }
            files.insert("legal/empty".to_owned(), json!({ "type": "directory" }));
            let list = json!({ "files": files }).to_string();
            let at = format!("/java/{version}.json");
            self.server.serve(&at, [Answer::file(list.as_bytes())]);
            let build = json!({ "availability": { "group": 1, "progress": 100 },
                "manifest": self.file(&at, list.as_bytes()),
                "version": { "name": version, "released": "2026-11-30T12:10:47+00:00" } });
            components.insert((*component).to_owned(), json!([build]));
        }
        components.insert("not-for-this-computer".to_owned(), json!([]));
        let list = json!({ platform: components }).to_string();
        let list = Answer::status(200).body(list);
        self.server.serve("/v/java", [list]);
    }

    /// The folder of one build in the store.
    pub fn java_home(&self, component: &str, version: &str) -> PathBuf {
        let platform = java::platforms(&Computer::this())[0];
        self.in_the_store(&format!("java/{component}/{platform}/{version}"))
    }

    pub fn mojang_has_the_files(&self) {
        self.mojang_has_java(&[(OLD_JAVA, OLD_BUILD)]);
        let index = index().to_string();
        self.server.serve("/index.json", [Answer::file(index)]);
        for content in [SOUND, LANGUAGE] {
            let path = format!("/assets/{}", object(content));
            self.server.serve(&path, [Answer::file(content)]);
        }
        self.server.serve("/client.jar", [Answer::file(CLIENT)]);
        for (path, content) in [
            (ASM_PATH, ASM),
            (BRIGADIER_PATH, BRIGADIER),
            (LWJGL_PATH, LWJGL),
        ] {
            self.server.serve(&at(path), [Answer::file(content)]);
        }
    }

    /// Mojang has one version that can start, because its native code is an archive, and there is an
    /// instance `first` of it whose game is not here yet. The version is so old that it looks for its
    /// assets in its own folder. Of the other version, 1.5.1, there is no instance yet.
    pub fn with_an_instance() -> Self {
        let bench = Self::new();
        let mut game = bench.game("1.5.2");
        let line = "${auth_player_name} ${auth_session} --gameDir ${game_directory} \
                    --assetsDir ${game_assets} ${later}";
        game["minecraftArguments"] = json!(line);
        let mut index = index();
        index["map_to_resources"] = json!(true);
        let index = index.to_string();
        let mut file = bench.file("/index.json", index.as_bytes());
        file["id"] = json!("pre-1.6");
        game["assetIndex"] = file;
        let native = archive("lwjgl.dll", b"native code");
        let library = &mut game["libraries"][3]["downloads"]["classifiers"]["natives"];
        *library = bench.library(LWJGL_PATH, &native);
        bench.mojang_has_the_files();
        bench.server.serve("/index.json", [Answer::file(index)]);
        bench.server.serve(&at(LWJGL_PATH), [Answer::file(native)]);
        let mut other = game.clone();
        other["id"] = json!("1.5.1");
        bench.mojang_describes(&[game, other]);
        let content = json!({ "schema": 1, "name": "First",
            "game": { "version": "1.5.2", "type": "release" } });
        fs::create_dir_all(bench.first()).unwrap();
        fs::write(bench.first().join("instance.json"), content.to_string()).unwrap();
        bench
    }

    /// The folder of the instance `first`.
    pub fn first(&self) -> PathBuf {
        let folder = self.folder.path().join("data/instances/first");
        folder.components().collect()
    }

    /// Fabric has a loader for a version of the game, with a library of its own, and says how to check that
    /// library alone.
    pub fn fabric_supports(&self, game: &str) {
        let maven = self.server.url("/maven/");
        let mut library = self.file("", FABRICS_LIBRARY);
        library["name"] = json!("net.fabricmc:tiny-remapper:1");
        library["url"] = json!(maven);
        let profile = json!({
            "id": format!("fabric-loader-{LOADER}-{game}"),
            "inheritsFrom": game,
            "type": "release",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries": [library,
                { "name": format!("net.fabricmc:fabric-loader:{LOADER}"), "url": maven }],
        });
        let answer = Answer::status(200).body(profile.to_string());
        let path = format!("/v/fabric/loader/{game}/{LOADER}/profile/json");
        self.server.serve(&path, [answer]);
        for (path, content) in [
            (FABRICS_LIBRARY_PATH, FABRICS_LIBRARY),
            (LOADER_PATH, THE_LOADER),
        ] {
            let path = format!("/maven/{path}");
            self.server.serve(&path, [Answer::file(content)]);
        }
        let hash = Answer::status(200).body(sha1_of(THE_LOADER));
        let path = format!("/maven/{LOADER_PATH}.sha1");
        self.server.serve(&path, [hash]);
    }

    /// Mojang has one version with all its files.
    pub fn with_a_version() -> Self {
        let bench = Self::new();
        bench.mojang_describes(&[bench.game("1.18.2")]);
        bench.mojang_has_the_files();
        bench
    }

    pub fn until(&self, what: &str, is_true: impl Fn(&Task) -> bool) -> Task {
        let tasks = self.tasks.lock().unwrap();
        loop {
            match tasks.recv_timeout(TOO_LONG) {
                Ok(task) if is_true(&task) => return task,
                Ok(_) => {}
                Err(_) => panic!("waited too long for: {what}"),
            }
        }
    }

    pub fn ended(&self, id: u32) -> Task {
        self.until("the end of the task", |task| {
            task.id == id && task.ended.is_some()
        })
    }

    pub fn install(&self, id: &str) -> Task {
        let id = self.core.install_version(id, NAME).unwrap();
        self.ended(id)
    }

    pub fn in_the_store(&self, path: &str) -> PathBuf {
        self.folder.path().join("data/shared").join(path)
    }

    /// Every file of the store with its content, but for the descriptions.
    fn store(&self) -> BTreeMap<String, Vec<u8>> {
        let shared = self.in_the_store("");
        let mut files = files_below(&shared);
        files.retain(|name, _| is_of_the_game(name));
        files
    }

    /// Waits until the store has this many files, not counting descriptions and indexes.
    /// It looks at their names only: a file that is just coming into its place cannot always be read.
    fn until_the_store_has(&self, files: usize) {
        let began = Instant::now();
        loop {
            let mut names = names_below(&self.in_the_store(""));
            names.retain(|name| is_of_the_game(name));
            if names.len() == files {
                return;
            }
            assert!(began.elapsed() < TOO_LONG, "{files} files: {names:?}");
            sleep(Duration::from_millis(5));
        }
    }

    /// How often the server was asked for something that is no list, no description and no Java.
    pub fn files_asked_for(&self) -> Vec<String> {
        let requests = self.server.requests().into_iter();
        let mut paths: Vec<String> = requests
            .map(|request| request.path)
            .filter(|path| !path.starts_with("/v") && !path.starts_with("/java/"))
            .collect();
        paths.sort();
        paths
    }

    /// How the launches got on, since this was asked last.
    pub fn launches(&self) -> Vec<Launch> {
        self.launches.lock().unwrap().try_iter().collect()
    }

    /// What the window was told to do for each game that has started, since this was asked last.
    pub fn windows(&self) -> Vec<WindowForAGame> {
        self.windows.lock().unwrap().try_iter().collect()
    }

    pub fn log(&self) -> Vec<String> {
        let logged = self.logged.lock().unwrap();
        logged.try_iter().map(|line| line.text).collect()
    }
}

/// Whether a file of the store is a part of the game and no description or list. The Java has tests of
/// its own.
fn is_of_the_game(name: &str) -> bool {
    !name.ends_with(".json") && !name.starts_with("java/")
}

/// How large the Java of the old versions is.
fn java_size() -> usize {
    let files = java_files(OLD_BUILD);
    files.iter().map(|(_, content)| content.len()).sum()
}

/// The files in a folder and in the folders below it, by their paths from there. The mark that says that a data
/// folder is in use is not among them, because nobody else can read it.
pub(crate) fn files_below(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let names = names_below(folder).into_iter();
    names
        .filter(|name| !name.ends_with("launcher.lock"))
        .map(|name| {
            let content = fs::read(folder.join(&name)).unwrap();
            (name, content)
        })
        .collect()
}

fn names_below(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_string_lossy();
                found.push(name.replace('\\', "/"));
            }
        }
    }
    found
}

fn whole_store(client: &str) -> BTreeMap<String, Vec<u8>> {
    let library = |path: &str| format!("libraries/{path}");
    BTreeMap::from([
        (client.to_owned(), CLIENT.to_owned()),
        (library(ASM_PATH), ASM.to_owned()),
        (library(BRIGADIER_PATH), BRIGADIER.to_owned()),
        (library(LWJGL_PATH), LWJGL.to_owned()),
        (
            format!("assets/objects/{}", object(SOUND)),
            SOUND.to_owned(),
        ),
        (
            format!("assets/objects/{}", object(LANGUAGE)),
            LANGUAGE.to_owned(),
        ),
    ])
}

pub(crate) fn failure(task: &Task) -> &Error {
    match &task.state {
        TaskState::Failed(error) => error,
        other => panic!("it should have failed: {other:?}"),
    }
}

#[test]
fn a_version_is_fetched_into_the_store_as_a_task() {
    let bench = Bench::with_a_version();

    let ended = bench.install("1.18.2");

    assert_eq!(ended.state, TaskState::Finished);
    assert_eq!(ended.title, "Snapshot testing: getting the game");
    assert_eq!(ended.stage, "Downloaded and checked");
    let libraries = ASM.len() + BRIGADIER.len() + LWJGL.len();
    let assets = SOUND.len() + LANGUAGE.len();
    let bytes = (CLIENT.len() + libraries + assets + java_size()) as u64;
    assert_eq!(
        (ended.done_bytes, ended.total_bytes),
        (Some(bytes), Some(bytes))
    );
    // The library of the other system is not among them.
    assert_eq!(bench.store(), whole_store("versions/1.18.2/1.18.2.jar"));
}

#[test]
fn a_new_instance_gets_its_game_and_nothing_else_is_written() {
    let bench = Bench::with_a_version();
    let make = |name: &str| {
        let game = Game {
            version: "1.18.2".to_owned(),
            kind: Kind::Release,
        };
        let wanted = NewInstance {
            name: name.to_owned(),
            game,
            loader: None,
            folder: None,
            memory_mb: None,
        };
        let made = bench.core.create_instance(wanted).unwrap();
        let task = bench.core.tasks().list().last().unwrap().id;
        (made, bench.ended(task))
    };
    make("First");
    let data = bench.folder.path().join("data");
    fs::write(data.join("instances/first/.minecraft/options.txt"), "fov:1").unwrap();
    fs::remove_dir_all(data.join("shared")).unwrap();
    // The launcher log and the cache belong to no instance.
    let others = || {
        let mut names = names_below(bench.folder.path());
        let apart = [
            "data/logs/",
            "data/cache/",
            "data/shared/",
            "data/instances/",
        ];
        names.retain(|name| !apart.iter().any(|folder| name.starts_with(folder)));
        names.sort();
        names
    };
    let first = || files_below(&data.join("instances/first"));
    let before = (others(), first());

    let (made, ended) = make("Second");

    assert_eq!(ended.state, TaskState::Finished);
    assert_eq!(ended.title, "Second: getting the game");
    assert_eq!(bench.store(), whole_store("versions/1.18.2/1.18.2.jar"));
    assert_eq!(made.id, "second");
    assert_eq!((others(), first()), before);
    assert_eq!(fs::read_dir(data.join("instances")).unwrap().count(), 2);
    // Playing has not begun, so the folder of the game is empty.
    assert_eq!(
        names_below(&data.join("instances/second")),
        ["instance.json"]
    );
}

/// Whether the one instance is shown as installed.
fn is_installed(bench: &Bench) -> bool {
    bench.core.instances().unwrap().all[0].installed
}

#[test]
fn an_instance_is_installed_while_every_file_is_there() {
    let bench = Bench::with_a_version();
    let game = Game {
        version: "1.18.2".to_owned(),
        kind: Kind::Release,
    };
    let wanted = NewInstance {
        name: "First".to_owned(),
        game,
        loader: None,
        folder: None,
        memory_mb: None,
    };
    bench.server.serve("/client.jar", [Answer::status(404)]);

    let made = bench.core.create_instance(wanted).unwrap();
    assert!(!made.installed);
    let failed = bench.core.tasks().list()[0].id;
    failure(&bench.ended(failed));
    assert!(!is_installed(&bench), "a part of the game did not come");

    bench.server.serve("/client.jar", [Answer::file(CLIENT)]);
    assert_eq!(bench.install("1.18.2").state, TaskState::Finished);
    assert!(is_installed(&bench));

    // Something was found missing, and does not come.
    fs::remove_file(bench.in_the_store("versions/1.18.2/1.18.2.jar")).unwrap();
    bench.server.serve("/client.jar", [Answer::status(404)]);
    failure(&bench.install("1.18.2"));
    assert!(!is_installed(&bench));

    // Verify files brings it back as well.
    bench.server.serve("/client.jar", [Answer::file(CLIENT)]);
    let id = bench.core.verify_files("1.18.2", NAME).unwrap();
    assert_eq!(bench.ended(id).state, TaskState::Finished);
    assert!(is_installed(&bench));
}

#[test]
fn what_is_fetched_for_an_instance_ends_when_the_instance_is_deleted() {
    let bench = Bench::with_a_version();
    let folder = bench.folder.path().join("data/instances/first");
    fs::create_dir_all(&folder).unwrap();
    let content =
        r#"{ "schema": 1, "name": "First", "game": { "version": "1.18.2", "type": "release" } }"#;
    fs::write(folder.join("instance.json"), content).unwrap();
    bench.server.serve(
        "/client.jar",
        [Answer::file(CLIENT).after(Duration::from_secs(1))],
    );
    let begun = bench.core.verify_instance("first").unwrap();

    bench.core.delete_instance("first", "").unwrap();

    let id = begun.task().unwrap();
    assert_eq!(bench.ended(id).state, TaskState::Cancelled);
}

#[test]
fn the_files_of_an_instance_are_checked_as_its_task() {
    let bench = Bench::with_a_version();
    let game = Game {
        version: "1.18.2".to_owned(),
        kind: Kind::Release,
    };
    let wanted = NewInstance {
        name: "First".to_owned(),
        game,
        loader: None,
        folder: None,
        memory_mb: None,
    };
    bench.core.create_instance(wanted).unwrap();
    let download = bench.core.tasks().list()[0].id;
    assert_eq!(bench.ended(download).state, TaskState::Finished);
    fs::remove_file(bench.in_the_store("versions/1.18.2/1.18.2.jar")).unwrap();

    let begun = bench.core.verify_instance("first").unwrap();

    let done = bench.ended(begun.task().unwrap());
    assert_eq!(done.title, "First: checking the game files");
    assert_eq!(done.stage, "Downloaded again: game files (1)");
    let instance = done.instance.unwrap();
    assert_eq!(
        (instance.id.as_str(), instance.work),
        ("first", InstanceWork::Verify)
    );
    let gone = bench.core.verify_instance("second").unwrap_err();
    assert_eq!(gone.code, ErrorCode::InvalidInput);
}

/// An instance `first` of 1.18.2 with Fabric, whose game is here.
fn with_fabric() -> Bench {
    let bench = Bench::with_a_version();
    bench.fabric_supports("1.18.2");
    let wanted = NewInstance {
        name: "First".to_owned(),
        game: Game {
            version: "1.18.2".to_owned(),
            kind: Kind::Release,
        },
        loader: Some(Loader {
            kind: LoaderKind::Fabric,
            version: LOADER.to_owned(),
        }),
        folder: None,
        memory_mb: None,
    };
    let made = bench.core.create_instance(wanted).unwrap();
    assert!(!made.installed);
    let download = bench.core.tasks().list()[0].id;
    assert_eq!(bench.ended(download).state, TaskState::Finished);
    bench
}

fn check_the_files(bench: &Bench) -> Task {
    let begun = bench.core.verify_instance("first").unwrap();
    bench.ended(begun.task().unwrap())
}

#[test]
fn an_instance_with_fabric_gets_the_loader_and_its_libraries_as_well() {
    let bench = with_fabric();

    let mut expected = whole_store("versions/1.18.2/1.18.2.jar");
    let mut add = |path: &str, content: &[u8]| {
        expected.insert(format!("libraries/{path}"), content.to_vec());
    };
    add(LOADER_PATH, THE_LOADER);
    add(FABRICS_LIBRARY_PATH, FABRICS_LIBRARY);
    assert_eq!(bench.store(), expected);
    assert!(is_installed(&bench));
    // It is a version of its own, which builds on Mojang's.
    let id = "fabric-loader-0.20.1-1.18.2";
    let file = bench.in_the_store(&format!("versions/{id}/{id}.json"));
    let version: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(
        (&version["id"], &version["inheritsFrom"]),
        (&json!(id), &json!("1.18.2"))
    );
    let mojangs = bench.in_the_store("versions/1.18.2/1.18.2.json");
    let mojangs = fs::read_to_string(mojangs).unwrap();
    assert_eq!(mojangs, bench.game("1.18.2").to_string());
}

#[test]
fn what_is_damaged_of_fabric_is_repaired() {
    let bench = with_fabric();
    assert_eq!(
        check_the_files(&bench).stage,
        "Every file is as it should be"
    );
    let id = "fabric-loader-0.20.1-1.18.2";
    let version = bench.in_the_store(&format!("versions/{id}/{id}.json"));
    let loader = bench.in_the_store("libraries").join(LOADER_PATH);
    let whole = fs::read(&version).unwrap();
    fs::write(&version, &whole[..whole.len() / 2]).unwrap();
    // As long as the right one, so that only the hash tells.
    fs::write(&loader, b"THE LOADER").unwrap();

    let done = check_the_files(&bench);

    let report = "Downloaded again: game files (1), libraries (1)";
    assert_eq!(
        (done.state, &*done.stage.to_string()),
        (TaskState::Finished, report)
    );
    assert_eq!(fs::read(version).unwrap(), whole);
    assert_eq!(fs::read(loader).unwrap(), THE_LOADER);
}

#[test]
fn a_wrong_hash_from_fabrics_server_does_not_stay() {
    let bench = with_fabric();
    let id = "fabric-loader-0.20.1-1.18.2";
    let version = bench.in_the_store(&format!("versions/{id}/{id}.json"));
    let whole = fs::read(&version).unwrap();
    fs::remove_file(&version).unwrap();
    let hash = |content: &[u8]| Answer::status(200).body(sha1_of(content));
    let path = format!("/maven/{LOADER_PATH}.sha1");
    bench
        .server
        .serve(&path, [hash(b"another file"), hash(THE_LOADER)]);

    let failed = check_the_files(&bench);
    let TaskState::Failed(error) = failed.state else {
        panic!("{failed:?}")
    };
    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(!version.exists());

    assert_eq!(check_the_files(&bench).state, TaskState::Finished);
    assert_eq!(fs::read(version).unwrap(), whole);
}

#[test]
fn nobody_plays_without_a_sign_in() {
    let bench = Bench::with_a_version();

    let refused = bench
        .core
        .play("first", crate::launch::LaunchWish::default())
        .unwrap_err();

    assert_eq!(refused.code, ErrorCode::SignIn);
    assert_eq!(refused.message, "Sign in to play.");
    assert_eq!(bench.core.tasks().list(), []);
}

#[test]
fn the_version_of_an_instance_never_leads_out_of_the_store() {
    let folder = tempfile::tempdir().unwrap();
    let within = fs::canonicalize(folder.path()).unwrap();
    // Deep enough that no way up leaves the folder of the test.
    let root = folder.path().join("a/b/c/data");
    let elsewhere = folder.path().join("elsewhere");
    for id in ["../..", "", elsewhere.to_str().unwrap()] {
        // There is a mark where this ID would lead.
        let mark = mark_of(&root, id);
        fs::create_dir_all(root.join("shared/versions")).unwrap();
        fs::create_dir_all(mark.parent().unwrap()).unwrap();
        fs::write(&mark, "{}").unwrap();
        assert!(
            fs::canonicalize(&mark).unwrap().starts_with(&within),
            "{id}"
        );

        assert!(!is_whole(&root, id), "{id}");
    }
}

#[test]
fn the_task_says_what_it_is_doing() {
    let bench = Bench::with_a_version();
    let list = Answer::status(503).after(Duration::from_millis(100));
    bench
        .server
        .serve("/client.jar", [list, Answer::file(CLIENT)]);

    let id = bench.core.install_version("1.18.2", NAME).unwrap();

    bench.until("the first stage", |task| {
        task.stage == "Looking up what this version needs"
    });
    bench.until("the second stage", |task| {
        task.stage == "Checking the files that are there"
    });
    bench.until("the third stage", |task| {
        task.stage == "Downloading the game"
    });
    assert_eq!(bench.ended(id).state, TaskState::Finished);
}

#[test]
fn a_second_install_downloads_nothing() {
    let bench = Bench::with_a_version();
    bench.install("1.18.2");
    let asked = bench.server.requests().len();

    let again = bench.install("1.18.2");

    assert_eq!(again.state, TaskState::Finished);
    assert_eq!(again.stage, "Every file was there already");
    assert_eq!((again.done_bytes, again.total_bytes), (None, None));
    assert_eq!(bench.server.requests().len(), asked);
}

#[test]
fn only_a_file_that_is_missing_or_changed_is_fetched_again() {
    let bench = Bench::with_a_version();
    bench.install("1.18.2");
    let before = bench.files_asked_for().len();
    fs::remove_file(bench.in_the_store("versions/1.18.2/1.18.2.jar")).unwrap();
    // As long as the right one, so that only the hash tells.
    let changed = bench.in_the_store("libraries").join(ASM_PATH);
    fs::write(&changed, b"A library").unwrap();

    let again = bench.install("1.18.2");

    assert_eq!(again.stage, "Downloaded and checked");
    let bytes = (CLIENT.len() + ASM.len()) as u64;
    assert_eq!(again.total_bytes, Some(bytes));
    assert_eq!(bench.files_asked_for().len(), before + 2);
    assert_eq!(bench.store(), whole_store("versions/1.18.2/1.18.2.jar"));
}

#[test]
fn versions_share_the_files_they_both_need() {
    let bench = Bench::new();
    bench.mojang_describes(&[bench.game("1.18.2"), bench.game("1.18.1")]);
    bench.mojang_has_the_files();
    bench.install("1.18.2");

    let other = bench.install("1.18.1");

    // Each has a game of its own, and the libraries are there.
    assert_eq!(other.total_bytes, Some(CLIENT.len() as u64));
    assert!(bench.in_the_store("versions/1.18.1/1.18.1.jar").is_file());
    assert_eq!(bench.server.requests_for(&at(ASM_PATH)).len(), 1);
}

#[test]
fn two_installs_at_the_same_time_fetch_each_file_once() {
    let bench = Bench::with_a_version();
    // Slow enough for the second to find no file in its place.
    let slow = Answer::file(CLIENT).after(Duration::from_millis(300));
    bench.server.serve("/client.jar", [slow]);

    let first = bench.core.install_version("1.18.2", NAME).unwrap();
    let second = bench.core.install_version("1.18.2", NAME).unwrap();
    let mut ended = Vec::new();
    while ended.len() < 2 {
        ended.push(bench.until("both ends", |task| task.ended.is_some()));
    }

    assert!(
        ended.iter().all(|task| task.state == TaskState::Finished),
        "{ended:?}"
    );
    let mut ids: Vec<u32> = ended.iter().map(|task| task.id).collect();
    ids.sort();
    assert_eq!(ids, [first, second]);
    // The game, three libraries, the index and two assets.
    assert_eq!(bench.files_asked_for().len(), 7);
}

#[test]
fn the_profile_of_a_mod_loader_uses_the_game_of_the_version_it_builds_on() {
    let bench = Bench::with_a_version();
    let id = "fabric-loader-0.20.1-1.18.2";
    let mut library = bench.file(&at("loader.jar"), b"the loader");
    library["name"] = json!("net.fabricmc:fabric-loader:0.20.1");
    library["url"] = json!(bench.server.url("/maven/"));
    let loader = "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar";
    bench
        .server
        .serve(&format!("/maven/{loader}"), [Answer::file(b"the loader")]);
    let profile = json!({ "id": id, "inheritsFrom": "1.18.2", "libraries": [library] });
    let folder = bench.in_the_store("versions").join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{id}.json")), profile.to_string()).unwrap();

    let ended = bench.install(id);

    assert_eq!(ended.state, TaskState::Finished);
    let mut expected = whole_store("versions/1.18.2/1.18.2.jar");
    expected.insert(format!("libraries/{loader}"), b"the loader".to_vec());
    assert_eq!(bench.store(), expected);
}

#[test]
fn after_a_failure_what_arrived_is_kept_and_a_retry_fetches_the_rest() {
    let bench = Bench::with_a_version();
    let others_arrived = Arc::new(AtomicBool::new(false));
    let gone = Answer::status(404).once(&others_arrived);
    bench
        .server
        .serve("/client.jar", [gone, Answer::file(CLIENT)]);

    let id = bench.core.install_version("1.18.2", NAME).unwrap();
    bench.until_the_store_has(5);
    others_arrived.store(true, Ordering::SeqCst);
    let failed = bench.ended(id);

    let error = failure(&failed);
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert_eq!(
        error.message,
        "A file that MC Launcher needs is not available from the download server. \
         The other files that arrived are kept for the next try."
    );
    assert_eq!(bench.store().len(), 5);

    bench.core.tasks().retry(failed.id).unwrap();
    let again = bench.ended(failed.id);

    assert_eq!(again.state, TaskState::Finished);
    assert_eq!(bench.server.requests_for(&at(ASM_PATH)).len(), 1);
    assert_eq!(bench.store(), whole_store("versions/1.18.2/1.18.2.jar"));
}

#[test]
fn a_file_that_is_not_the_described_one_is_not_kept() {
    let bench = Bench::with_a_version();
    let wrong = Answer::file(b"A library").after(Duration::from_millis(200));
    bench.server.serve(&at(ASM_PATH), [wrong]);

    let failed = bench.install("1.18.2");

    let error = failure(&failed);
    assert_eq!(error.code, ErrorCode::WrongContent);
    assert_eq!(
        error.message,
        "A file from the download server is not the one MC Launcher expected, so it was not kept. \
         Try again later. The other files that arrived are kept for the next try."
    );
    assert!(!bench.store().contains_key(&format!("libraries/{ASM_PATH}")));
}

#[test]
fn cancel_does_not_wait_for_a_list_of_files() {
    let of_the_java = format!("/java/{OLD_BUILD}.json");
    for list in ["/index.json", "/v/java", &of_the_java] {
        let bench = Bench::with_a_version();
        let silent = Answer::status(200).body("{}").after(TOO_LONG);
        bench.server.serve(list, [silent]);

        let id = bench.core.install_version("1.18.2", NAME).unwrap();
        let began = Instant::now();
        while bench.server.requests_for(list).is_empty() {
            assert!(began.elapsed() < TOO_LONG, "{list}");
            sleep(Duration::from_millis(5));
        }
        let cancelled = Instant::now();
        bench.core.tasks().cancel(id);

        assert_eq!(bench.ended(id).state, TaskState::Cancelled, "{list}");
        // A server that says nothing more is given up after a longer time than this.
        assert!(cancelled.elapsed() < Duration::from_secs(10), "{list}");
    }
}

#[test]
fn cancel_ends_the_install_and_leaves_no_unfinished_file() {
    let bench = Bench::with_a_version();
    let stalls = Answer::file(CLIENT).stall_after(5);
    bench.server.serve("/client.jar", [stalls]);
    let libraries = ASM.len() + BRIGADIER.len() + LWJGL.len();
    let rest = (5 + libraries + SOUND.len() + LANGUAGE.len() + java_size()) as u64;

    let id = bench.core.install_version("1.18.2", NAME).unwrap();
    bench.until("all but a part of the game is there", |task| {
        task.done_bytes == Some(rest)
    });
    // Its bytes are counted a moment before a file is in its place.
    bench.until_the_store_has(5);
    bench.core.tasks().cancel(id);

    assert_eq!(bench.ended(id).state, TaskState::Cancelled);
    assert_eq!(bench.store().len(), 5);
    let unfinished = bench.folder.path().join("data/cache/downloads");
    assert_eq!(files_below(&unfinished), BTreeMap::new());
}

#[test]
fn cancel_does_not_wait_for_mojangs_list() {
    let bench = Bench::new();
    let silent = Answer::status(200).body("{}").after(TOO_LONG);
    bench.server.serve("/versions", [silent]);

    let id = bench.core.install_version("1.18.2", NAME).unwrap();
    while bench.server.requests_for("/versions").is_empty() {
        std::thread::sleep(Duration::from_millis(2));
    }
    bench.core.tasks().cancel(id);

    let task = {
        let tasks = bench.tasks.lock().unwrap();
        loop {
            let task = tasks.recv_timeout(Duration::from_secs(5));
            let task = task.expect("it ends long before the server answers");
            if task.ended.is_some() {
                break task;
            }
        }
    };
    assert_eq!(task.state, TaskState::Cancelled);
}

#[test]
fn a_version_that_nobody_knows_is_refused() {
    let bench = Bench::with_a_version();

    let failed = bench.install("1.99");

    let error = failure(&failed);
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        error.message,
        "MC Launcher does not know this game version. Choose another one. Nothing new was downloaded."
    );
    assert_eq!(bench.files_asked_for(), [] as [&str; 0]);
}

/// What the files of a description come to, or the detail of the error.
fn planned(description: &Value) -> std::result::Result<Vec<Download>, String> {
    let hosts = ["127.0.0.1".to_owned(), "libraries.minecraft.net".to_owned()];
    let mut description = description.clone();
    // Not one of the servers above, and not of interest here.
    description["assetIndex"]["url"] = json!("https://libraries.minecraft.net/5.json");
    let (description, _) = description::read(description.to_string().as_bytes(), &hosts).unwrap();
    let resolved = description.resolve(&Computer::this(), &[]).unwrap();
    let files = files_of(&resolved, Path::new("data"));
    files.map(|files| files.all).map_err(|error| {
        assert_eq!(error.code, ErrorCode::WrongContent);
        error.detail
    })
}

#[test]
fn a_file_that_is_named_twice_is_fetched_once() {
    let bench = Bench::new();
    let mut game = bench.game("1.18.2");
    let once = planned(&game).unwrap().len();
    let asm = game["libraries"][0].clone();
    game["libraries"].as_array_mut().unwrap().push(asm);

    assert_eq!(once, 4);
    assert_eq!(planned(&game).unwrap().len(), once);
}

#[test]
fn two_different_files_for_one_place_are_refused() {
    let bench = Bench::new();
    for path in [ASM_PATH.to_owned(), ASM_PATH.to_uppercase()] {
        let mut game = bench.game("1.18.2");
        let other = json!({ "name": "org.example:other:1",
            "downloads": { "artifact": bench.library(&path, b"something else") } });
        game["libraries"].as_array_mut().unwrap().push(other);

        let refused = planned(&game).unwrap_err();

        assert!(
            refused.contains("two different files belong at"),
            "{refused}"
        );
    }
}

#[test]
fn a_file_without_a_hash_or_a_size_is_not_fetched() {
    let bench = Bench::new();
    let named = json!({ "name": "net.fabricmc:intermediary:1.18.2" });
    let with_a_hash = json!({ "name": "net.fabricmc:intermediary:1.18.2", "sha1": sha1_of(ASM) });
    let with_a_size = json!({ "name": "net.fabricmc:intermediary:1.18.2", "size": 9 });
    for library in [named, with_a_hash, with_a_size] {
        let mut game = bench.game("1.18.2");
        game["libraries"].as_array_mut().unwrap().push(library);

        let refused = planned(&game).unwrap_err();

        assert_eq!(
            refused,
            "the description of 1.18.2: no size or no SHA-1 for https://libraries.minecraft.net/\
             net/fabricmc/intermediary/1.18.2/intermediary-1.18.2.jar"
        );
    }
}

#[test]
fn checking_the_files_ends_when_the_task_is_stopped() {
    let bench = Bench::new();
    let files = planned(&bench.game("1.18.2")).unwrap();
    let stop = CancellationToken::new();
    stop.cancel();

    let stopped = missing(files, &stop).unwrap_err();

    assert_eq!(stopped.code, ErrorCode::Cancelled);
}

#[test]
fn among_many_files_each_that_is_wrong_is_found_once() {
    let folder = tempfile::tempdir().unwrap();
    let files: Vec<Download> = (0..500)
        .map(|at| Download {
            url: "https://libraries.minecraft.net/file".to_owned(),
            target: folder.path().join(at.to_string()),
            expected: Expected::sha1(ASM.len() as u64, &sha1_of(ASM)).unwrap(),
        })
        .collect();
    for (at, file) in files.iter().enumerate() {
        match at % 7 {
            3 => {}
            5 => fs::write(&file.target, b"A library").unwrap(),
            _ => fs::write(&file.target, ASM).unwrap(),
        }
    }

    let missing = missing(files.clone(), &CancellationToken::new()).unwrap();

    let mut found: Vec<PathBuf> = missing.into_iter().map(|file| file.target).collect();
    found.sort();
    let wrong = files.into_iter().enumerate();
    let wrong = wrong.filter(|(at, _)| matches!(at % 7, 3 | 5));
    let mut wrong: Vec<PathBuf> = wrong.map(|(_, file)| file.target).collect();
    wrong.sort();
    assert_eq!(found, wrong);
}

#[test]
fn a_file_that_cannot_be_read_ends_the_check() {
    let folder = tempfile::tempdir().unwrap();
    // A folder where the file should be: no file, and nothing that could be replaced by one.
    let target = folder.path().join("asm.jar");
    fs::create_dir(&target).unwrap();
    let file = Download {
        url: "https://libraries.minecraft.net/asm.jar".to_owned(),
        target,
        expected: Expected::sha1(9, &sha1_of(ASM)).unwrap(),
    };

    let error = missing(vec![file], &CancellationToken::new()).unwrap_err();

    assert_eq!(error.code, ErrorCode::Storage);
    assert_eq!(
        error.message,
        "MC Launcher cannot read a part of the game that is on this computer. Restart the computer, \
         then try again."
    );
}

#[test]
fn a_failed_install_is_in_the_log_with_its_reason() {
    let bench = Bench::with_a_version();
    bench.server.serve("/client.jar", [Answer::status(404)]);

    bench.install("1.18.2");

    let log = bench.log();
    assert!(
        log.iter().any(|line| line
            .starts_with("Task \"Snapshot testing: getting the game\": Unavailable: ")
            && line.contains("/client.jar: status 404")),
        "{log:#?}"
    );
}

/// An archive with one file.
pub(crate) fn archive(name: &str, content: &[u8]) -> Vec<u8> {
    use std::io::Write;

    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    archive.start_file(name, options).unwrap();
    archive.write_all(content).unwrap();
    archive.finish().unwrap().into_inner()
}
