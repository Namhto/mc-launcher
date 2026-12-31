//! Modrinth, the source of mods and packs. Its API is open to everybody: it wants to know who asks, and no
//! more than 300 requests a minute.
//!
//! Every address of a question is made here of IDs and names that were looked at before. What comes back is
//! read piece by piece, and a piece that cannot be used is left out.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use reqwest::Url;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::time::timeout;

use super::recent::Recent;
use super::{
    Answer, Build, BuildFile, Dependency, DependencyKind, Details, Fits, Found, Kind,
    MODRINTH_HOLDS, Order, Project, Search, Services, Source, SourceId, Stage,
};
use crate::Outlet;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::loader::LoaderKind;
use crate::meta::description::{comes_from, cut, is_file_name, sha1};
use crate::net::address::with_query;
use crate::net::{Budget, Net};
use crate::text::fill;

const NAME: &str = "Modrinth";

/// How many requests go out in a minute. Modrinth allows 300, and those that were on their way for
/// different times may arrive closer together.
const PER_MINUTE: usize = 250;

const FRESH: Duration = Duration::from_secs(MODRINTH_HOLDS as u64);

/// How many bytes of answers are kept in memory. A page of a search has 13 KB, all builds of a large mod
/// 260 KB.
const KEPT: usize = 16 * 1024 * 1024;

/// The most that Modrinth gives on one page.
const LONGEST_PAGE: u32 = 100;

/// How many projects one question names. The address of the question has the ID of each.
const MOST_PROJECTS: usize = 100;

/// Longer than any ID of Modrinth, which has eight letters and digits.
const LONGEST_ID: usize = 64;

pub struct Modrinth {
    services: Services,
    net: Net,
    out: Arc<Outlet>,
    budget: Budget,
    recent: Recent,
    /// The projects of all these answers, by their IDs, and when Modrinth sent each.
    seen: Mutex<Seen>,
}

type Seen = HashMap<String, (Instant, Project)>;

impl Modrinth {
    pub(crate) fn new(services: Services, net: Net, out: Arc<Outlet>) -> Self {
        Self {
            services,
            net,
            out,
            budget: Budget::new(PER_MINUTE, Duration::from_secs(60)),
            recent: Recent::new(FRESH, KEPT),
            seen: Mutex::default(),
        }
    }

