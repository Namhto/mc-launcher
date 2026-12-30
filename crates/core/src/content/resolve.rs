//! Which builds come into an instance, for the mods that somebody wants: the best one of each, and those that they
//! need, through the whole chain. This is worked out from what the source has said and from the mods that are
//! there, without asking anybody: when something is not known yet, the answer is what to ask, and with the
//! answers it is worked out again from the beginning.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use super::lock::is_mod_name;
use super::plan::Present;
use super::{Build, DependencyKind, Fits, Source, Stage, side_by_side};
use crate::error::{Error, ErrorCode, Result};
use crate::signs::on_one_line;
use crate::text::say;

/// How many mods the source is asked about beside the wanted ones, at most. The largest chains there are have about
/// ten.
pub(crate) const MOST: usize = 64;

/// A mod that somebody wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    pub project: String,
    /// The one build that they want. When it does not fit, any other does.
    pub build: Option<String>,
}

impl Wanted {
    pub fn any_of(project: &str) -> Self {
        Self {
            project: project.to_owned(),
            build: None,
        }
    }
}

/// Something that only the source knows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Question {
    /// What a project is called, or that it is gone.
    Name(String),
    /// Which builds of a project fit.
    Builds(String),
    /// Whose build this is.
    Owner(String),
    /// Which versions of the game any build of a project for the loader is for.
    Games(String),
}

/// What the source has said so far. Whatever is gone has nothing.
#[derive(Debug, Default)]
pub(crate) struct Told {
    pub names: HashMap<String, Option<String>>,
    /// The newest first.
    pub builds: HashMap<String, Vec<Build>>,
    pub owners: HashMap<String, Option<String>>,
    pub games: HashMap<String, Vec<String>>,
}

/// How far it was worked out.
pub(crate) enum Worked<T> {
    Out(T),
    /// These have to be answered first.
    Asks(BTreeSet<Question>),
}

/// Works something out, and asks the source for what is missing until nothing is.
pub(crate) async fn with_answers<T>(
    source: &Arc<dyn Source>,
    fits: &Fits,
    work: impl Fn(&Told) -> Result<Worked<T>>,
) -> Result<T> {
    let mut told = Told::default();
    loop {
        match work(&told)? {
            Worked::Out(all) => return Ok(all),
            Worked::Asks(questions) => told.learn(source, fits, questions).await?,
        }
    }
}

enum Learnt {
    Builds(Vec<Build>),
    Owner(Option<String>),
    Games(Vec<String>),
}

impl Told {
    /// Asks all of these at the same time. Each has an answer then.
    async fn learn(
        &mut self,
        source: &Arc<dyn Source>,
        fits: &Fits,
        questions: BTreeSet<Question>,
    ) -> Result<()> {
        let (names, others): (Vec<_>, Vec<_>) = questions
            .into_iter()
            .partition(|one| matches!(one, Question::Name(_)));
        let names = names.into_iter().filter_map(|one| match one {
            Question::Name(project) => Some(project),
            _ => None,
        });
        let names: Vec<String> = names.collect();
        let answers = side_by_side(others, |question| {
            let (source, fits) = (Arc::clone(source), fits.clone());
            async move { Ok((answer(&*source, &fits, &question).await?, question)) }
        });
        let called = async {
            match names.is_empty() {
                true => Ok(HashMap::new()),
                false => source.projects_of(&names).await,
            }
        };
        let (answers, called) = tokio::try_join!(answers, called)?;
        for project in names {
            let name = called.get(&project).map(|one| on_one_line(&one.name));
            // The ID leads to its page, and is better than nothing.
            let name = name.map(|name| match name.is_empty() {
                true => project.clone(),
                false => name,
            });
            self.names.insert(project, name);
        }
        for (learnt, question) in answers {
            let (Question::Name(about)
            | Question::Builds(about)
            | Question::Owner(about)
            | Question::Games(about)) = question;
            match learnt {
                Learnt::Builds(builds) => {
                    self.builds.insert(about, builds);
                }
                Learnt::Owner(project) => {
                    self.owners.insert(about, project);
                }
                Learnt::Games(games) => {
                    self.games.insert(about, games);
                }
            }
        }
        Ok(())
    }
}

async fn answer(source: &dyn Source, fits: &Fits, question: &Question) -> Result<Learnt> {
    // The loader takes no other file for a mod.
    let is_mod = |build: &Build| is_mod_name(&build.file.name);
    Ok(match question {
        // Names are asked for all at once.
        Question::Name(_) => Learnt::Owner(None),
        Question::Builds(project) => {
            let builds = source.builds(project, fits).await?.unwrap_or_default();
            Learnt::Builds(builds.into_iter().filter(is_mod).collect())
        }
        Question::Owner(build) => {
            Learnt::Owner(source.build(build).await?.map(|build| build.project))
        }
        Question::Games(project) => {
            let any = Fits {
                game: None,
                ..fits.clone()
            };
            let builds = source.builds(project, &any).await?.unwrap_or_default();
            Learnt::Games(builds.into_iter().flat_map(|build| build.games).collect())
        }
    })
}

