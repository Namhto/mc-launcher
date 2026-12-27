//! The Java that a version runs on. Mojang publishes one for each generation of the game, as a list of
//! files, and the launcher keeps it in the shared store like the game itself: every file is the one of
//! the list, by its size and its SHA-1.
//!
//! Each build has a folder of its own. A game that runs keeps the files of its Java open, so a newer
//! build goes beside the older one and not over it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;

use super::{Files, damaged, fits, not_unpacked};
use crate::error::{Error, Result};
use crate::meta::description::{comes_from, cut, is_part, is_path, sha1};
pub(super) use crate::meta::java::platforms;
use crate::meta::java::{self, GENERATIONS, Published, shown};
use crate::meta::{Computer, JavaRuntime, Remote, Serves};
use crate::net::{Download, Expected};
use crate::store::{self, Document, patiently};

pub const FOLDER: &str = "shared/java";

/// Says which build is in use. It is written when every file of the build is in its place.
const INSTALLED: &str = "installed.json";

impl Document for Published {
    const SCHEMA: u32 = 1;
}

/// One build in the store, or on its way there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    build: Published,
    /// The folder of all builds of this runtime.
    folder: PathBuf,
}

impl Runtime {
    pub fn new(build: Published, root: &Path) -> Self {
        let folder = folder_of(root, &build.component, &build.platform);
        Self { build, folder }
    }

    /// The build that is in the store for this computer, when all of it came there. It blocks.
    pub fn installed(component: &str, computer: &Computer, root: &Path) -> Option<Self> {
        platforms(computer).iter().find_map(|platform| {
            let folder = folder_of(root, component, platform);
            // One that cannot be read is written anew by the next install. So is one that somebody
            // changed: the version is the name of a folder, and never a way out of the store.
            let build: Published = store::read(&folder.join(INSTALLED)).ok()??;
            let is_this = build.component == component && build.platform == *platform;
            (is_this && is_part(&build.version)).then_some(Self { build, folder })
        })
    }

    /// Whether the list of its files is on a server that game files come from.
    pub fn comes_from(&self, hosts: &[String]) -> bool {
        comes_from(&self.build.url, hosts)
    }

    pub fn version(&self) -> &str {
        &self.build.version
    }

    /// The list of its files, as a file to fetch.
    pub fn list(&self) -> Result<Download> {
        Ok(Download {
            url: self.build.url.clone(),
            target: self.folder.join(format!("{}.json", self.build.version)),
            expected: Expected::sha1(self.build.size, &self.build.sha1)?,
        })
    }

    fn home(&self) -> PathBuf {
        self.folder.join(&self.build.version)
    }

    /// The program that starts a game. On Windows `javaw.exe`, which opens no window for its output, is
    /// beside it.
    pub fn program(&self) -> PathBuf {
        self.home().join(program(&self.build.platform))
    }

    /// Whether the list of its files can be used. It has to be in the store.
    pub fn check(&self, hosts: &[String]) -> Result<()> {
        self.contents(hosts).map(|_| ())
    }

    /// Adds every file to the files of the install. The list has to be in the store.
    pub fn add_to(&self, files: &mut Files, hosts: &[String]) -> Result<()> {
        for (path, file) in self.contents(hosts)?.files {
            files.add(self.home().join(path), &file.remote)?;
        }
        Ok(())
    }

    /// Makes one Java of the files, once all of them are in their places, and has the launcher use it
    /// from now on. It blocks.
    pub fn finish(&self, hosts: &[String]) -> Result<()> {
        // Two installs at the same time would put the same links.
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

        let contents = self.contents(hosts)?;
        let home = self.home();
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        for path in &contents.folders {
            let folder = home.join(path);
            fs::create_dir_all(&folder).map_err(|error| not_unpacked(&folder, &error))?;
        }
        for (path, file) in &contents.files {
            if file.is_program {
                let program = home.join(path);
                allow_to_run(&program).map_err(|error| not_unpacked(&program, &error))?;
            }
        }
        for (path, target) in &contents.links {
            let link = home.join(path);
            put_link(&link, target).map_err(|error| not_unpacked(&link, &error))?;
        }
        let file = self.folder.join(INSTALLED);
        if store::read(&file).ok().flatten().as_ref() == Some(&self.build) {
            return Ok(());
        }
        store::write(&file, &self.build)
    }