    /// The projects that an answer from a moment ago had. The answer to a search has the same name and icon of each as
    /// the one to a question about it, but its categories have the loaders among them.
    fn seen(&self) -> MutexGuard<'_, Seen> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.retain(|_, (when, _)| when.elapsed() < FRESH);
        seen
    }

    /// Reads the projects of an answer that came then, and remembers them.
    fn projects_in(&self, sent: Vec<Value>, when: Instant) -> Vec<Project> {
        let projects = self.usable("projects", sent, |one| self.project_of(one));
        let mut seen = self.seen();
        for project in &projects {
            // An answer that is read again from memory does not take the place of a newer one.
            if seen.get(&project.id).is_none_or(|(known, _)| *known < when) {
                seen.insert(project.id.clone(), (when, project.clone()));
            }
        }
        projects
    }

    /// What Modrinth answers. `read` gets nothing when Modrinth has no such thing. Only what it understands
    /// is kept for a while.
    async fn asked<T>(
        &self,
        address: &str,
        question: Option<&Value>,
        read: impl Fn(Option<&[u8]>) -> Result<T>,
    ) -> Result<T> {
        let (answer, _) = self.asked_when(address, question, read).await?;
        Ok(answer)
    }

    /// The same, and when Modrinth sent it.
    async fn asked_when<T>(
        &self,
        address: &str,
        question: Option<&Value>,
        read: impl Fn(Option<&[u8]>) -> Result<T>,
    ) -> Result<(T, Instant)> {
        let name = match question {
            None => address.to_owned(),
            Some(question) => format!("{address} {question}"),
        };
        // Two screens can ask the same at once.
        let turn = self.recent.turn(&name);
        // One that hangs holds nobody up for long. Who no longer waits lets go of the turn, and hears nothing from it.
        let turn = timeout(self.services.patience / 10, turn.lock_owned()).await;
        let mut turn = turn.ok();
        if let Some((when, body)) = self.recent.get(&name) {
            return Ok((read(body.as_ref().map(|body| &body[..]))?, when));
        }
        if let Some(error) = turn.as_deref().and_then(Option::as_ref) {
            return Err(error.clone());
        }
        let patience = self.services.patience;
        let body = self
            .net
            .look_up(address, question, &self.budget, patience)
            .await;
        let read = body.and_then(|body| Ok((read(body.as_deref())?, body)));
        let (answer, body) = read.inspect_err(|error| {
            if let Some(turn) = &mut turn {
                **turn = Some(error.clone());
            }
        })?;
        let when = Instant::now();
        self.recent.keep(name, body.map(Arc::new), when);
        Ok((answer, when))
    }

    /// The pieces of an answer that can be used. The log says how many could not.
    fn usable<T, U>(&self, what: &str, all: Vec<T>, read: impl Fn(T) -> Option<U>) -> Vec<U> {
        let count = all.len();
        let good: Vec<U> = all.into_iter().filter_map(read).collect();
        if good.len() < count {
            let left_out = count - good.len();
            let line = format!("{NAME}: {left_out} of {count} {what} cannot be used");
            self.out.log(LogLevel::Warning, line);
        }
        good
    }

    fn project_of(&self, sent: Value) -> Option<Project> {
        let sent: SentProject = serde_json::from_value(sent).ok()?;
        let hosts = &self.services.hosts;
        is_id(&sent.id).then(|| Project {
            // The ID leads to the page as well.
            slug: match is_slug(&sent.slug) {
                true => sent.slug,
                false => sent.id.clone(),
            },
            id: sent.id,
            name: sent.title,
            summary: sent.description,
            icon: sent.icon_url.filter(|icon| is_ours(icon, hosts)),
            downloads: sent.downloads,
            categories: sent.categories,
        })
    }

    /// The build with the file that is installed for this loader, or with the one that has this hash when it has such
    /// a one.
    fn build_of(&self, sent: Value, loader: Option<&str>, wanted: Option<&str>) -> Option<Build> {
        build_from(sent, loader, wanted, &self.services.hosts)
    }

    /// The builds of a project for a loader and for any of these versions of the game. Without any, all of them.
    async fn builds_in(
        &self,
        project: &str,
        loader: Option<&str>,
        games: &[String],
    ) -> Result<Option<Vec<Build>>> {
        if !is_id(project) {
            return Ok(None);
        }
        let loaders = loader.map(|loader| json!([loader]).to_string());
        let games = (!games.is_empty()).then(|| json!(games).to_string());
        // What has changed in each build is most of the answer, and nobody reads it here.
        let mut query = vec![("include_changelog", "false")];
        query.extend(loaders.as_deref().map(|loaders| ("loaders", loaders)));
        query.extend(games.as_deref().map(|games| ("game_versions", games)));
        let address = format!("{}/project/{project}/version", self.services.modrinth);
        let address = with_query(&address, &query);
        let read = |body: Option<&[u8]>| body.map(understood::<Vec<Value>>).transpose();
        let sent = self.asked(address.as_str(), None, read).await?;
        Ok(sent.map(|sent| {
            let mut builds =
                self.usable("builds", sent, |build| self.build_of(build, loader, None));
            builds.sort_by_key(|build| std::cmp::Reverse(build.published));
            builds
        }))
    }

    /// Builds by the hash of a file, as both questions about files answer them.
    async fn by_hash(
        &self,
        path: &str,
        loader: Option<&str>,
        question: Value,
    ) -> Result<HashMap<String, Build>> {
        let address = format!("{}/{path}", self.services.modrinth);
        // It answers with an empty list when it knows none of them.
        let read = |body: Option<&[u8]>| {
            understood::<HashMap<String, Value>>(body.ok_or_else(|| no_answer_at(path))?)
        };
        let sent = self.asked(&address, Some(&question), read).await?;
        let sent = sent.into_iter().collect();
        let builds = self.usable("builds", sent, |(hash, build)| {
            let hash = sha512(&hash)?;
            let build = self.build_of(build, loader, Some(&hash))?;
            Some((hash, build))
        });
        Ok(builds.into_iter().collect())
    }
}

