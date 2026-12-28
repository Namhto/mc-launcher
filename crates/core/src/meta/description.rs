//! The description of one version of the game: the file that says with which main class, libraries,
//! assets, Java and options the game starts. Mojang publishes one for every version. A mod loader adds
//! one of its own, which names the version it builds on in `inheritsFrom`.
//!
//! [`read`] takes a file as it came and says what of it was not understood. [`Description::over`] lays a
//! description over the one it inherits from, and [`Description::resolve`] says what of the whole counts
//! on one computer and for one launch. [`kept::describe`] does the first two with the files of the
//! shared store.

mod arguments;
mod fields;
pub(crate) mod kept;
mod library;
mod rules;
mod safe;

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use arguments::Argument;
pub(crate) use fields::cut;
use fields::{Fault, Fields, Reading};
use library::Part;
pub use rules::{Arch, Computer, Feature, Os};
pub(crate) use safe::{
    comes_from, is_device, is_file_name, is_name, is_part, is_path, is_path_with_spaces, sha1,
};

use crate::error::{Error, ErrorCode, Result};
use crate::text::say;

/// The Java of a version whose description names none, as Mojang's launcher has it.
const OLD_JAVA: (&str, u32) = ("jre-legacy", 8);

/// A file on a server, as a description gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Remote {
    pub url: String,
    /// 40 hexadecimal digits in small letters. Mojang gives it for every file, a mod loader for most.
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

/// The Java that a version runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Java {
    /// The name of the runtime in Mojang's list of them, such as "java-runtime-epsilon".
    pub component: String,
    pub major: u32,
}

/// The list of the sounds, languages and textures of a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndex {
    pub id: String,
    pub file: Remote,
    /// The size of everything that the list names.
    pub total_size: Option<u64>,
}

/// The game itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Client {
    /// The version whose file it is. For a version that a mod loader made it is Mojang's, so that both
    /// use the same file.
    pub version: String,
    pub file: Remote,
}

/// How the game is told to write its log, so that a launcher can read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Logging {
    /// The option for Java. `${path}` in it stands for the place of the file.
    pub argument: String,
    /// The name of the file.
    pub id: String,
    pub file: Remote,
}

/// A library for the class path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Library {
    /// As Maven writes it: "org.lwjgl:lwjgl:3.3.3".
    pub name: String,
    /// Where it goes below `shared/libraries`, with `/` between the folders.
    pub path: String,
    pub file: Remote,
}

/// Native code that is unpacked into a folder for one launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Native {
    pub name: String,
    pub path: String,
    pub file: Remote,
    /// What of it is not unpacked: the beginnings of the paths.
    pub exclude: Vec<String>,
}

/// A version of the game as its file describes it, for any computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    id: String,
    inherits_from: Option<String>,
    kind: Option<String>,
    main_class: Option<String>,
    java: Option<Java>,
    asset_index: Option<AssetIndex>,
    client: Option<Client>,
    logging: Option<Logging>,
    /// The libraries of each description that was laid over the next one, the uppermost first.
    libraries: Vec<Vec<library::Library>>,
    game: Game,
    /// `None` in a description from before 1.13, which leaves the options of Java to the launcher.
    jvm: Option<Vec<Argument>>,
    default_user_jvm: Vec<Argument>,
}

/// The options of the game.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Game {
    /// These are all of them, and not more of them for the description below. The one line of an old
    /// description is that.
    whole: bool,
    arguments: Vec<Argument>,
}

/// What a description says for one computer and one launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    /// The name of the version, also of one that a mod loader made: "fabric-loader-0.20.1-26.4.1".
    pub id: String,
    /// "release" or "snapshot", as the game shows it.
    pub kind: Option<String>,
    pub main_class: String,
    pub java: Java,
    pub asset_index: AssetIndex,
    pub client: Client,
    pub logging: Option<Logging>,
    /// The class path in its order, without the game itself.
    pub libraries: Vec<Library>,
    /// Only versions before 1.19 have any. Later ones unpack their native code by themselves.
    pub natives: Vec<Native>,
    /// The options of Java and of the game, in their order. What stands in `${...}` is filled in for a
    /// launch.
    pub jvm: Vec<String>,
    pub game: Vec<String>,
    /// What Mojang suggests for the options of Java that a player may change, such as the memory. Only
    /// versions from 26.1 on have any.
    pub default_user_jvm: Vec<String>,
}

/// What of a file was not understood.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Notes {
    /// The places, in the order of the alphabet. A file has 100 of them at most.
    pub places: Vec<String>,
    /// How many places more there were.
    pub more: usize,
}