/// A mod that somebody needs: the project, or a build of it, or both.
struct Need {
    project: Option<String>,
    build: Option<String>,
    /// The project that needs it. One that is wanted is needed by nobody.
    by: Option<String>,
}

impl Need {
    fn wanted(one: &Wanted) -> Self {
        Self {
            project: Some(one.project.clone()),
            build: one.build.clone(),
            by: None,
        }
    }

    /// Its project, or nothing when the source does not have the build any more.
    fn project_in(&self, owners: &HashMap<String, Option<String>>) -> Option<String> {
        let of_build = || owners.get(self.build.as_ref()?)?.clone();
        self.project.clone().or_else(of_build)
    }
}

/// A mod that will be there.
pub(crate) struct Chosen {
    pub build: Build,
    pub from: From,
}

pub(crate) enum From {
    /// It is there already. The file is one that has to be turned on.
    Folder(Option<PathBuf>),
    /// It is fetched.
    Source {
        /// All builds that fit.
        all: Vec<Build>,
        named: NamedBy,
    },
}

/// Who chose the build that is fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NamedBy {
    Nobody,
    AMod,
    /// The one who wants the mod.
    Them,
}

/// What comes, and what is in the way.
pub(crate) struct Outcome {
    pub chosen: HashMap<String, Chosen>,
    /// The projects in the order they were found, which is the one that the player reads them in.
    pub found: Vec<String>,
    /// One comes after those that it needs. Each has the first that needs it beside it.
    pub order: Vec<(String, Option<String>)>,
    /// The projects that somebody needs and that cannot be had, each with the first that needs it.
    pub lacks: Vec<(String, String)>,
    /// Those that need a build which is gone.
    pub gone: Vec<String>,
    /// Two each that do not go together.
    pub against: BTreeSet<(String, String)>,
    /// Those of which several builds are wanted, with all who want one.
    pub torn: Vec<(String, Vec<String>)>,
}

/// The mods that are there, by their projects. Of two files of one mod, the one that is loaded counts.
pub(crate) fn by_project(present: Vec<Present>) -> HashMap<String, Present> {
    let mut there: HashMap<String, Present> = HashMap::new();
    for one in present {
        let before = there.get(&one.build.project);
        if before.is_none_or(|before| !before.is_on) {
            there.insert(one.build.project.clone(), one);
        }
    }
    there
}

/// Works out what these need in an instance that has those. `least` is how finished a build has to be, as long as
/// there is such a one.
pub(crate) fn resolve(
    wanted: &[Wanted],
    least: Stage,
    there: &HashMap<String, Present>,
    told: &Told,
) -> Result<Worked<Outcome>> {
    let mut chosen: HashMap<String, Chosen> = HashMap::new();
    let mut found: Vec<String> = Vec::new();
    let mut lacking: HashSet<String> = HashSet::new();
    let mut looked_up = HashSet::new();
    // Counts what the source is asked about, before it is asked.
    let mut count = |about: &str| {
        looked_up.insert(about.to_owned());
        if looked_up.len() < wanted.len() + MOST {
            return Ok(());
        }
        let first = wanted.first().map(|one| &one.project);
        let detail = format!("{} mods, {first:?} first, need too many", wanted.len());
        let message = say("mods.too-many");
        Err(Error::new(ErrorCode::WrongContent, message, detail))
    };
    let mut next: Vec<Need> = wanted.iter().map(Need::wanted).collect();
    while !next.is_empty() {
        let mut asks = BTreeSet::new();
        let mut unknown: Vec<(String, Vec<Need>)> = Vec::new();
        for need in std::mem::take(&mut next) {
            if let (None, Some(build)) = (&need.project, &need.build) {
                count(build)?;
                if !told.owners.contains_key(build) {
                    asks.insert(Question::Owner(build.clone()));
                    continue;
                }
            }
            let Some(project) = need.project_in(&told.owners) else {
                continue;
            };
            if let Some(chosen) = chosen.get_mut(&project) {
                if chosen.is_better_as(&need) {
                    next.extend(needs_of(&chosen.build));
                }
            } else if let Some(there) = there.get(&project) {
                next.extend(needs_of(&there.build));
                found.push(project.clone());
                let file = (!there.is_on).then(|| there.file.clone());
                let one = Chosen {
                    build: there.build.clone(),
                    from: From::Folder(file),
                };
                chosen.insert(project, one);
            } else if let Some((_, needs)) = unknown.iter_mut().find(|(one, _)| *one == project) {
                needs.push(need);
            } else if !lacking.contains(&project) {
                count(&project)?;
                unknown.push((project, vec![need]));
            }
        }
        for (project, needs) in unknown {
            if !told.names.contains_key(&project) {
                asks.insert(Question::Name(project.clone()));
            }
            let Some(builds) = told.builds.get(&project) else {
                asks.insert(Question::Builds(project));
                continue;
            };
            let Some(one) = Chosen::of(&needs, builds, least) else {
                lacking.insert(project);
                continue;
            };
            next.extend(needs_of(&one.build));
            found.push(project.clone());
            chosen.insert(project, one);
        }
        if !asks.is_empty() {
            return Ok(Worked::Asks(asks));
        }
    }
    let Chain {
        order,
        mut lacks,
        gone,
    } = Chain::of(wanted, &chosen, &told.owners);
    // One file can be for several loaders and names what it needs with each of them. What has nothing for this
    // loader is meant for another one.
    let is_gone = |project: &String| matches!(told.names.get(project), Some(None));
    let unsure = lacks.iter().filter(|(project, _)| !is_gone(project));
    let unsure = unsure.filter(|(project, _)| !told.games.contains_key(project));
    let asks: BTreeSet<_> = unsure
        .map(|(project, _)| Question::Games(project.clone()))
        .collect();
    if !asks.is_empty() {
        return Ok(Worked::Asks(asks));
    }
    lacks.retain(|(project, _)| is_gone(project) || !told.games[project].is_empty());
    chosen.retain(|project, _| order.iter().any(|(one, _)| one == project));
    let against = against(&chosen, there);
    let torn = torn(wanted, &order, &chosen, &told.owners);
    Ok(Worked::Out(Outcome {
        chosen,
        found,
        order,
        lacks,
        gone,
        against,
        torn,
    }))
}