    /// The list from the store, when it is still the one that Mojang named.
    fn contents(&self, hosts: &[String]) -> Result<Contents> {
        let list = self.list()?;
        if !fits(&list.expected, &list.target)? {
            return Err(damaged(&list.target, "it is not the list of the runtime"));
        }
        let bytes = patiently(|| fs::read(&list.target))
            .map_err(|error| damaged(&list.target, &error.to_string()))?;
        let Published {
            component, version, ..
        } = &self.build;
        read(&bytes, program(&self.build.platform), hosts).map_err(|fault| {
            java::unreadable(&format!("the files of {component} {version}"), fault)
        })
    }
}

fn folder_of(root: &Path, component: &str, platform: &str) -> PathBuf {
    root.join(FOLDER).join(component).join(platform)
}

/// Where the program is in a runtime for these computers.
pub(super) fn program(platform: &str) -> &'static str {
    if platform.starts_with("windows") {
        "bin/java.exe"
    } else if platform.starts_with("mac") {
        "jre.bundle/Contents/Home/bin/java"
    } else {
        "bin/java"
    }
}

/// The Java programs that the player sees on the Settings screen, the newest first: one for each
/// generation of the game, whether it is there or not, and what else is in the store. It blocks.
pub fn overview(root: &Path, computer: &Computer) -> Vec<JavaRuntime> {
    let published = java::known(root, computer);
    let mut runtimes: Vec<JavaRuntime> = GENERATIONS
        .into_iter()
        .map(|(serves, number, components)| {
            let mut installed = components
                .iter()
                .filter_map(|component| Runtime::installed(component, computer, root));
            let installed = installed.next();
            let build = installed
                .as_ref()
                .map(Runtime::version)
                .or_else(|| published.get(components[0]).map(String::as_str));
            JavaRuntime {
                version: build.map_or_else(|| number.to_owned(), shown),
                serves,
                installed: installed.is_some(),
            }
        })
        .collect();

    let known = |name: &str| {
        let mut generations = GENERATIONS.iter();
        generations.any(|(_, _, components)| components.contains(&name))
    };
    let folders = fs::read_dir(root.join(FOLDER)).into_iter().flatten();
    let names = folders.filter_map(|folder| folder.ok()?.file_name().into_string().ok());
    let mut others: Vec<String> = names
        .filter(|name| !known(name))
        .filter_map(|name| Runtime::installed(&name, computer, root))
        .map(|runtime| shown(runtime.version()))
        .collect();
    others.sort();
    others.dedup();
    let others = others.into_iter().map(|version| JavaRuntime {
        version,
        serves: Serves::Others,
        installed: true,
    });
    runtimes.extend(others);
    runtimes
}

/// What a runtime is made of. Every path is one below its folder.
#[derive(Debug, Default)]
struct Contents {
    folders: Vec<String>,
    files: Vec<(String, OneFile)>,
    /// Where each link is, and what it says.
    links: Vec<(String, String)>,
}

#[derive(Debug)]
struct OneFile {
    remote: Remote,
    is_program: bool,
}

