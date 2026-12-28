//! One library of a description. Descriptions write a library in three ways: Mojang lists each file with
//! its address, size and hash; before 1.19 it also says which of the files is native code for which
//! system; and a mod loader names a Maven server, on which the file is found by the name of the library.

use std::collections::BTreeMap;

use serde_json::Value;

use super::fields::{self, Fault, Fields, Reading};
use super::rules::{self, Computer, Feature, Os, Rule};
use super::{Native, Remote, safe};

/// Where a library comes from that names no server: Mojang's own.
const MOJANGS_LIBRARIES: &str = "https://libraries.minecraft.net/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Library {
    name: String,
    coordinate: Coordinate,
    rules: Vec<Rule>,
    files: Files,
    /// Which native code belongs to which system, in a description that says it this way. Such a library
    /// is unpacked for a launch and is not on the class path. `${arch}` in a name stands for 32 or 64.
    natives: Option<Vec<(Os, String)>>,
    /// What of the native code is not unpacked: the beginnings of the paths.
    exclude: Vec<String>,
}

/// A file of a library: where it goes below `shared/libraries`, and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct File {
    path: String,
    remote: Remote,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Files {
    /// Each file with its address, size and hash.
    Listed {
        artifact: Option<File>,
        /// The other files of the library by their names, the native code among them.
        classifiers: BTreeMap<String, File>,
    },
    /// On a Maven server below this address. The hash and the size, when there are any, are those of
    /// the library itself.
    Maven {
        base: String,
        sha1: Option<String>,
        size: Option<u64>,
    },
}

/// What a computer needs of a library.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Part {
    ForTheClassPath(super::Library),
    Native(Native),
}

impl Library {
    pub fn read(entry: Value, at: &str, reading: &Reading) -> Result<Self, Fault> {
        let mut library = Fields::of(entry, at, reading)?;
        let name = library.needed_text("name")?;
        let coordinate = Coordinate::parse(&name).ok_or_else(|| {
            let place = library.at("name");
            format!("{place}: {:?} is no name of a library", fields::cut(&name))
        })?;
        let rules = rules::read(library.list("rules")?, reading)?;
        let natives = match library.object("natives")? {
            Some(natives) => Some(natives_by_system(natives)?),
            None => None,
        };
        let exclude = match library.object("extract")? {
            Some(mut extract) => extract.texts("exclude")?,
            None => Vec::new(),
        };
        let files = match library.object("downloads")? {
            Some(mut downloads) => Files::Listed {
                artifact: downloads.object("artifact")?.map(File::read).transpose()?,
                classifiers: match downloads.object("classifiers")? {
                    Some(classifiers) => {
                        let classifiers = classifiers.rest().into_iter();
                        classifiers
                            .map(|(name, place, file)| {
                                let file = Fields::of(file, &place, reading)?;
                                Ok((name, File::read(file)?))
                            })
                            .collect::<Result<_, Fault>>()?
                    }
                    None => BTreeMap::new(),
                },
            },
            None => {
                let base = library.text("url")?;
                let base = base.unwrap_or_else(|| MOJANGS_LIBRARIES.to_owned());
                let mut base = reading.address(base, &library.at("url"))?;
                if !base.ends_with('/') {
                    base.push('/');
                }
                Files::Maven {
                    base,
                    sha1: library
                        .text("sha1")?
                        .map(|sha1| sha1_at(&sha1, &library.at("sha1")))
                        .transpose()?,
                    size: library.number("size")?,
                }
            }
        };
        // Other hashes of the same file, which a mod loader gives.
        library.aside(&["md5", "sha256", "sha512"]);
        Ok(Self {
            name,
            coordinate,
            rules,
            files,
            natives,
            exclude,
        })
    }