impl Source for Modrinth {
    fn id(&self) -> SourceId {
        SourceId::Modrinth
    }

    fn forget(&self) {
        self.recent.forget();
        self.seen().clear();
    }

    fn search<'a>(&'a self, search: &'a Search) -> Answer<'a, Found> {
        Box::pin(async move {
            // For Modrinth, "none of them" would mean "any".
            if !search.among.is_empty() && !search.among.iter().any(|id| can_be_named(id)) {
                return Ok(Found {
                    projects: vec![],
                    total: 0,
                });
            }
            let take = search.take.min(LONGEST_PAGE);
            let address = with_query(
                &format!("{}/search", self.services.modrinth),
                &[
                    ("query", search.words.trim()),
                    ("facets", &facets(search)),
                    ("index", index(search.order)),
                    ("offset", &search.skip.to_string()),
                    ("limit", &take.to_string()),
                ],
            );
            let read = |body: Option<&[u8]>| {
                understood::<SentPage>(body.ok_or_else(|| no_answer_at("search"))?)
            };
            let (mut sent, when) = self.asked_when(address.as_str(), None, read).await?;
            // Whoever asked may have questions about each of them.
            sent.hits.truncate(take as usize);
            Ok(Found {
                projects: self.projects_in(sent.hits, when),
                total: sent.total_hits,
            })
        })
    }

    fn project<'a>(&'a self, id: &'a str) -> Answer<'a, Option<Details>> {
        Box::pin(async move {
            // Something else as an ID could make an address of another question.
            if !is_id(id) {
                return Ok(None);
            }
            let address = format!("{}/project/{id}", self.services.modrinth);
            let read = |body: &[u8]| {
                let more: SentDetails = understood(body)?;
                let project = self.project_of(understood(body)?);
                let project = project.ok_or_else(|| unreadable("the project makes no sense"))?;
                let updated = seconds(&more.updated);
                Ok(Details {
                    project,
                    about: more.body,
                    games: more.game_versions,
                    updated: updated.ok_or_else(|| unreadable("the project has no date"))?,
                })
            };
            let read = |body: Option<&[u8]>| body.map(read).transpose();
            self.asked(&address, None, read).await
        })
    }

    fn told_about(&self, projects: &[String]) -> HashMap<String, Project> {
        let seen = self.seen();
        let there = projects.iter().filter_map(|id| seen.get(id));
        there
            .map(|(_, one)| (one.id.clone(), one.clone()))
            .collect()
    }

    fn projects_of<'a>(&'a self, projects: &'a [String]) -> Answer<'a, HashMap<String, Project>> {
        Box::pin(async move {
            let mut known = self.told_about(projects);
            let missing = |id: &&String| is_id(id) && !known.contains_key(*id);
            let ids: Vec<&String> = projects.iter().filter(missing).collect();
            for ids in ids.chunks(MOST_PROJECTS) {
                let address = format!("{}/projects", self.services.modrinth);
                let address = with_query(&address, &[("ids", &json!(ids).to_string())]);
                let read = |body: Option<&[u8]>| {
                    understood::<Vec<Value>>(body.ok_or_else(|| no_answer_at("projects"))?)
                };
                let (sent, when) = self.asked_when(address.as_str(), None, read).await?;
                let found = self.projects_in(sent, when);
                known.extend(found.into_iter().map(|one| (one.id.clone(), one)));
            }
            Ok(known)
        })
    }