#[derive(Deserialize)]
struct List {
    files: BTreeMap<String, Entry>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Entry {
    Directory,
    File {
        downloads: Downloads,
        #[serde(default)]
        executable: bool,
    },
    Link {
        target: String,
    },
}

/// Mojang has most files packed as well, which would save a quarter of the download.
#[derive(Deserialize)]
struct Downloads {
    raw: Raw,
}

#[derive(Deserialize)]
struct Raw {
    url: String,
    sha1: String,
    size: u64,
}

/// Reads the list of the files. An error says what is wrong with it.
fn read(bytes: &[u8], program: &str, hosts: &[String]) -> std::result::Result<Contents, String> {
    let list: List = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let mut contents = Contents::default();
    for (path, entry) in list.files {
        if !is_path_in_java(&path) {
            return Err(format!("{:?} is no path below a folder", cut(&path)));
        }
        match entry {
            Entry::Directory => contents.folders.push(path),
            Entry::File {
                downloads: Downloads { raw },
                executable,
            } => {
                if !comes_from(&raw.url, hosts) {
                    let url = cut(&raw.url);
                    return Err(format!(
                        "{url:?} is not on a server that game files come from"
                    ));
                }
                let Some(sha1) = sha1(&raw.sha1) else {
                    return Err(format!("{:?} has no SHA-1", cut(&path)));
                };
                let remote = Remote {
                    url: raw.url,
                    sha1: Some(sha1),
                    size: Some(raw.size),
                };
                let file = OneFile {
                    remote,
                    is_program: executable,
                };
                contents.files.push((path, file));
            }
            Entry::Link { target } => {
                if !stays_inside(&path, &target) {
                    let (path, target) = (cut(&path), cut(&target));
                    return Err(format!(
                        "{path:?} is a link to {target:?}, which is outside"
                    ));
                }
                contents.links.push((path, target));
            }
        }
    }
    // The check of a link counts the folders above it, which would be wrong if one of them were a link.
    let links = contents.links.iter().map(|(link, _)| link);
    let links: BTreeSet<String> = links.map(|link| link.to_lowercase()).collect();
    let files = contents.files.iter().map(|(path, _)| path);
    let mut paths = files
        .chain(&contents.folders)
        .chain(contents.links.iter().map(|(path, _)| path));
    let below_a_link = |path: &&String| {
        let path = path.to_lowercase();
        let mut above = path.match_indices('/').map(|(at, _)| &path[..at]);
        above.any(|folder| links.contains(folder))
    };
    if let Some(path) = paths.find(below_a_link) {
        return Err(format!("{:?} is below a link", cut(path)));
    }
    if contents.files.iter().any(|(path, _)| path == program) {
        Ok(contents)
    } else {
        Err(format!("it has no {program}"))
    }
}

/// Two pictures in Java 8 have an `@` in their names.
fn is_path_in_java(path: &str) -> bool {
    is_path(&path.replace('@', "_"))
}

/// Whether a link leads to a place in the folder that it is in, or in one below that. `path` is where the
/// link is.
fn stays_inside(path: &str, target: &str) -> bool {
    let mut depth = path.split('/').count() - 1;
    let mut down = false;
    for part in target.split('/') {
        if part == ".." && !down && depth > 0 {
            depth -= 1;
        } else if is_path_in_java(part) {
            down = true;
        } else {
            return false;
        }
    }
    down
}

#[cfg(unix)]
fn allow_to_run(file: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(file, fs::Permissions::from_mode(0o755))
}

/// Windows tells a program by its name.
#[cfg(not(unix))]
fn allow_to_run(_file: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn put_link(link: &Path, target: &str) -> io::Result<()> {
    if fs::read_link(link).is_ok_and(|is| is == Path::new(target)) {
        return Ok(());
    }
    if let Some(folder) = link.parent() {
        fs::create_dir_all(folder)?;
    }
    match fs::remove_file(link) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => std::os::unix::fs::symlink(target, link),
    }
}

/// No runtime for Windows has links.
#[cfg(not(unix))]
fn put_link(_link: &Path, _target: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// A version whose Java is not in the store cannot start.
pub fn program_of(component: &str, computer: &Computer, root: &Path) -> Result<PathBuf> {
    let missing =
        |place: &Path| -> Error { damaged(place, "the Java of this version is not there") };
    let runtime = Runtime::installed(component, computer, root)
        .ok_or_else(|| missing(&root.join(FOLDER).join(component)))?;
    let program = runtime.program();
    if program.is_file() {
        Ok(program)
    } else {
        Err(missing(&program))
    }
}

#[cfg(test)]
mod tests {
    use mc_launcher_test_server::Answer;
    use serde_json::{Value, json};

    use super::super::tests::{Bench, OLD_BUILD, OLD_JAVA, failure, java_files};
    use super::*;
    use crate::error::ErrorCode;
    use crate::meta::{Resolved, description};
    use crate::task::TaskState;

    const EPSILON: &str = "java-runtime-epsilon";
    const OLD: &str = "25.0.5.1-1";
    const NEW: &str = "25.0.6.1-1";

    /// Mojang has one version of the game, which runs on Java 25, and this build of it.
    fn with_java_25(build: &str) -> Bench {
        let bench = Bench::new();
        let mut game = bench.game("26.4.1");
        game["javaVersion"] = json!({ "component": EPSILON, "majorVersion": 25 });
        bench.mojang_describes(&[game]);
        bench.mojang_has_the_files();
        bench.mojang_has_java(&[(EPSILON, build)]);
        bench
    }

    /// Mojang has a newer build, and the list of before is a day old.
    fn a_new_build_comes(bench: &Bench) {
        bench.mojang_has_java(&[(EPSILON, NEW)]);
        fs::remove_file(bench.folder.path().join("data/cache/java-runtimes.json")).unwrap();
    }

    fn root(bench: &Bench) -> PathBuf {
        bench.folder.path().join("data")
    }

    fn java_of(bench: &Bench, component: &str) -> Result<PathBuf> {
        program_of(component, &Computer::this(), &root(bench))
    }

    fn is_whole(bench: &Bench, component: &str, build: &str) -> bool {
        let home = bench.java_home(component, build);
        java_files(build).iter().all(|(path, content)| {
            fs::read_to_string(home.join(path)).is_ok_and(|is| is == *content)
        })
    }

    #[test]
    fn a_version_comes_with_the_java_that_it_names() {
        let bench = with_java_25(OLD);

        assert_eq!(bench.install("26.4.1").state, TaskState::Finished);

        assert!(is_whole(&bench, EPSILON, OLD));
        let home = bench.java_home(EPSILON, OLD);
        assert!(home.join("legal/empty").is_dir());
        let program = java_of(&bench, EPSILON).unwrap();
        assert_eq!(program, home.join(&java_files(OLD)[0].0));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(program).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111);
        }
    }