    /// What this computer needs of the library: nothing, a file for the class path, or native code to
    /// unpack.
    pub fn on(&self, on: &Computer, features: &[Feature]) -> Result<Option<Part>, Fault> {
        if !rules::allow(&self.rules, on, features) {
            return Ok(None);
        }
        let Some(natives) = &self.natives else {
            let file = self.file(None);
            return Ok(file.map(|File { path, remote }| {
                Part::ForTheClassPath(super::Library {
                    name: self.name.clone(),
                    path,
                    file: remote,
                })
            }));
        };
        let Some((_, named)) = natives.iter().find(|(os, _)| *os == on.os) else {
            return Ok(None);
        };
        let classifier = named.replace("${arch}", on.arch.bits());
        let File { path, remote } = self.file(Some(&classifier)).ok_or_else(|| {
            let name = fields::cut(&self.name);
            format!("the library {name} has no native code {classifier:?}")
        })?;
        Ok(Some(Part::Native(Native {
            name: self.name.clone(),
            path,
            file: remote,
            exclude: self.exclude.clone(),
        })))
    }

    /// The address of a library that comes without a hash or without a size.
    pub fn unchecked(&self) -> Option<String> {
        let Remote { url, sha1, size } = self.file(None)?.remote;
        (sha1.is_none() || size.is_none()).then_some(url)
    }

    /// What makes two libraries the same one, in whatever version: the group, the artifact, the
    /// classifier and the kind of file.
    pub fn key(&self) -> (&str, &str, Option<&str>, &str) {
        self.coordinate.without_version()
    }

    fn file(&self, classifier: Option<&str>) -> Option<File> {
        match (&self.files, classifier) {
            (Files::Listed { artifact, .. }, None) => artifact.clone(),
            (Files::Listed { classifiers, .. }, Some(classifier)) => {
                classifiers.get(classifier).cloned()
            }
            (Files::Maven { base, sha1, size }, None) => {
                let path = self.coordinate.path(None);
                Some(File {
                    remote: Remote {
                        url: address(base, &path),
                        sha1: sha1.clone(),
                        size: *size,
                    },
                    path,
                })
            }
            (Files::Maven { base, .. }, Some(classifier)) => {
                let path = self.coordinate.path(Some(classifier));
                Some(File {
                    remote: Remote {
                        url: address(base, &path),
                        sha1: None,
                        size: None,
                    },
                    path,
                })
            }
        }
    }
}

/// The name of the native code for each system. A system that is not known is noted and left out.
fn natives_by_system(natives: Fields) -> Result<Vec<(Os, String)>, Fault> {
    let reading = natives.reading();
    let mut by_system = Vec::new();
    for (system, place, classifier) in natives.rest() {
        let classifier = fields::text(classifier, &place)?;
        // The name becomes part of the name of a file.
        if !safe::is_part(&classifier.replace("${arch}", "64")) {
            let shown = fields::cut(&classifier);
            return Err(format!("{place}: {shown:?} is no name of native code"));
        }
        match &*system {
            "windows" => by_system.push((Os::Windows, classifier)),
            "osx" => by_system.push((Os::MacOs, classifier)),
            "linux" => by_system.push((Os::Linux, classifier)),
            _ => reading.note(place),
        }
    }
    Ok(by_system)
}

impl File {
    fn read(mut file: Fields) -> Result<Self, Fault> {
        let path = file.needed_text("path")?;
        if !safe::is_path(&path) {
            let shown = fields::cut(&path);
            return Err(format!(
                "{}: {shown:?} is no path below the folder of the libraries",
                file.at("path")
            ));
        }
        Ok(Self {
            path,
            remote: Remote::read(&mut file)?,
        })
    }
}

impl Remote {
    /// A file that is listed with its address, its hash and its size, as Mojang lists every file.
    pub(super) fn read(file: &mut Fields) -> Result<Self, Fault> {
        let sha1 = file.needed_text("sha1")?;
        Ok(Self {
            url: file.needed_address("url")?,
            sha1: Some(sha1_at(&sha1, &file.at("sha1"))?),
            size: Some(file.needed_number("size")?),
        })
    }
}

fn sha1_at(text: &str, at: &str) -> Result<String, Fault> {
    safe::sha1(text).ok_or_else(|| format!("{at} is no SHA-1 of 40 hexadecimal digits"))
}

/// Where a Maven server has a file. A path has nothing else in it that an address cannot hold.
fn address(base: &str, path: &str) -> String {
    format!("{base}{}", path.replace(' ', "%20"))
}

/// The name of a library the way Maven writes it: `group:artifact:version`, then perhaps `:classifier`,
/// and perhaps `@extension` for a file that is no jar.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Coordinate {
    group: String,
    artifact: String,
    version: String,
    classifier: Option<String>,
    extension: String,
}