/// Reads a description as it was published. The second part of the answer is what of the file was not
/// understood: the places of members that this launcher does not know, and of values in rules that it
/// does not know. Such a file is read without them. `hosts` are the servers that it may name.
pub(crate) fn read(
    bytes: &[u8],
    hosts: &[String],
) -> std::result::Result<(Description, Notes), Fault> {
    let file: Value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let reading = Reading::new(hosts);
    let description = Description::read(file, &reading)?;
    let more = reading.not_kept();
    let places = reading.into_notes();
    Ok((description, Notes { places, more }))
}

impl Description {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The version it builds on, when it is a layer of its own. `None` with all layers together.
    pub fn inherits_from(&self) -> Option<&str> {
        self.inherits_from.as_deref()
    }

    /// The libraries of this layer that nothing says how to check, as a mod loader's: where each one is
    /// in the list of the file, and where it comes from.
    pub(crate) fn unchecked_libraries(&self) -> Vec<(usize, String)> {
        let own = self.libraries.first().into_iter().flatten().enumerate();
        own.filter_map(|(at, library)| Some((at, library.unchecked()?)))
            .collect()
    }

    fn read(file: Value, reading: &Reading) -> std::result::Result<Self, Fault> {
        let mut file = Fields::of(file, "", reading)?;
        let id = name(&mut file, "id")?.ok_or_else(|| "id is missing".to_owned())?;
        let inherits_from = name(&mut file, "inheritsFrom")?;
        let java = match file.object("javaVersion")? {
            Some(mut java) => Some(Java {
                component: part(&mut java, "component")?,
                major: {
                    let major = java.needed_number("majorVersion")?;
                    let place = java.at("majorVersion");
                    u32::try_from(major).map_err(|_| format!("{place} is no version of Java"))?
                },
            }),
            None => None,
        };
        let asset_index = match file.object("assetIndex")? {
            Some(mut index) => Some(AssetIndex {
                id: part(&mut index, "id")?,
                file: Remote::read(&mut index)?,
                total_size: index.number("totalSize")?,
            }),
            None => None,
        };
        let client = match file.object("downloads")? {
            Some(mut downloads) => {
                let client = downloads.object("client")?;
                // The server, and the names of the classes before 26.1.
                downloads.aside(&[
                    "server",
                    "windows_server",
                    "client_mappings",
                    "server_mappings",
                ]);
                match client {
                    Some(mut client) => Some(Client {
                        version: id.clone(),
                        file: Remote::read(&mut client)?,
                    }),
                    None => None,
                }
            }
            None => None,
        };
        let logging = match file.object("logging")? {
            Some(mut logging) => match logging.object("client")? {
                Some(mut client) => {
                    let mut log_file = client.needed_object("file")?;
                    // Always "log4j2-xml".
                    client.aside(&["type"]);
                    Some(Logging {
                        argument: client.needed_text("argument")?,
                        id: part(&mut log_file, "id")?,
                        file: Remote::read(&mut log_file)?,
                    })
                }
                None => None,
            },
            None => None,
        };
        let libraries = file.list("libraries")?.into_iter();
        let libraries = libraries
            .map(|(at, library)| library::Library::read(library, &at, reading))
            .collect::<std::result::Result<_, _>>()?;

        let line = file.text("minecraftArguments")?;
        let (mut game, mut jvm, mut default_user_jvm) = (Game::default(), None, Vec::new());
        if let Some(mut listed) = file.object("arguments")? {
            game.arguments = arguments::read(listed.list("game")?, reading)?;
            // A mod loader that only adds libraries still writes both lists, empty. Without the list
            // the options of Java are left to whatever is below, and in the end to the launcher.
            if let Some(options) = listed.list_if_there("jvm")? {
                jvm = Some(arguments::read(options, reading)?);
            }
            default_user_jvm = arguments::read(listed.list("default-user-jvm")?, reading)?;
        } else if let Some(line) = line {
            game = Game {
                whole: true,
                arguments: arguments::of_a_line(&line),
            };
        }
        // When it was made, the oldest launcher that can start it, whether it has the chat reports, and
        // the name of the asset index once more.
        file.aside(&[
            "time",
            "releaseTime",
            "minimumLauncherVersion",
            "complianceLevel",
            "assets",
        ]);
        Ok(Self {
            id,
            inherits_from,
            kind: file.text("type")?,
            main_class: file.text("mainClass")?,
            java,
            asset_index,
            client,
            logging,
            libraries: vec![libraries],
            game,
            jvm,
            default_user_jvm,
        })
    }