    #[test]
    fn the_program_is_found_for_a_version_of_the_game() {
        let bench = with_java_25(OLD);
        bench.install("26.4.1");
        let mut game = bench.game("26.4.1");
        game["javaVersion"] = json!({ "component": EPSILON, "majorVersion": 25 });
        let runtime = tokio::runtime::Runtime::new().unwrap();

        let found = runtime
            .block_on(bench.core.java_of(&resolved(&game)))
            .unwrap();
        assert_eq!(found, java_of(&bench, EPSILON).unwrap());

        // This one names none, and the Java of the old versions is not there.
        let game = bench.game("1.16.5");
        let error = runtime.block_on(bench.core.java_of(&resolved(&game)));
        assert_eq!(error.unwrap_err().code, ErrorCode::DamagedFile);
    }

    fn resolved(game: &Value) -> Resolved {
        let hosts = ["127.0.0.1".to_owned()];
        let (description, _) = description::read(game.to_string().as_bytes(), &hosts).unwrap();
        description.resolve(&Computer::this(), &[]).unwrap()
    }

    #[test]
    fn a_java_that_is_changed_or_gone_is_put_right_by_the_next_install() {
        let bench = with_java_25(OLD);
        bench.install("26.4.1");
        let program = java_of(&bench, EPSILON).unwrap();
        let picture = bench.java_home(EPSILON, OLD).join(&java_files(OLD)[1].0);
        fs::write(&program, "The program of 25.0.5.1-1").unwrap();
        fs::remove_file(picture).unwrap();
        fs::write(bench.java_home(EPSILON, "installed.json"), "no JSON").unwrap();
        assert!(java_of(&bench, EPSILON).is_err());

        assert_eq!(bench.install("26.4.1").state, TaskState::Finished);

        assert!(is_whole(&bench, EPSILON, OLD));
        assert_eq!(java_of(&bench, EPSILON).unwrap(), program);
    }