    fn builds<'a>(&'a self, project: &'a str, fits: &'a Fits) -> Answer<'a, Option<Vec<Build>>> {
        Box::pin(self.builds_in(project, loader_of_a_build(fits), fits.game.as_slice()))
    }

    fn builds_for<'a>(
        &'a self,
        project: &'a str,
        loader: LoaderKind,
        games: &'a [String],
    ) -> Answer<'a, Option<Vec<Build>>> {
        let loader = loader_for(Kind::Mod, Some(loader));
        Box::pin(self.builds_in(project, loader, games))
    }

    fn build<'a>(&'a self, id: &'a str) -> Answer<'a, Option<Build>> {
        Box::pin(async move {
            if !is_id(id) {
                return Ok(None);
            }
            let address = format!("{}/version/{id}", self.services.modrinth);
            let read = |body: Option<&[u8]>| body.map(understood::<Value>).transpose();
            let sent = self.asked(&address, None, read).await?;
            let builds = self.usable("builds", sent.into_iter().collect(), |one| {
                self.build_of(one, None, None)
            });
            Ok(builds.into_iter().next())
        })
    }

    fn builds_of<'a>(&'a self, sha512: &'a [String]) -> Answer<'a, HashMap<String, Build>> {
        Box::pin(async move {
            if sha512.is_empty() {
                return Ok(HashMap::new());
            }
            let question = json!({ "hashes": sha512, "algorithm": "sha512" });
            let mut builds = self.by_hash("version_files", None, question).await?;
            // A build without the file that was asked about says nothing about it.
            builds.retain(|hash, build| build.file.sha512 == *hash);
            Ok(builds)
        })
    }

    fn newest_of<'a>(
        &'a self,
        sha512: &'a [String],
        fits: &'a Fits,
        least: Stage,
    ) -> Answer<'a, HashMap<String, Build>> {
        Box::pin(async move {
            if sha512.is_empty() {
                return Ok(HashMap::new());
            }
            let stages = [Stage::Release, Stage::Beta, Stage::Alpha];
            let stages: Vec<Stage> = stages.into_iter().filter(|stage| *stage >= least).collect();
            let mut question = json!({
                "hashes": sha512,
                "algorithm": "sha512",
                "version_types": stages,
            });
            let loader = loader_of_a_build(fits);
            if let Some(loader) = loader {
                question["loaders"] = json!([loader]);
            }
            if let Some(game) = &fits.game {
                question["game_versions"] = json!([game]);
            }
            self.by_hash("version_files/update", loader, question).await
        })
    }
}

/// One entry of a search, or a project that was asked for alone. The two name the ID differently.
#[derive(Deserialize)]
struct SentProject {
    #[serde(alias = "project_id")]
    id: String,
    slug: String,
    title: String,
    description: String,
    icon_url: Option<String>,
    downloads: u64,
    #[serde(default)]
    categories: Vec<String>,
}

#[derive(Deserialize)]
struct SentDetails {
    #[serde(default)]
    body: String,
    game_versions: Vec<String>,
    updated: String,
}

#[derive(Deserialize)]
struct SentPage {
    hits: Vec<Value>,
    total_hits: u32,
}

/// A build, unless there is something in it that is not safe to use.
fn build_from(
    sent: Value,
    loader: Option<&str>,
    wanted: Option<&str>,
    hosts: &[String],
) -> Option<Build> {
    let sent: SentBuild = serde_json::from_value(sent).ok()?;
    let mut files = sent.files;
    // One build can be a data pack and a resource pack, each in a file of its own. The first is the main one. A build
    // that is only a resource pack can have more of them beside the main one, which add to it.
    let is_both = sent.loaders.iter().any(|one| one == "datapack");
    let is_pack = |file: &SentFile| {
        let kind = file.file_type.as_deref();
        kind.is_some_and(|kind| kind.ends_with("resource-pack"))
    };
    let pack = files.iter().position(is_pack).filter(|_| is_both);
    let asked = wanted.and_then(|asked| {
        let is_it = |file: &SentFile| file.hashes.sha512.eq_ignore_ascii_case(asked);
        files.iter().position(is_it)
    });
    let primary = files.iter().position(|file| file.primary).unwrap_or(0);
    let is_for_packs = loader == loader_for(Kind::ResourcePack, None);
    let main = pack.filter(|_| is_for_packs).unwrap_or(primary);
    let main = asked.unwrap_or(main);
    let is_main = main == primary || Some(main) == pack;
    let file = (main < files.len()).then(|| files.swap_remove(main))?;
    let is_safe = is_id(&sent.id)
        && is_id(&sent.project_id)
        && is_file_name(&file.filename)
        && is_ours(&file.url, hosts);
    if !is_safe {
        return None;
    }
    Some(Build {
        id: sent.id,
        project: sent.project_id,
        version: sent.version_number,
        stage: sent.version_type,
        published: seconds(&sent.date_published)?,
        games: sent.game_versions,
        file: BuildFile {
            name: file.filename,
            address: file.url,
            size: file.size,
            sha1: sha1(&file.hashes.sha1)?,
            sha512: sha512(&file.hashes.sha512)?,
        },
        is_main,
        needs: dependencies(sent.dependencies)?,
    })
}