/// What the wanted ones really need, once it is settled which build of each comes. Another build that was looked at
/// before may have needed more.
#[derive(Default)]
struct Chain {
    order: Vec<(String, Option<String>)>,
    lacks: Vec<(String, String)>,
    gone: Vec<String>,
}

impl Chain {
    fn of(
        wanted: &[Wanted],
        chosen: &HashMap<String, Chosen>,
        owners: &HashMap<String, Option<String>>,
    ) -> Self {
        enum Visit {
            Enter(Need),
            Leave(String, Option<String>),
        }
        let mut chain = Self::default();
        let mut seen = HashSet::new();
        let mut next: Vec<Visit> = wanted.iter().map(Need::wanted).map(Visit::Enter).collect();
        next.reverse();
        while let Some(visit) = next.pop() {
            let need = match visit {
                Visit::Enter(need) => need,
                Visit::Leave(project, by) => {
                    chain.order.push((project, by));
                    continue;
                }
            };
            let Some(project) = need.project_in(owners) else {
                let by = need.by.unwrap_or_default();
                if !chain.gone.contains(&by) {
                    chain.gone.push(by);
                }
                continue;
            };
            let Some(one) = chosen.get(&project) else {
                // Of one that is wanted it is known already.
                let is_new = chain.lacks.iter().all(|(lack, _)| *lack != project);
                if let Some(by) = need.by.filter(|_| is_new) {
                    chain.lacks.push((project, by));
                }
                continue;
            };
            if !seen.insert(project.clone()) {
                continue;
            }
            next.push(Visit::Leave(project, need.by));
            let needs: Vec<Need> = needs_of(&one.build).collect();
            next.extend(needs.into_iter().rev().map(Visit::Enter));
        }
        chain
    }
}

/// What does not go together, of all that will be loaded. What was there before is no news.
fn against(
    chosen: &HashMap<String, Chosen>,
    there: &HashMap<String, Present>,
) -> BTreeSet<(String, String)> {
    let mut loaded: HashMap<&str, &Build> = HashMap::new();
    let on = there.values().filter(|one| one.is_on);
    loaded.extend(on.map(|one| (one.build.project.as_str(), &one.build)));
    let all = chosen.values();
    loaded.extend(all.map(|one| (one.build.project.as_str(), &one.build)));
    let is_new = |project: &str| {
        chosen.get(project).is_some_and(Chosen::is_a_change)
            || there.get(project).is_some_and(|one| one.is_new)
    };
    let mut against = BTreeSet::new();
    for build in loaded.values() {
        for other in against_of(build, &loaded) {
            if is_new(&build.project) || is_new(other) {
                let mut two = [build.project.clone(), other.to_owned()];
                two.sort();
                against.insert(two.into());
            }
        }
    }
    against
}