    #[test]
    fn a_changed_record_of_the_java_leads_nowhere() {
        let elsewhere = "http://localhost/list.json";
        for (member, value) in [
            ("version", "../../../../../escaped"),
            ("platform", "another"),
            ("url", elsewhere),
        ] {
            let bench = with_java_25(OLD);
            bench.install("26.4.1");
            let record = bench.java_home(EPSILON, INSTALLED);
            let whole = fs::read(&record).unwrap();
            let mut changed: serde_json::Value = serde_json::from_slice(&whole).unwrap();
            changed[member] = value.into();
            fs::write(&record, changed.to_string()).unwrap();
            // The list is not there, so it has to come from somewhere.
            fs::remove_file(bench.java_home(EPSILON, &format!("{OLD}.json"))).unwrap();

            let id = bench.core.verify_files("26.4.1", "Newest").unwrap();

            assert_eq!(bench.ended(id).state, TaskState::Finished, "{member}");
            assert!(is_whole(&bench, EPSILON, OLD), "{member}");
            assert_eq!(fs::read(&record).unwrap(), whole, "{member}");
            assert!(!bench.folder.path().join("escaped.json").exists());
            assert!(!bench.folder.path().join("escaped").exists());
        }
    }

    #[test]
    fn a_file_that_is_not_the_one_of_the_list_ends_the_install() {
        let bench = with_java_25(OLD);
        let program = &java_files(OLD)[0].0;
        let wrong = Answer::file("another program altogether");
        bench
            .server
            .serve(&format!("/java/{OLD}/{program}"), [wrong]);

        let failed = bench.install("26.4.1");

        assert_eq!(failure(&failed).code, ErrorCode::WrongContent);
        assert!(!bench.java_home(EPSILON, OLD).join(program).exists());
        assert!(java_of(&bench, EPSILON).is_err());
    }

    #[test]
    fn a_newer_build_comes_beside_the_one_that_may_be_running() {
        let bench = with_java_25(OLD);
        bench.install("26.4.1");
        a_new_build_comes(&bench);

        assert_eq!(bench.install("26.4.1").state, TaskState::Finished);

        assert!(is_whole(&bench, EPSILON, NEW));
        assert!(is_whole(&bench, EPSILON, OLD));
        let program = java_of(&bench, EPSILON).unwrap();
        assert!(program.starts_with(bench.java_home(EPSILON, NEW)));
    }

    #[test]
    fn when_a_newer_build_does_not_arrive_the_one_of_before_is_used() {
        let program = format!("/java/{NEW}/{}", java_files(NEW)[0].0);
        for gone in ["/v/java", &format!("/java/{NEW}.json"), &program] {
            let bench = with_java_25(OLD);
            bench.install("26.4.1");
            a_new_build_comes(&bench);
            bench.server.serve(gone, [Answer::status(503)]);

            let ended = bench.install("26.4.1");

            assert_eq!(ended.state, TaskState::Finished, "{gone}");
            assert_eq!(ended.stage, "Every file was there already", "{gone}");
            let program = java_of(&bench, EPSILON).unwrap();
            assert!(program.starts_with(bench.java_home(EPSILON, OLD)), "{gone}");
            assert!(
                crate::install::is_whole(&bench.folder.path().join("data"), "26.4.1"),
                "{gone}"
            );
            let logged = bench.log();
            let line = "the Java 25.0.5.1-1 of before is used: ";
            assert!(logged.iter().any(|one| one.starts_with(line)), "{logged:?}");
        }
    }

    #[test]
    fn the_program_is_where_mojang_puts_it_on_each_system() {
        for (platform, path) in [
            ("windows-x64", "bin/java.exe"),
            ("windows-x86", "bin/java.exe"),
            ("windows-arm64", "bin/java.exe"),
            ("mac-os", "jre.bundle/Contents/Home/bin/java"),
            ("mac-os-arm64", "jre.bundle/Contents/Home/bin/java"),
            ("linux", "bin/java"),
            ("linux-i386", "bin/java"),
        ] {
            assert_eq!(program(platform), path, "{platform}");
        }
    }