/// The builds in an answer that was recorded.
#[cfg(test)]
pub(crate) fn recorded(sent: Vec<Value>) -> Vec<Build> {
    let hosts = Services::default().hosts;
    let builds = sent
        .into_iter()
        .map(|one| build_from(one, None, None, &hosts));
    builds.collect::<Option<_>>().expect("each can be used")
}

#[derive(Deserialize)]
struct SentBuild {
    id: String,
    project_id: String,
    version_number: String,
    version_type: Stage,
    date_published: String,
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    files: Vec<SentFile>,
    #[serde(default)]
    dependencies: Vec<SentDependency>,
}

#[derive(Deserialize)]
struct SentFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    /// What it is when it is another one than the main file.
    #[serde(default)]
    file_type: Option<String>,
    size: u64,
    hashes: SentHashes,
}

#[derive(Deserialize)]
struct SentHashes {
    sha1: String,
    sha512: String,
}

#[derive(Deserialize)]
struct SentDependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: SentKind,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum SentKind {
    Required,
    Optional,
    Incompatible,
    Embedded,
}

/// What a build says about others. One that names nothing but a file cannot be looked up, and is left out.
/// With an ID that is none the build is of no use: it may need what it means.
fn dependencies(sent: Vec<SentDependency>) -> Option<Vec<Dependency>> {
    let named = |one: &SentDependency| one.project_id.is_some() || one.version_id.is_some();
    let read = |one: SentDependency| {
        let mut ids = one.project_id.iter().chain(&one.version_id);
        let is_safe = ids.all(|id| is_id(id));
        is_safe.then(|| {
            let kind = match one.dependency_type {
                SentKind::Required => DependencyKind::Required,
                SentKind::Optional => DependencyKind::Optional,
                SentKind::Incompatible => DependencyKind::Incompatible,
                SentKind::Embedded => DependencyKind::Embedded,
            };
            Dependency {
                kind,
                project: one.project_id,
                build: one.version_id,
            }
        })
    };
    sent.into_iter().filter(named).map(read).collect()
}

/// How many projects a search names at most. They make an address of 40,000 signs, and Modrinth took one of that
/// length on 30 Dec 2026.
const MOST_NAMED: usize = 1000;

/// How long the ID of a project in a search can be. Those of Modrinth have 8 signs, and an address has an end.
const LONGEST_NAMED: usize = 16;

fn can_be_named(id: &str) -> bool {
    is_id(id) && id.len() <= LONGEST_NAMED
}

/// The filters of a search: a project has to fit one of each group.
fn facets(search: &Search) -> String {
    let Fits { kind, game, loader } = &search.fits;
    let of_kind = match kind {
        Kind::Mod => "mod",
        Kind::Modpack => "modpack",
        Kind::ResourcePack => "resourcepack",
        Kind::ShaderPack => "shader",
        Kind::DataPack => "datapack",
    };
    let mut all = vec![vec![format!("project_type:{of_kind}")]];
    // The other two are found by their kind alone.
    if matches!(kind, Kind::Mod | Kind::Modpack | Kind::ShaderPack) {
        let loader = loader_for(*kind, *loader);
        all.extend(loader.map(|loader| vec![format!("categories:{loader}")]));
    }
    all.extend(game.as_ref().map(|game| vec![format!("versions:{game}")]));
    let groups = search.categories.iter().filter(|group| !group.is_empty());
    let one_of = |group: &Vec<String>| {
        let names = group.iter().map(|name| format!("categories:{name}"));
        names.collect()
    };
    all.extend(groups.map(one_of));
    // Something else as an ID could be a filter of another kind.
    let known = |ids: &[String]| -> Vec<String> {
        let ids = ids.iter().filter(|id| can_be_named(id)).take(MOST_NAMED);
        ids.cloned().collect()
    };
    let without = known(&search.without).into_iter();
    all.extend(without.map(|id| vec![format!("project_id!={id}")]));
    if !search.among.is_empty() {
        let among = known(&search.among).into_iter();
        all.push(among.map(|id| format!("project_id:{id}")).collect());
    }
    json!(all).to_string()
}

