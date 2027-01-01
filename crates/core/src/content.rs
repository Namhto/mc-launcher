//! What can be put into an instance, and the places on the internet that have it: mods, modpacks, resource
//! packs, shader packs and data packs. Whoever needs some asks a [`Source`]; Modrinth is the only one so far.

pub(crate) mod about;
pub(crate) mod add;
pub mod change;
pub mod choose;
pub mod faults;
pub(crate) mod folder;
pub mod icons;
pub(crate) mod in_worlds;
pub mod iris;
pub(crate) mod left;
pub(crate) mod lock;
pub mod modrinth;
pub mod mods;
pub mod packs;
pub(crate) mod picture;
pub mod plan;
pub mod portable;
mod recent;
pub(crate) mod resolve;
pub(crate) mod there;
pub mod update;
pub(crate) mod version;

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::task::JoinSet;

use crate::error::{Error, ErrorCode, Result};
use crate::loader::LoaderKind;
use crate::net::{Download, Expected};
use crate::text::say;

/// How many a page of what was found has at most. The UI has it from the bindings.
pub const FOUND_ON_A_PAGE: u32 = 10;

/// For how many seconds an answer of Modrinth holds. A new build is no hurry, and going back to a list should not take a
/// moment.
pub const MODRINTH_HOLDS: u32 = 5 * 60;

/// How much of what the player types is looked for. An address has no room for a whole book.
const LONGEST_WORDS: usize = 100;

/// Where the sources are asked.
#[derive(Debug, Clone)]
pub struct Services {
    pub modrinth: String,
    /// The servers that files and icons may come from. A build with a file on another one is not used.
    pub hosts: Vec<String>,
    /// How long the player waits for an answer.
    pub patience: Duration,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            modrinth: "https://api.modrinth.com/v2".into(),
            hosts: vec!["cdn.modrinth.com".into()],
            patience: Duration::from_secs(20),
        }
    }
}

/// A source, as files name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceId {
    Modrinth,
}

impl SourceId {
    /// Whether a text can be an ID here, of a project or of a build. It becomes a part of an address, and of files that
    /// the launcher keeps.
    pub(crate) fn has_id(self, text: &str) -> bool {
        match self {
            Self::Modrinth => modrinth::is_id(text),
        }
    }

    /// Whether a text can be the name in the address of a page here.
    pub(crate) fn has_slug(self, text: &str) -> bool {
        match self {
            Self::Modrinth => modrinth::is_slug(text),
        }
    }
}

/// What a project is, or is wanted as: some are a mod and a data pack at once. Files name it as in
/// `data-model.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase", rename = "ContentKind")]
pub enum Kind {
    Mod,
    Modpack,
    ResourcePack,
    /// One for Iris.
    ShaderPack,
    DataPack,
}

/// What a build has to be for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fits {
    pub kind: Kind,
    /// A version of the game, or any.
    pub game: Option<String>,
    /// The loader of the mods, or any. Packs run without one, and nothing is asked about it for them.
    pub loader: Option<LoaderKind>,
}

impl Fits {
    /// Whether a build is for the version of the game.
    pub(crate) fn has_game(&self, build: &Build) -> bool {
        let mut game = self.game.iter();
        game.all(|game| build.games.contains(game))
    }
}

/// What comes first in a search. Relevance is how well something fits the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    #[default]
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    pub words: String,
    pub fits: Fits,
    /// Groups of the names that the source has for them. A project has to be in one of each group that has any.
    pub categories: Vec<Vec<String>>,
    /// The IDs of projects that are not wanted.
    pub without: Vec<String>,
    /// The IDs of the only ones that are, when there are any.
    pub among: Vec<String>,
    pub order: Order,
    /// How many are passed over, and how many are given, 100 at most.
    pub skip: u32,
    pub take: u32,
}

/// One page of what was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub projects: Vec<Project>,
    /// How many there are on all pages.
    pub total: u32,
}

/// A project as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// It never changes, unlike the name.
    pub id: String,
    /// The name in the address of its page. It is safe there, and in a file that a person reads.
    pub slug: String,
    pub name: String,
    /// One line about it.
    pub summary: String,
    /// The address of its picture, over https and on a server of the source.
    pub icon: Option<String>,
    pub downloads: u64,
    pub categories: Vec<String>,
}

/// A project with all that is known about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    pub project: Project,
    /// What its authors wrote about it, as Markdown.
    pub about: String,
    /// The versions of the game that any of its builds is for.
    pub games: Vec<String>,
    /// When it changed last, in seconds since 1970.
    pub updated: i64,
}

/// How finished a build is, the least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Alpha,
    Beta,
    Release,
}

/// One version of a project, with the file that is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub id: String,
    /// The ID of its project.
    pub project: String,
    /// Its version, in whatever form its authors write one.
    pub version: String,
    pub stage: Stage,
    /// In seconds since 1970.
    pub published: i64,
    pub games: Vec<String>,
    pub file: BuildFile,
    /// Whether that is what is installed of it, and not one that is there beside it.
    pub is_main: bool,
    pub needs: Vec<Dependency>,
}