    /// This description laid over the one it inherits from: what it says counts, and for the rest the
    /// one below. Its libraries come first on the class path; which of them replace one from below is
    /// decided for a computer, in `resolve`. Its options follow those from below, unless it has the
    /// one line of an old description, which stands for all options of the game.
    pub(crate) fn over(self, below: Description) -> Description {
        let mut libraries = self.libraries;
        libraries.extend(below.libraries);

        let game = if self.game.whole {
            self.game
        } else {
            let mut arguments = below.game.arguments;
            arguments.extend(self.game.arguments);
            Game {
                whole: below.game.whole,
                arguments,
            }
        };
        let jvm = match (below.jvm, self.jvm) {
            (below, None) => below,
            (below, Some(mine)) => {
                // An old description below leaves them to the launcher, so they are spelled out now.
                let mut arguments = below.unwrap_or_else(arguments::of_java_before_1_13);
                arguments.extend(mine);
                Some(arguments)
            }
        };
        Description {
            id: self.id,
            inherits_from: below.inherits_from,
            kind: self.kind.or(below.kind),
            main_class: self.main_class.or(below.main_class),
            java: self.java.or(below.java),
            asset_index: self.asset_index.or(below.asset_index),
            client: self.client.or(below.client),
            logging: self.logging.or(below.logging),
            libraries,
            game,
            jvm,
            default_user_jvm: if self.default_user_jvm.is_empty() {
                below.default_user_jvm
            } else {
                self.default_user_jvm
            },
        }
    }

    /// What the description says for this computer and a launch with these features. It has to be whole:
    /// one that inherits is laid over the one below first.
    pub fn resolve(&self, on: &Computer, features: &[Feature]) -> Result<Resolved> {
        let faulty = |fault: Fault| unreadable(&self.id, fault);
        if let Some(below) = &self.inherits_from {
            return Err(Error::new(
                ErrorCode::Internal,
                say("task.broken"),
                format!("the description of {} was not laid over {below}", self.id),
            ));
        }
        let missing = |what: &str| faulty(format!("{what} is missing"));

        let (mut libraries, mut natives) = (Vec::new(), Vec::new());
        // A library that a description above has for this computer replaces the same one from below,
        // in whatever version. One that its rules leave out here replaces nothing.
        let mut from_above = HashSet::new();
        for layer in &self.libraries {
            let mut from_here = Vec::new();
            for library in layer {
                if from_above.contains(&library.key()) {
                    continue;
                }
                match library.on(on, features).map_err(faulty)? {
                    Some(Part::ForTheClassPath(library)) => libraries.push(library),
                    Some(Part::Native(native)) => natives.push(native),
                    None => continue,
                }
                from_here.push(library.key());
            }
            from_above.extend(from_here);
        }
        let that_count = |arguments: &[Argument]| arguments::that_count(arguments, on, features);
        Ok(Resolved {
            id: self.id.clone(),
            kind: self.kind.clone(),
            main_class: self
                .main_class
                .clone()
                .ok_or_else(|| missing("mainClass"))?,
            java: self.java.clone().unwrap_or_else(|| Java {
                component: OLD_JAVA.0.to_owned(),
                major: OLD_JAVA.1,
            }),
            asset_index: self
                .asset_index
                .clone()
                .ok_or_else(|| missing("assetIndex"))?,
            client: self
                .client
                .clone()
                .ok_or_else(|| missing("downloads.client"))?,
            logging: self.logging.clone(),
            libraries,
            natives,
            jvm: match &self.jvm {
                Some(jvm) => that_count(jvm),
                None => that_count(&arguments::of_java_before_1_13()),
            },
            game: that_count(&self.game.arguments),
            default_user_jvm: that_count(&self.default_user_jvm),
        })
    }
}

/// A member that becomes the name of a folder: the ID of a version.
fn name(file: &mut Fields, key: &str) -> std::result::Result<Option<String>, Fault> {
    let name = file.text(key)?;
    match name {
        Some(name) if !is_name(&name) => Err(not_a_name(&file.at(key), &name)),
        name => Ok(name),
    }
}

/// A member that becomes the name of a file or a folder, and has no space in it.
fn part(file: &mut Fields, key: &str) -> std::result::Result<String, Fault> {
    let name = file.needed_text(key)?;
    if is_part(&name) {
        Ok(name)
    } else {
        Err(not_a_name(&file.at(key), &name))
    }
}

fn not_a_name(at: &str, name: &str) -> Fault {
    let shown = fields::cut(name);
    format!("{at}: {shown:?} cannot be the name of a file or a folder")
}

/// The files of a version say something that this launcher cannot work with. `fault` is for the log.
pub(crate) fn unreadable(id: &str, fault: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::WrongContent,
        say("version.unreadable"),
        format!("the description of {id}: {fault}"),
    )
}

#[cfg(test)]
mod tests;