    #[test]
    fn a_newer_build_that_is_of_no_use_does_not_keep_the_player_from_the_game() {
        let of_a_new_kind = json!({ "files": { "bin": { "type": "socket" } } }).to_string();
        let platform = platforms(&Computer::this())[0];
        for what in ["the list of all", "the list of its files", "a file"] {
            let bench = with_java_25(OLD);
            bench.install("26.4.1");
            a_new_build_comes(&bench);
            let program = format!("/java/{NEW}/{}", java_files(NEW)[0].0);
            match what {
                "the list of all" => bench.server.serve("/v/java", [Answer::file("{")]),
                "a file" => bench
                    .server
                    .serve(&program, [Answer::file("something else")]),
                _ => {
                    // A part of the game has to come as well, which the older Java does not hinder.
                    fs::remove_file(bench.in_the_store("versions/26.4.1/26.4.1.jar")).unwrap();
                    bench
                        .server
                        .serve("/java/new.json", [Answer::file(&*of_a_new_kind)]);
                    let build = json!({ "manifest": bench.file("/java/new.json", of_a_new_kind.as_bytes()),
                        "version": { "name": NEW, "released": "2026-12-20T12:10:47+00:00" } });
                    let list = json!({ platform: { EPSILON: [build] } }).to_string();
                    bench.server.serve("/v/java", [Answer::file(list)]);
                }
            }

            let ended = bench.install("26.4.1");

            assert_eq!(ended.state, TaskState::Finished, "{what}");
            let program = java_of(&bench, EPSILON).unwrap();
            assert!(program.starts_with(bench.java_home(EPSILON, OLD)), "{what}");
            assert!(
                crate::install::is_whole(&bench.folder.path().join("data"), "26.4.1"),
                "{what}"
            );
            let logged = bench.log();
            let line = "the Java 25.0.5.1-1 of before is used: ";
            assert!(logged.iter().any(|one| one.starts_with(line)), "{logged:?}");
        }
    }

    #[test]
    fn without_a_java_the_install_says_why() {
        for gone in ["/v/java".to_owned(), format!("/java/{OLD}.json")] {
            let bench = with_java_25(OLD);
            bench.server.serve(&gone, [Answer::status(404)]);

            let failed = bench.install("26.4.1");

            assert_eq!(failure(&failed).code, ErrorCode::Unavailable, "{gone}");
        }
        // The one of before is of no use when a part of the game is missing as well.
        let bench = with_java_25(OLD);
        bench.install("26.4.1");
        a_new_build_comes(&bench);
        fs::remove_file(bench.in_the_store("versions/26.4.1/26.4.1.jar")).unwrap();
        bench.server.serve("/client.jar", [Answer::status(404)]);
        let failed = bench.install("26.4.1");
        assert_eq!(failure(&failed).code, ErrorCode::Unavailable);
    }

    #[test]
    fn the_player_sees_what_each_java_is_for() {
        let row = |version: &str, serves, installed| JavaRuntime {
            version: version.to_owned(),
            serves,
            installed,
        };
        let bench = with_java_25(OLD);
        let see = || overview(&root(&bench), &Computer::this());
        // Before the first install nobody has asked Mojang.
        assert_eq!(
            see(),
            [
                row("25", Serves::Since26_1, false),
                row("21", Serves::From1_20_5To1_21_11, false),
                row("17", Serves::From1_18To1_20_4, false),
                row("16", Serves::Only1_17, false),
                row("8", Serves::UpTo1_16_5, false),
            ]
        );

        bench.mojang_has_java(&[
            (EPSILON, OLD),
            ("java-runtime-alpha", "16.0.1.9.1"),
            ("java-runtime-beta", "17.0.20.1-1"),
            ("java-runtime-gamma", "17.0.21.1-1"),
        ]);
        bench.install("26.4.1");
        // Java 17 has several names, and one that is there counts. The last two are from the future, and one row says it all.
        let this = platforms(&Computer::this())[0];
        for (component, version) in [
            ("java-runtime-beta", "17.0.20.1-1"),
            ("java-runtime-omega", "29.0.1.1-1"),
            ("java-runtime-omega-snapshot", "29.0.1.1-1"),
        ] {
            let folder = folder_of(&root(&bench), component, this);
            fs::create_dir_all(&folder).unwrap();
            let build = Published {
                component: component.to_owned(),
                platform: this.to_owned(),
                version: version.to_owned(),
                url: String::new(),
                sha1: String::new(),
                size: 0,
            };
            store::write(&folder.join(INSTALLED), &build).unwrap();
        }
        let seen = bench.core.java_runtimes();
        assert_eq!(
            seen,
            [
                row("25.0.5", Serves::Since26_1, true),
                row("21", Serves::From1_20_5To1_21_11, false),
                row("17.0.20", Serves::From1_18To1_20_4, true),
                row("16.0.1", Serves::Only1_17, false),
                row("8", Serves::UpTo1_16_5, false),
                row("29.0.1", Serves::Others, true),
            ]
        );
    }