/// A file that can be fetched. Its name is safe as the name of a file, and its server is one that the
/// launcher fetches from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildFile {
    pub name: String,
    pub address: String,
    pub size: u64,
    pub sha1: String,
    pub sha512: String,
}

impl BuildFile {
    /// The download into a folder. The file has to have both of its hashes.
    pub fn into_folder(&self, folder: &Path) -> Result<Download> {
        Ok(Download {
            url: self.address.clone(),
            target: folder.join(&self.name),
            expected: Expected::both(self.size, &self.sha1, &self.sha512)?,
        })
    }
}

/// What a build says about another project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub kind: DependencyKind,
    /// At least one of the two is there: the project, or one build of it.
    pub project: Option<String>,
    pub build: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyKind {
    Required,
    Optional,
    /// It does not run together with it.
    Incompatible,
    /// It is in the file already.
    Embedded,
}

/// What a source answers, once it is there.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// A place that has mods and packs. All of it runs inside a tokio runtime. What a source sends is the
/// words of somebody else: an implementation gives only IDs, names and addresses that are safe to use,
/// and leaves out what it cannot read, so that the player still has the rest.
pub trait Source: Send + Sync {
    fn id(&self) -> SourceId;

    /// The next questions are asked, also when their answers from a moment ago are still there.
    fn forget(&self) {}

    fn search<'a>(&'a self, search: &'a Search) -> Answer<'a, Found>;

    /// All about a project, by its ID, or nothing when it is gone.
    fn project<'a>(&'a self, id: &'a str) -> Answer<'a, Option<Details>>;

    /// Those of these projects that it has told about before, without asking again.
    fn told_about(&self, _projects: &[String]) -> HashMap<String, Project> {
        HashMap::new()
    }

    /// These projects, by their IDs. One that is gone is left out.
    fn projects_of<'a>(&'a self, projects: &'a [String]) -> Answer<'a, HashMap<String, Project>>;

    /// The builds of a project that fit, the newest first, or nothing when the project is gone.
    fn builds<'a>(&'a self, project: &'a str, fits: &'a Fits) -> Answer<'a, Option<Vec<Build>>>;

    /// The builds of a mod for any of these versions of the game, the newest first, or nothing when it is gone. There
    /// can be some for other versions among them.
    fn builds_for<'a>(
        &'a self,
        project: &'a str,
        loader: LoaderKind,
        games: &'a [String],
    ) -> Answer<'a, Option<Vec<Build>>>;

    /// One build, by its ID, or nothing when it is gone.
    fn build<'a>(&'a self, id: &'a str) -> Answer<'a, Option<Build>>;

    /// Which builds these files are, by their SHA-512 in small letters, each with that very file. One that the
    /// source does not know is left out.
    fn builds_of<'a>(&'a self, sha512: &'a [String]) -> Answer<'a, HashMap<String, Build>>;

    /// The newest build that fits, for each of these files, by their SHA-512 in small letters. It can be
    /// the same one. A file that the source does not know, or has no such build for, is left out. None is
    /// less finished than `least`.
    fn newest_of<'a>(
        &'a self,
        sha512: &'a [String],
        fits: &'a Fits,
        least: Stage,
    ) -> Answer<'a, HashMap<String, Build>>;
}

/// Asks a question about each of these, all at the same time, and gives the answers in the same order. When one
/// fails, the others end with it.
pub(crate) async fn side_by_side<T, U, F>(all: Vec<T>, ask: impl Fn(T) -> F) -> Result<Vec<U>>
where
    U: Send + 'static,
    F: Future<Output = Result<U>> + Send + 'static,
{
    let mut asked = JoinSet::new();
    for (at, one) in all.into_iter().enumerate() {
        let answer = ask(one);
        asked.spawn(async move { (at, answer.await) });
    }
    let mut answers = Vec::new();
    while let Some(answer) = asked.join_next().await {
        let (at, answer) = answer.map_err(|error| {
            let detail = format!("asking a source about several things: {error}");
            Error::new(ErrorCode::Internal, say("task.broken"), detail)
        })?;
        answers.push((at, answer?));
    }
    answers.sort_by_key(|(at, _)| *at);
    Ok(answers.into_iter().map(|(_, answer)| answer).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_name_the_kinds_as_the_documents_do() {
        let kinds = [
            Kind::Mod,
            Kind::Modpack,
            Kind::ResourcePack,
            Kind::ShaderPack,
            Kind::DataPack,
        ];
        let names = r#"["mod","modpack","resourcepack","shaderpack","datapack"]"#;

        assert_eq!(serde_json::to_string(&kinds).unwrap(), names);
        assert_eq!(
            serde_json::to_string(&SourceId::Modrinth).unwrap(),
            r#""modrinth""#
        );
    }
}