/// The mods of which several builds are wanted. One that does not fit is wanted in vain, and that is no quarrel.
fn torn(
    wanted: &[Wanted],
    order: &[(String, Option<String>)],
    chosen: &HashMap<String, Chosen>,
    owners: &HashMap<String, Option<String>>,
) -> Vec<(String, Vec<String>)> {
    let mut wishes: HashMap<String, Vec<(String, Option<String>)>> = HashMap::new();
    let needs = order.iter().filter_map(|(project, _)| chosen.get(project));
    let needs = needs.flat_map(|one| needs_of(&one.build));
    for need in wanted.iter().map(Need::wanted).chain(needs) {
        if let (Some(project), Some(build)) = (need.project_in(owners), need.build) {
            wishes.entry(project).or_default().push((build, need.by));
        }
    }
    let mut torn = Vec::new();
    for (project, _) in order {
        let Some(Chosen {
            from: From::Source { all, .. },
            ..
        }) = chosen.get(project)
        else {
            continue;
        };
        let mut wishes = wishes.remove(project).unwrap_or_default();
        wishes.retain(|(wish, _)| all.iter().any(|build| build.id == *wish));
        let builds: HashSet<&String> = wishes.iter().map(|(build, _)| build).collect();
        if builds.len() > 1 {
            let mut by = Vec::new();
            for one in wishes.into_iter().filter_map(|(_, by)| by) {
                if !by.contains(&one) {
                    by.push(one);
                }
            }
            torn.push((project.clone(), by));
        }
    }
    torn
}

impl Chosen {
    /// The build to fetch for these. That is the one that one of them names, and otherwise the best.
    fn of(needs: &[Need], builds: &[Build], least: Stage) -> Option<Self> {
        let mut one = Self {
            build: best(builds, least)?.clone(),
            from: From::Source {
                all: builds.to_vec(),
                named: NamedBy::Nobody,
            },
        };
        for need in needs {
            one.is_better_as(need);
        }
        Some(one)
    }

    /// Takes the build that is named, when nobody has named one yet or this one is newer. The answer says whether it
    /// is another build now. What is there stays as it is, and so does what the one who wants the mod named.
    fn is_better_as(&mut self, need: &Need) -> bool {
        let From::Source { all, named } = &mut self.from else {
            return false;
        };
        let is_it = |build: &&Build| need.build.as_ref() == Some(&build.id);
        let Some(wish) = all.iter().find(is_it) else {
            return false;
        };
        let is_older = wish.published <= self.build.published;
        if *named == NamedBy::Them || *named == NamedBy::AMod && is_older {
            return false;
        }
        *named = match need.by {
            Some(_) => NamedBy::AMod,
            None => NamedBy::Them,
        };
        let is_another = wish.id != self.build.id;
        self.build = wish.clone();
        is_another
    }

    /// Whether it is not loaded yet.
    pub fn is_a_change(&self) -> bool {
        !matches!(self.from, From::Folder(None))
    }
}

/// The newest of the builds that are finished enough, or else of the most finished ones. They come with the newest
/// first.
fn best(builds: &[Build], least: Stage) -> Option<&Build> {
    let stage = builds.iter().map(|build| build.stage).max()?;
    let least = least.min(stage);
    builds.iter().find(|build| build.stage >= least)
}

fn needs_of(build: &Build) -> impl Iterator<Item = Need> {
    let required = build.needs.iter();
    let required = required.filter(|need| need.kind == DependencyKind::Required);
    required.map(|need| Need {
        project: need.project.clone(),
        build: need.build.clone(),
        by: Some(build.project.clone()),
    })
}

/// The projects that a build needs. It can name another build alone, and nobody says here whose that is when it is
/// not among `all`.
pub(crate) fn projects_needed<'a>(
    build: &Build,
    all: impl Iterator<Item = &'a Build> + Clone,
) -> impl Iterator<Item = Option<String>> {
    needs_of(build).map(move |need| {
        let is_it = |other: &&Build| Some(&other.id) == need.build.as_ref();
        let by_build = || all.clone().find(is_it).map(|one| one.project.clone());
        need.project.clone().or_else(by_build)
    })
}

/// The projects among these that a build does not run with.
fn against_of<'a>(build: &'a Build, loaded: &'a HashMap<&str, &Build>) -> Vec<&'a str> {
    let refused = build.needs.iter();
    let refused = refused.filter(|need| need.kind == DependencyKind::Incompatible);
    let mut projects = Vec::new();
    for need in refused {
        let is_meant = |other: &&&Build| {
            let is_project = need.project.as_ref().is_none_or(|id| *id == other.project);
            let is_build = need.build.as_ref().is_none_or(|id| *id == other.id);
            is_project && is_build && other.project != build.project
        };
        let meant = loaded.values().filter(is_meant);
        projects.extend(meant.map(|other| other.project.as_str()));
    }
    projects
}