    #[test]
    fn installs_at_the_same_time_make_one_java() {
        let bench = with_java_25(OLD);
        bench.install("26.4.1");
        let root = root(&bench);
        let runtime = Runtime::installed(EPSILON, &Computer::this(), &root).unwrap();
        let hosts = ["127.0.0.1".to_owned()];
        for _ in 0..20 {
            fs::remove_file(runtime.folder.join(INSTALLED)).unwrap();

            std::thread::scope(|scope| {
                let installs: Vec<_> = (0..8)
                    .map(|_| scope.spawn(|| runtime.finish(&hosts)))
                    .collect();
                for install in installs {
                    install.join().unwrap().unwrap();
                }
            });

            let found = Runtime::installed(EPSILON, &Computer::this(), &root);
            assert_eq!(found.as_ref(), Some(&runtime));
        }
    }

    #[test]
    fn two_versions_with_the_same_java_share_it() {
        let bench = Bench::new();
        let games = [bench.game("1.16.5"), bench.game("1.8.9")];
        bench.mojang_describes(&games);
        bench.mojang_has_the_files();

        bench.install("1.16.5");
        bench.install("1.8.9");

        let program = &java_files(OLD_BUILD)[0].0;
        let at = format!("/java/{OLD_BUILD}/{program}");
        assert_eq!(bench.server.requests_for(&at).len(), 1);
        assert!(java_of(&bench, OLD_JAVA).is_ok());
    }

    fn file(url: &str, sha1: &str) -> Value {
        json!({ "type": "file", "downloads": { "raw": { "url": url, "sha1": sha1, "size": 7 } } })
    }

    #[test]
    fn a_list_of_files_that_makes_no_sense_is_refused() {
        const URL: &str = "https://piston-data.mojang.com/v1/objects/a/java";
        const SHA1: &str = "769d71b6231ebf0ea1ce4c31e67b3cce73cd8d08";
        let hosts = ["piston-data.mojang.com".to_owned()];
        let with = |path: &str, entry: Value| {
            let list = json!({ "files": { "bin/java": file(URL, SHA1), path: entry } });
            read(list.to_string().as_bytes(), "bin/java", &hosts)
        };
        let link = |target: &str| json!({ "type": "link", "target": target });

        let good = with("legal/java.compiler/LICENSE", link("../java.base/LICENSE")).unwrap();
        assert_eq!(good.links[0].1, "../java.base/LICENSE");
        assert!(with("lib/amd64/libjsig.so", link("../server/libjsig.so")).is_ok());
        assert!(with("man/ja", link("ja_JP.UTF-8")).is_ok());
        assert!(with("lib/deploy/splash@2x.gif", file(URL, SHA1)).is_ok());

        for (path, entry, fault) in [
            ("../evil", file(URL, SHA1), "is no path below a folder"),
            (
                "C:/evil",
                json!({ "type": "directory" }),
                "is no path below a folder",
            ),
            (
                "bin/java",
                file("https://example.org/java", SHA1),
                "is not on a server",
            ),
            ("bin/javaw", file(URL, "769d"), "has no SHA-1"),
            ("bin/javaw", json!({ "type": "socket" }), "unknown variant"),
            ("bin/javaw", link("../../evil"), "which is outside"),
            ("bin/javaw", link("/etc/passwd"), "which is outside"),
            ("bin/javaw", link("java/../../../evil"), "which is outside"),
            ("bin/javaw", link(".."), "which is outside"),
            ("bin/java", link("javaw"), "it has no bin/java"),
            // macOS takes the two names for one.
            ("BIN", link("lib"), "is below a link"),
        ] {
            let refused = with(path, entry).unwrap_err();
            assert!(refused.contains(fault), "{path}: {refused}");
        }
    }
}