impl Coordinate {
    /// `None` for a name of another shape, or one with a part that cannot be the name of a file.
    fn parse(name: &str) -> Option<Self> {
        let (name, extension) = name.split_once('@').unwrap_or((name, "jar"));
        let parts: Vec<&str> = name.split(':').collect();
        let (group, artifact, version, classifier) = match parts[..] {
            [group, artifact, version] => (group, artifact, version, None),
            [group, artifact, version, classifier] => (group, artifact, version, Some(classifier)),
            _ => return None,
        };
        let of_the_file = [Some(artifact), classifier, Some(extension)];
        let safe = group.split('.').all(safe::is_part)
            && of_the_file.into_iter().flatten().all(safe::is_part)
            // Fabric has a library for each version of the game, and some of these have a space.
            && safe::is_name(version);
        safe.then(|| Self {
            group: group.to_owned(),
            artifact: artifact.to_owned(),
            version: version.to_owned(),
            classifier: classifier.map(str::to_owned),
            extension: extension.to_owned(),
        })
    }

    /// Where Maven keeps the file, with `/` between the folders. With a classifier it is that file of
    /// the library and not the library's own.
    fn path(&self, classifier: Option<&str>) -> String {
        let Self {
            group,
            artifact,
            version,
            extension,
            ..
        } = self;
        let folder = group.replace('.', "/");
        let classifier = match classifier.or(self.classifier.as_deref()) {
            Some(classifier) => format!("-{classifier}"),
            None => String::new(),
        };
        format!("{folder}/{artifact}/{version}/{artifact}-{version}{classifier}.{extension}")
    }