fn index(order: Order) -> &'static str {
    match order {
        Order::Relevance => "relevance",
        Order::Downloads => "downloads",
        Order::Follows => "follows",
        Order::Newest => "newest",
        Order::Updated => "updated",
    }
}

fn loader_of_a_build(fits: &Fits) -> Option<&'static str> {
    loader_for(fits.kind, fits.loader)
}

/// What Modrinth calls the loader of a build. Packs have one there as well, which tells the builds of a
/// project apart that is a mod and a data pack at once.
fn loader_for(kind: Kind, loader: Option<LoaderKind>) -> Option<&'static str> {
    match kind {
        Kind::Mod | Kind::Modpack => loader.map(|loader| match loader {
            LoaderKind::Fabric => "fabric",
        }),
        Kind::ResourcePack => Some("minecraft"),
        Kind::ShaderPack => Some("iris"),
        Kind::DataPack => Some("datapack"),
    }
}

/// The page of a mod or a pack for the player to read. The ID leads there as well as the name in the address does, and
/// Modrinth goes on from there to the page of a pack.
pub(crate) fn page_of(project: &str) -> Option<String> {
    is_id(project).then(|| format!("https://modrinth.com/mod/{project}"))
}

/// Whether a text can be an ID: it becomes a part of an address, and of files that the launcher keeps.
pub(super) fn is_id(text: &str) -> bool {
    let plain = |sign: u8| sign.is_ascii_alphanumeric();
    (1..=LONGEST_ID).contains(&text.len()) && text.bytes().all(plain)
}

/// Whether a text can be the name in the address of a page. Modrinth allows a few more signs, which mean
/// something else in an address.
pub(super) fn is_slug(text: &str) -> bool {
    let plain = |sign: u8| sign.is_ascii_alphanumeric() || matches!(sign, b'-' | b'_');
    (1..=LONGEST_ID).contains(&text.len()) && text.bytes().all(plain)
}

/// Whether an address is one of Modrinth's own for files: over https, on one of its servers, and without a
/// user name. Only the server of a test is asked over plain http.
fn is_ours(address: &str, hosts: &[String]) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let host = url
        .host_str()
        .and_then(|host| host.parse::<Ipv4Addr>().ok());
    let is_local = host.is_some_and(|host| host.is_loopback());
    let is_plain = url.username().is_empty() && url.password().is_none();
    comes_from(address, hosts) && is_plain && (url.scheme() == "https" || is_local)
}

/// A SHA-512 as 128 hexadecimal digits, in small letters.
fn sha512(text: &str) -> Option<String> {
    let fits = text.len() == 128 && text.bytes().all(|digit| digit.is_ascii_hexdigit());
    fits.then(|| text.to_ascii_lowercase())
}

/// A moment as seconds since 1970.
fn seconds(date: &str) -> Option<i64> {
    let date = OffsetDateTime::parse(date, &Rfc3339).ok()?;
    Some(date.unix_timestamp())
}

fn understood<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|error| unreadable(&error.to_string()))
}

/// A question that always has an answer, about something that Modrinth says is not there.
fn no_answer_at(path: &str) -> Error {
    unreadable(&format!("there is no {path}"))
}

fn unreadable(fault: &str) -> Error {
    Error::new(
        ErrorCode::WrongContent,
        fill("content.unreadable", &[("service", NAME)]),
        format!("the answer of {NAME}: {}", cut(fault)),
    )
}

#[cfg(test)]
mod tests;