    fn without_version(&self) -> (&str, &str, Option<&str>, &str) {
        (
            &self.group,
            &self.artifact,
            self.classifier.as_deref(),
            &self.extension,
        )
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::rules::Arch;
    use super::*;

    const HOSTS: [&str; 2] = ["libraries.minecraft.net", "maven.fabricmc.net"];
    const SHA1: &str = "ada2141c0cc52ee8f5c48cd5fa4ce0e794f22236";

    fn on(os: Os, arch: Arch) -> Computer {
        Computer {
            os,
            arch,
            os_version: "10.0.26100".to_owned(),
        }
    }

    fn windows() -> Computer {
        on(Os::Windows, Arch::X64)
    }

    /// The library, or the fault, and what was not understood.
    fn library(entry: Value) -> (Result<Library, Fault>, Vec<String>) {
        let hosts = HOSTS.map(str::to_owned);
        let reading = Reading::new(&hosts);
        let library = Library::read(entry, "libraries[0]", &reading);
        (library, reading.into_notes())
    }

    fn understood(entry: Value) -> Library {
        let (library, notes) = library(entry);
        assert_eq!(notes, [""; 0]);
        library.unwrap()
    }

    fn listed(path: &str) -> Value {
        json!({ "path": path, "sha1": SHA1, "size": 7,
            "url": format!("https://libraries.minecraft.net/{path}") })
    }

    fn for_the_class_path(library: &Library, on: &Computer) -> Option<super::super::Library> {
        match library.on(on, &[]).unwrap() {
            Some(Part::ForTheClassPath(library)) => Some(library),
            Some(Part::Native(native)) => panic!("native code: {native:?}"),
            None => None,
        }
    }

    fn native(library: &Library, on: &Computer) -> Option<Native> {
        match library.on(on, &[]).unwrap() {
            Some(Part::Native(native)) => Some(native),
            Some(Part::ForTheClassPath(library)) => panic!("for the class path: {library:?}"),
            None => None,
        }
    }

    #[test]
    fn a_library_that_mojang_lists_is_the_file_with_its_address_hash_and_size() {
        let path = "com/mojang/blocklist/1.0.10/blocklist-1.0.10.jar";
        let library = understood(json!({ "name": "com.mojang:blocklist:1.0.10",
            "downloads": { "artifact": listed(path) } }));

        let file = for_the_class_path(&library, &windows()).unwrap();

        assert_eq!(file.name, "com.mojang:blocklist:1.0.10");
        assert_eq!(file.path, path);
        assert_eq!(
            file.file,
            Remote {
                url: format!("https://libraries.minecraft.net/{path}"),
                sha1: Some(SHA1.to_owned()),
                size: Some(7),
            }
        );
    }

    #[test]
    fn a_library_that_mojang_lists_goes_where_its_path_says_and_not_its_name() {
        let library = understood(json!({ "name": "a:b:1",
            "downloads": { "artifact": listed("other/place/c.jar") } }));

        let file = for_the_class_path(&library, &windows()).unwrap();

        assert_eq!(file.path, "other/place/c.jar");
    }

    #[test]
    fn a_library_with_rules_is_for_the_computers_they_allow() {
        let path = "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar";
        let library = understood(json!({ "name": "org.lwjgl:lwjgl:3.3.3:natives-windows",
            "rules": [{ "action": "allow", "os": { "name": "windows" } }],
            "downloads": { "artifact": listed(path) } }));

        assert_eq!(for_the_class_path(&library, &windows()).unwrap().path, path);
        assert_eq!(
            for_the_class_path(&library, &on(Os::Linux, Arch::X64)),
            None
        );
    }

    #[test]
    fn native_code_of_an_old_description_is_the_file_named_for_the_system() {
        let library = understood(json!({ "name": "org.lwjgl.lwjgl:lwjgl-platform:2.9.4",
            "natives": { "linux": "natives-linux", "osx": "natives-osx",
                "windows": "natives-windows" },
            "extract": { "exclude": ["META-INF/"] },
            "downloads": {
                "artifact": listed("org/lwjgl/lwjgl/lwjgl-platform/2.9.4/lwjgl-platform-2.9.4.jar"),
                "classifiers": {
                    "natives-linux": listed("a/b/1/b-1-natives-linux.jar"),
                    "natives-osx": listed("a/b/1/b-1-natives-osx.jar"),
                    "natives-windows": listed("a/b/1/b-1-natives-windows.jar"),
                } } }));

        for (os, path) in [
            (Os::Windows, "a/b/1/b-1-natives-windows.jar"),
            (Os::MacOs, "a/b/1/b-1-natives-osx.jar"),
            (Os::Linux, "a/b/1/b-1-natives-linux.jar"),
        ] {
            // Its own file is left aside: such a library is never on the class path.
            let native = native(&library, &on(os, Arch::X64)).unwrap();
            assert_eq!(native.path, path);
            assert_eq!(native.name, "org.lwjgl.lwjgl:lwjgl-platform:2.9.4");
            assert_eq!(native.exclude, ["META-INF/"]);
            assert_eq!(native.file.sha1.as_deref(), Some(SHA1));
        }
    }

    #[test]
    fn native_code_can_differ_by_the_bits_of_the_computer() {
        let library = understood(json!({ "name": "tv.twitch:twitch-platform:6.5",
            "rules": [{ "action": "allow" },
                { "action": "disallow", "os": { "name": "linux" } }],
            "natives": { "osx": "natives-osx", "windows": "natives-windows-${arch}" },
            "downloads": { "classifiers": {
                "natives-osx": listed("a/b/1/b-1-natives-osx.jar"),
                "natives-windows-32": listed("a/b/1/b-1-natives-windows-32.jar"),
                "natives-windows-64": listed("a/b/1/b-1-natives-windows-64.jar"),
            } } }));

        for (computer, path) in [
            (
                on(Os::Windows, Arch::X64),
                Some("a/b/1/b-1-natives-windows-64.jar"),
            ),
            (
                on(Os::Windows, Arch::X86),
                Some("a/b/1/b-1-natives-windows-32.jar"),
            ),
            (
                on(Os::Windows, Arch::Arm64),
                Some("a/b/1/b-1-natives-windows-64.jar"),
            ),
            (on(Os::MacOs, Arch::X64), Some("a/b/1/b-1-natives-osx.jar")),
            (on(Os::Linux, Arch::X64), None),
        ] {
            let native = native(&library, &computer);
            assert_eq!(native.map(|native| native.path).as_deref(), path);
        }
    }

    #[test]
    fn native_code_for_another_system_only_is_nothing_here() {
        let library = understood(json!({ "name": "ca.weblite:java-objc-bridge:1.0.0",
            "natives": { "osx": "natives-osx" },
            "downloads": { "classifiers": { "natives-osx": listed("a/b/1/b-1-natives-osx.jar") } } }));

        assert_eq!(native(&library, &windows()), None);
        assert!(native(&library, &on(Os::MacOs, Arch::X64)).is_some());
    }

    #[test]
    fn native_code_that_is_named_and_not_there_is_a_fault() {
        let library = understood(json!({ "name": "a:b:1",
            "natives": { "windows": "natives-windows" },
            "downloads": { "classifiers": {} } }));

        assert_eq!(
            library.on(&windows(), &[]).unwrap_err(),
            "the library a:b:1 has no native code \"natives-windows\""
        );

        // A group can have many parts, and the fault shows the beginning of them.
        let group = vec!["g"; 500].join(".");
        let library = understood(json!({ "name": format!("{group}:b:1"),
            "natives": { "windows": "natives-windows" },
            "downloads": { "classifiers": {} } }));
        assert_eq!(
            library.on(&windows(), &[]).unwrap_err(),
            format!(
                "the library {} has no native code \"natives-windows\"",
                &group[..200]
            )
        );
    }

    #[test]
    fn a_library_of_a_mod_loader_is_found_on_its_maven_server_by_its_name() {
        let with_hash = understood(json!({ "name": "org.ow2.asm:asm:9.10.1",
            "url": "https://maven.fabricmc.net/", "md5": "9cb7", "sha1": SHA1.to_uppercase(),
            "sha256": "ed82", "sha512": "8db6", "size": 126_151 }));
        let without = understood(json!({ "name": "net.fabricmc:fabric-loader:0.20.1",
            "url": "https://maven.fabricmc.net" }));

        assert_eq!(with_hash.unchecked(), None);
        // A hash alone is not enough: the size is checked before anything is fetched.
        for missing in ["size", "sha1"] {
            let mut library = json!({ "name": "org.ow2.asm:asm:9.10.1",
                "url": "https://maven.fabricmc.net/", "sha1": SHA1, "size": 126_151 });
            library.as_object_mut().unwrap().remove(missing);
            assert!(understood(library).unchecked().is_some(), "{missing}");
        }
        let file = for_the_class_path(&with_hash, &windows()).unwrap();
        assert_eq!(file.path, "org/ow2/asm/asm/9.10.1/asm-9.10.1.jar");
        assert_eq!(
            file.file,
            Remote {
                url: "https://maven.fabricmc.net/org/ow2/asm/asm/9.10.1/asm-9.10.1.jar".to_owned(),
                sha1: Some(SHA1.to_owned()),
                size: Some(126_151),
            }
        );
        let file = for_the_class_path(&without, &on(Os::Linux, Arch::Arm64)).unwrap();
        assert_eq!(
            file.file,
            Remote {
                url: "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.20.1/\
                      fabric-loader-0.20.1.jar"
                    .to_owned(),
                sha1: None,
                size: None,
            }
        );
    }

    #[test]
    fn a_library_with_only_a_name_comes_from_mojangs_server() {
        let library = understood(json!({ "name": "net.minecraft:launchwrapper:1.12" }));

        let file = for_the_class_path(&library, &windows()).unwrap();

        assert_eq!(
            file.file.url,
            "https://libraries.minecraft.net/net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar"
        );
        assert_eq!((file.file.sha1, file.file.size), (None, None));
    }

    #[test]
    fn native_code_without_a_list_of_files_is_found_by_its_name_as_well() {
        // The hash and the size are those of the library itself, and the native code is another file.
        let library = understood(json!({ "name": "org.lwjgl.lwjgl:lwjgl-platform:2.9.0",
            "sha1": SHA1, "size": 7,
            "natives": { "windows": "natives-windows-${arch}" },
            "extract": { "exclude": ["META-INF/"] } }));

        let native = native(&library, &on(Os::Windows, Arch::X86)).unwrap();

        assert_eq!((&native.file.sha1, native.file.size), (&None, None));
        assert_eq!(
            native.path,
            "org/lwjgl/lwjgl/lwjgl-platform/2.9.0/lwjgl-platform-2.9.0-natives-windows-32.jar"
        );
        assert_eq!(
            native.file.url,
            format!("https://libraries.minecraft.net/{}", native.path)
        );

        // The native code is named by the system, also for a library whose own name has a classifier.
        let library = understood(json!({ "name": "a:b:1:all",
            "natives": { "windows": "natives-windows" } }));
        let native = self::native(&library, &windows()).unwrap();
        assert_eq!(native.path, "a/b/1/b-1-natives-windows.jar");
    }

    #[test]
    fn a_library_that_lists_no_file_for_the_class_path_brings_nothing() {
        let library = understood(json!({ "name": "a:b:1", "downloads": {} }));

        assert_eq!(for_the_class_path(&library, &windows()), None);
    }

    #[test]
    fn a_name_can_have_a_classifier_and_another_ending() {
        for (name, path) in [
            ("a.b.c:d:1.0", "a/b/c/d/1.0/d-1.0.jar"),
            (
                "org.lwjgl:lwjgl:3.3.3:natives-windows-arm64",
                "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows-arm64.jar",
            ),
            ("a:b:1.0@zip", "a/b/1.0/b-1.0.zip"),
            ("a:b:1.0:sources@zip", "a/b/1.0/b-1.0-sources.zip"),
            (
                "net.fabricmc:intermediary:1.14 Pre-Release 5",
                "net/fabricmc/intermediary/1.14 Pre-Release 5/intermediary-1.14 Pre-Release 5.jar",
            ),
            (
                "net.fabricmc:sponge-mixin:0.17.5+mixin.0.8.7",
                "net/fabricmc/sponge-mixin/0.17.5+mixin.0.8.7/sponge-mixin-0.17.5+mixin.0.8.7.jar",
            ),
        ] {
            assert_eq!(Coordinate::parse(name).unwrap().path(None), path, "{name}");
        }
    }

    /// Mojang gives the path of each file. The launcher makes the path itself for a library of a mod
    /// loader, so it has to make the same one.
    #[test]
    fn the_path_made_from_a_name_is_the_one_that_mojang_gives_for_it() {
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mojang/versions");
        let mut compared = 0;
        for id in ["26.4.1", "1.21.11", "1.20.1", "1.16.5", "1.8.9"] {
            let file = std::fs::read(folder.join(format!("{id}.json"))).unwrap();
            let file: Value = serde_json::from_slice(&file).unwrap();
            for library in file["libraries"].as_array().unwrap() {
                let name = library["name"].as_str().unwrap();
                let coordinate = Coordinate::parse(name).expect(name);
                if let Some(path) = library["downloads"]["artifact"]["path"].as_str() {
                    assert_eq!(coordinate.path(None), path, "{name} in {id}");
                    compared += 1;
                }
                let classifiers = library["downloads"]["classifiers"].as_object();
                for (classifier, file) in classifiers.into_iter().flatten() {
                    let path = file["path"].as_str().unwrap();
                    assert_eq!(coordinate.path(Some(classifier)), path, "{name} in {id}");
                    compared += 1;
                }
            }
        }
        assert!(compared > 400, "{compared}");
    }

    #[test]
    fn a_name_that_would_leave_the_folder_of_the_libraries_is_refused() {
        for name in [
            "",
            "a",
            "a:b",
            "a:b:1:c:d",
            "..:b:1",
            "a:..:1",
            "a:b:..",
            "a/../..:b:1",
            "a:b/c:1",
            "a:b:1\\..\\..",
            "a:b:1:../x",
            "a:b:1@../x",
            "a..b:c:1",
            ".a:b:1",
            "a:b:1@",
            "a::1",
            "C:b:1:d:e",
            "a:nul:1",
            "a b:c:1",
            "a:b c:1",
            "a:b:1 ",
            "a:b:1:c d",
        ] {
            let (library, _) = library(json!({ "name": name }));
            assert_eq!(
                library.unwrap_err(),
                format!("libraries[0].name: {name:?} is no name of a library")
            );
        }
        // No more of a long one than is needed to find it.
        let (long, _) = library(json!({ "name": "a".repeat(5000) }));
        let shown = "a".repeat(200);
        assert_eq!(
            long.unwrap_err(),
            format!("libraries[0].name: {shown:?} is no name of a library")
        );
        let (long, _) =
            library(json!({ "name": "a:b:1", "natives": { "linux": "é".repeat(5000) } }));
        let shown = "é".repeat(200);
        assert_eq!(
            long.unwrap_err(),
            format!("libraries[0].natives.linux: {shown:?} is no name of native code")
        );
    }

    #[test]
    fn a_path_or_an_address_or_a_hash_that_cannot_be_right_is_refused() {
        let file = |path: &str, sha1: &str, url: &str| {
            json!({ "name": "a:b:1", "downloads": { "artifact":
                { "path": path, "sha1": sha1, "size": 1, "url": url } } })
        };
        let good = "https://libraries.minecraft.net/a/b/1/b-1.jar";
        for (entry, fault) in [
            (
                file("../../b-1.jar", SHA1, good),
                "libraries[0].downloads.artifact.path: \"../../b-1.jar\" is no path below the \
                 folder of the libraries",
            ),
            (
                file("C:/Windows/b-1.jar", SHA1, good),
                "libraries[0].downloads.artifact.path: \"C:/Windows/b-1.jar\" is no path below \
                 the folder of the libraries",
            ),
            (
                file("a/b/1/b-1.jar", "ada2", good),
                "libraries[0].downloads.artifact.sha1 is no SHA-1 of 40 hexadecimal digits",
            ),
            (
                file("a/b/1/b-1.jar", SHA1, "https://example.org/b-1.jar"),
                "libraries[0].downloads.artifact.url: \"https://example.org/b-1.jar\" is not on \
                 a server that game files come from",
            ),
            (
                json!({ "name": "a:b:1", "url": "https://example.org/maven/" }),
                "libraries[0].url: \"https://example.org/maven/\" is not on a server that game \
                 files come from",
            ),
            (
                json!({ "name": "a:b:1", "url": "https://maven.fabricmc.net/", "sha1": "ada2" }),
                "libraries[0].sha1 is no SHA-1 of 40 hexadecimal digits",
            ),
            (
                json!({ "name": "a:b:1", "natives": { "windows": "../${arch}" } }),
                "libraries[0].natives.windows: \"../${arch}\" is no name of native code",
            ),
            (
                json!({ "name": "a:b:1", "natives": { "windows": "natives windows" } }),
                "libraries[0].natives.windows: \"natives windows\" is no name of native code",
            ),
            (
                json!({ "name": "a:b:1", "downloads": { "artifact": { "path": "a/b/1/b-1.jar",
                    "sha1": SHA1, "url": good } } }),
                "libraries[0].downloads.artifact.size is missing",
            ),
            (json!({}), "libraries[0].name is missing"),
            (json!("a:b:1"), "libraries[0] is no object"),
        ] {
            let (library, _) = library(entry);
            assert_eq!(library.unwrap_err(), fault);
        }
    }

    #[test]
    fn what_a_library_has_that_is_not_known_is_noted() {
        let (library, notes) = library(json!({ "name": "a:b:1", "checksums": [],
            "natives": { "windows": "natives-windows", "haiku": "natives-haiku" },
            "downloads": { "artifact": {
                "path": "a/b/1/b-1.jar", "sha1": SHA1, "size": 1, "sha256": "ed82",
                "url": "https://libraries.minecraft.net/a/b/1/b-1.jar" },
                "mirrors": [] } }));

        assert!(library.is_ok());
        assert_eq!(
            notes,
            [
                "libraries[0].checksums",
                "libraries[0].downloads.artifact.sha256",
                "libraries[0].downloads.mirrors",
                "libraries[0].natives.haiku",
            ]
        );
    }

    #[test]
    fn two_versions_of_a_library_are_the_same_library_and_its_native_code_is_another() {
        let library = |name: &str| understood(json!({ "name": name }));

        let same = |one: &str, other: &str| library(one).key() == library(other).key();
        assert!(same("org.ow2.asm:asm:9.10.1", "org.ow2.asm:asm:9.6"));
        assert!(!same("org.ow2.asm:asm:9.6", "org.ow2.asm:asm-tree:9.6"));
        assert!(!same(
            "org.lwjgl:lwjgl:3.3.3",
            "org.lwjgl:lwjgl:3.3.3:natives-windows"
        ));
        assert!(!same("a.b:c:1", "a:b.c:1"));
        // The same name in another group, and another kind of file.
        assert!(!same("org.ow2.asm:asm:9.6", "org.example:asm:9.6"));
        assert!(!same("a:b:1", "a:b:1@zip"));
        assert!(same("a:b:1@zip", "a:b:2@zip"));
    }
}
