use std::sync::Mutex;

use super::*;
use crate::content::add::tests::named;
use crate::content::resolve::MOST;
use crate::content::{
    Answer, BuildFile, Dependency, DependencyKind, Details, Found, Kind, Project, Search, SourceId,
};
use crate::loader::LoaderKind;

/// A source with these builds. The name of a project is its ID in capital letters. One whose ID begins
/// with "gone" is not there any more, and one with "none" is for another version of the game.
#[derive(Default)]
struct Shelf {
    builds: Vec<Build>,
    /// What each question was about.
    asked: Mutex<Vec<String>>,
}

impl Shelf {
    fn with(builds: impl IntoIterator<Item = Build>) -> Arc<Self> {
        Arc::new(Self {
            builds: builds.into_iter().collect(),
            asked: Mutex::default(),
        })
    }

    fn note(&self, question: String) {
        self.asked.lock().unwrap().push(question);
    }
}

fn called(id: &str) -> Project {
    Project {
        id: id.into(),
        slug: id.into(),
        name: format!("{}\u{200b}", id.to_uppercase()),
        summary: String::new(),
        icon: None,
        downloads: 0,
        categories: vec![],
    }
}

impl Source for Shelf {
    fn id(&self) -> SourceId {
        SourceId::Modrinth
    }

    fn search<'a>(&'a self, _: &'a Search) -> Answer<'a, Found> {
        unreachable!()
    }

    fn project<'a>(&'a self, _: &'a str) -> Answer<'a, Option<Details>> {
        unreachable!()
    }

    fn projects_of<'a>(&'a self, ids: &'a [String]) -> Answer<'a, HashMap<String, Project>> {
        self.note(format!("names of {}", ids.join(", ")));
        let there = ids.iter().filter(|id| !id.starts_with("gone"));
        let there = there.map(|id| (id.clone(), called(id))).collect();
        Box::pin(async move { Ok(there) })
    }

    fn builds<'a>(&'a self, id: &'a str, asked: &'a Fits) -> Answer<'a, Option<Vec<Build>>> {
        let builds = self.builds.iter().filter(|build| build.project == id);
        let mut builds: Vec<Build> = builds.cloned().collect();
        if asked.game.is_none() {
            self.note(format!("games of {id}"));
            if id.starts_with("none") {
                builds.push(release(&format!("{id}-1")));
            }
            for build in &mut builds {
                build.games = vec!["1.0".into()];
            }
            return Box::pin(async move { Ok(Some(builds)) });
        }
        assert_eq!(*asked, fits());
        self.note(format!("builds of {id}"));
        builds.sort_by_key(|build| std::cmp::Reverse(build.published));
        let is_there = !id.starts_with("gone");
        Box::pin(async move { Ok(is_there.then_some(builds)) })
    }

    fn builds_for<'a>(
        &'a self,
        _: &'a str,
        _: LoaderKind,
        _: &'a [String],
    ) -> Answer<'a, Option<Vec<Build>>> {
        unreachable!()
    }

    fn build<'a>(&'a self, id: &'a str) -> Answer<'a, Option<Build>> {
        self.note(format!("build {id}"));
        let build = self.builds.iter().find(|build| build.id == id).cloned();
        Box::pin(async move { Ok(build) })
    }

    fn builds_of<'a>(&'a self, _: &'a [String]) -> Answer<'a, HashMap<String, Build>> {
        unreachable!()
    }

    fn newest_of<'a>(
        &'a self,
        _: &'a [String],
        _: &'a Fits,
        _: Stage,
    ) -> Answer<'a, HashMap<String, Build>> {
        unreachable!()
    }
}

fn fits() -> Fits {
    Fits {
        kind: Kind::Mod,
        game: Some("26.4.1".into()),
        loader: Some(LoaderKind::Fabric),
    }
}

/// The release "lib-3" of the project "lib", which came out on the third day.
fn release(id: &str) -> Build {
    let (project, day) = id.split_once('-').unwrap();
    Build {
        id: id.into(),
        project: project.into(),
        version: "1".into(),
        stage: Stage::Release,
        published: day.parse().unwrap(),
        games: vec![],
        file: BuildFile {
            name: format!("{id}.jar"),
            address: String::new(),
            size: 1,
            sha1: String::new(),
            sha512: String::new(),
        },
        is_main: true,
        needs: vec![],
    }
}

impl Build {
    fn at_stage(mut self, stage: Stage) -> Self {
        self.stage = stage;
        self
    }

    fn says(mut self, kind: DependencyKind, project: Option<&str>, build: Option<&str>) -> Self {
        self.needs.push(Dependency {
            kind,
            project: project.map(Into::into),
            build: build.map(Into::into),
        });
        self
    }

    fn needing(self, project: &str) -> Self {
        self.says(DependencyKind::Required, Some(project), None)
    }

    fn against(self, project: &str) -> Self {
        self.says(DependencyKind::Incompatible, Some(project), None)
    }
}

/// A build in the folder of the instance.
fn there(build: Build, is_on: bool) -> Present {
    Present {
        file: format!("mods/{}", build.file.name).into(),
        is_on,
        name: None,
        build,
        is_new: false,
    }
}

async fn planned(shelf: &Arc<Shelf>, wanted: &str, present: Vec<Present>) -> Result<Plan> {
    plan(shelf.clone(), &fits(), wanted, present).await
}

/// The builds that a plan fetches, in its order.
fn fetched(plan: &Plan) -> Vec<&str> {
    let steps = plan.steps.iter();
    let builds = steps.filter_map(|one| match &one.what {
        What::Fetch(build) => Some(build.id.as_str()),
        What::TurnOn(..) => None,
    });
    builds.collect()
}

/// The names of the mods that a plan turns on, with their files.
fn turned_on(plan: &Plan) -> Vec<(&str, &str)> {
    let steps = plan.steps.iter();
    let files = steps.filter_map(|one| match &one.what {
        What::TurnOn(file, _) => Some((one.name.as_str(), file.to_str().unwrap())),
        What::Fetch(_) => None,
    });
    files.collect()
}

fn missing(name: &str, needed_by: &str) -> ModProblem {
    ModProblem::Missing {
        needed: named(name),
        needed_by: named(needed_by),
    }
}

#[tokio::test]
async fn the_newest_release_is_taken_and_a_beta_only_when_there_is_none() {
    let shelf = Shelf::with([
        release("both-1"),
        release("both-2"),
        release("both-3").at_stage(Stage::Beta),
        release("early-1").at_stage(Stage::Beta),
        release("early-2").at_stage(Stage::Beta),
        release("early-3").at_stage(Stage::Alpha),
    ]);

    let both = planned(&shelf, "both", vec![]).await.unwrap();
    assert_eq!(fetched(&both), ["both-2"]);
    assert_eq!(both.problems, []);
    // The player saw at the mod itself that it is a beta.
    let early = planned(&shelf, "early", vec![]).await.unwrap();
    assert_eq!(fetched(&early), ["early-2"]);
    assert_eq!(early.problems, []);
}

#[tokio::test]
async fn the_whole_chain_comes_along_each_mod_once_and_before_what_needs_it() {
    let shelf = Shelf::with([
        release("top-1").needing("middle").needing("api"),
        release("middle-1").needing("deep").needing("api"),
        release("deep-1").needing("api").needing("top"),
        release("api-1"),
    ]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    assert_eq!(fetched(&plan), ["api-1", "deep-1", "middle-1", "top-1"]);
    let builds = shelf.asked.lock().unwrap().clone();
    let builds = builds.iter().filter(|one| one.starts_with("builds"));
    assert_eq!(builds.count(), 4);
    let shown = plan.for_the_player();
    assert_eq!(shown.brings, ["MIDDLE", "API", "DEEP"]);
    assert!(!shown.is_there && shown.turns_on.is_empty() && shown.problems.is_empty());
}

#[tokio::test]
async fn only_what_is_required_comes_along() {
    use DependencyKind::*;
    let top = release("top-1")
        .says(Optional, Some("extra"), None)
        .says(Embedded, Some("inside"), None)
        .against("enemy");
    let others = ["extra-1", "inside-1", "enemy-1"].map(release);
    let shelf = Shelf::with([top].into_iter().chain(others));

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    assert_eq!(fetched(&plan), ["top-1"]);
    assert_eq!(plan.problems, []);
}

#[tokio::test]
async fn what_is_there_is_used_again_and_turned_on_when_it_is_off() {
    let shelf = Shelf::with([
        release("top-1").needing("on").needing("off"),
        release("on-9"),
        release("off-9"),
        release("deep-1"),
    ]);
    // An older build of each, and one that needs something that is not there.
    let present = vec![
        there(release("on-1").needing("deep"), true),
        there(release("off-1"), false),
    ];

    let plan = planned(&shelf, "top", present).await.unwrap();

    assert_eq!(fetched(&plan), ["deep-1", "top-1"]);
    assert_eq!(turned_on(&plan), [("OFF", "mods/off-1.jar")]);
    let shown = plan.for_the_player();
    assert_eq!(
        (shown.brings, shown.turns_on),
        (vec!["DEEP".into()], vec!["OFF".into()])
    );
}

#[tokio::test]
async fn a_mod_that_is_there_brings_nothing_or_is_turned_on() {
    let shelf = Shelf::with([release("top-2")]);
    let old = release("top-1");

    let both = vec![there(old.clone(), false), there(release("top-2"), true)];
    let plan = planned(&shelf, "top", both).await.unwrap();
    assert!(plan.for_the_player().is_there);

    let plan = planned(&shelf, "top", vec![there(old, false)])
        .await
        .unwrap();
    assert_eq!((fetched(&plan).len(), turned_on(&plan).len()), (0, 1));
    let shown = plan.for_the_player();
    assert!(!shown.is_there && shown.turns_on.is_empty());
}

#[tokio::test]
async fn a_build_that_a_mod_names_is_taken_for_it() {
    use DependencyKind::Required;
    let shelf = Shelf::with([
        release("top-1")
            .needing("lib")
            .needing("middle")
            .needing("late"),
        release("middle-1").says(Required, Some("lib"), Some("lib-2")),
        // It names the build alone, and an older one.
        release("late-1").needing("later"),
        release("later-1").says(Required, None, Some("lib-1")),
        release("lib-1"),
        release("lib-2").needing("old"),
        release("lib-3"),
        release("old-1"),
    ]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    let mut builds = fetched(&plan);
    builds.sort();
    let expected = ["late-1", "later-1", "lib-2", "middle-1", "old-1", "top-1"];
    assert_eq!(builds, expected);
    // One that does not fit is no better than any other.
    let shelf = Shelf::with([
        release("top-1").says(Required, Some("lib"), Some("lib-7")),
        release("lib-1"),
    ]);
    let plan = planned(&shelf, "top", vec![]).await.unwrap();
    assert_eq!(fetched(&plan), ["lib-1", "top-1"]);
}

#[tokio::test]
async fn of_two_builds_that_are_named_at_once_the_newer_one_is_taken() {
    use DependencyKind::Required;
    for (first, second) in [("lib-1", "lib-2"), ("lib-2", "lib-1")] {
        let shelf = Shelf::with([
            release("top-1").needing("one").needing("two"),
            release("one-1").says(Required, Some("lib"), Some(first)),
            release("two-1").says(Required, Some("lib"), Some(second)),
            release("lib-1"),
            release("lib-2"),
            release("lib-3"),
        ]);
        let plan = planned(&shelf, "top", vec![]).await.unwrap();
        assert_eq!(fetched(&plan), ["lib-2", "one-1", "two-1", "top-1"]);
    }
}

#[tokio::test]
async fn mods_that_do_not_go_together_are_reported_whoever_of_them_says_so() {
    let shelf = Shelf::with([
        release("top-1")
            .needing("lib")
            .against("enemy")
            .against("off"),
        release("lib-1").against("top"),
    ]);
    let present = vec![
        there(release("enemy-1").against("top"), true),
        there(release("quiet-1").against("lib"), true),
        there(release("off-1"), false),
        // What was there before is not about this mod.
        there(release("one-1").against("two"), true),
        there(release("two-1"), true),
    ];

    let plan = planned(&shelf, "top", present).await.unwrap();

    let two = |one: &str, other: &str| ModProblem::Incompatible {
        one: named(one),
        other: named(other),
    };
    let expected = [two("enemy", "top"), two("lib", "quiet"), two("lib", "top")];
    assert_eq!(plan.problems, expected);
}

#[tokio::test]
async fn a_mod_can_be_against_one_build_alone() {
    let against = |build| release("top-1").says(DependencyKind::Incompatible, None, Some(build));
    for (build, problems) in [("lib-1", 1), ("lib-2", 0)] {
        let shelf = Shelf::with([against(build)]);
        let present = vec![there(release("lib-1"), true)];
        let plan = planned(&shelf, "top", present).await.unwrap();
        assert_eq!(plan.problems.len(), problems, "{build}");
    }
}

#[tokio::test]
async fn what_is_needed_and_not_there_is_said() {
    let mut zip = release("zip-1");
    zip.file.name = "zip-1.zip".into();
    let shelf = Shelf::with([
        release("top-1")
            .needing("none")
            .needing("gone")
            .needing("beta")
            .needing("zip"),
        release("beta-1").at_stage(Stage::Beta).needing("none"),
        zip,
    ]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    let gone = |project: Option<&str>| ModProblem::Gone {
        project: project.map(Into::into),
        needed_by: named("top"),
    };
    let expected = [
        missing("none", "top"),
        gone(Some("gone")),
        missing("zip", "top"),
        ModProblem::Unfinished {
            needed: named("beta"),
            stage: Stage::Beta,
        },
    ];
    assert_eq!(plan.problems, expected);
    assert_eq!(fetched(&plan), ["beta-1", "top-1"]);
    // A build that nobody has any more.
    let needing = release("top-1").says(DependencyKind::Required, None, Some("lost-1"));
    let plan = planned(&Shelf::with([needing]), "top", vec![])
        .await
        .unwrap();
    assert_eq!(plan.problems, [gone(None)]);
}

#[tokio::test]
async fn what_a_mod_needs_with_another_loader_is_no_problem() {
    // One file for two loaders names what it needs with each of them.
    let shelf = Shelf::with([release("top-1").needing("forge").needing("none")]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    assert_eq!(plan.problems, [missing("none", "top")]);
    assert_eq!(fetched(&plan), ["top-1"]);
}

#[tokio::test]
async fn a_mod_without_a_build_and_one_that_needs_far_too_much_are_refused() {
    let shelf = Shelf::default();
    let shelf = Arc::new(shelf);
    let error = planned(&shelf, "none", vec![]).await.unwrap_err();
    assert_eq!(error.message, fill("mods.no-build", &[("name", "NONE")]));
    let error = planned(&shelf, "gone", vec![]).await.unwrap_err();
    assert_eq!(error.message, say("mods.gone"));

    let needing = |mods: usize| {
        let top = (0..mods).fold(release("top-1"), |top, at| top.needing(&format!("m{at}")));
        Shelf::with([top])
    };
    assert!(planned(&needing(MOST), "top", vec![]).await.is_ok());
    let error = planned(&needing(MOST + 1), "top", vec![])
        .await
        .unwrap_err();
    assert_eq!(error.message, say("mods.too-many"));
}

#[tokio::test]
async fn a_mod_comes_after_what_it_needs_also_when_one_of_the_two_is_turned_on() {
    let shelf = Shelf::with([
        release("top-1").needing("api").needing("off"),
        release("api-1"),
        release("new-1"),
    ]);
    let present = vec![there(release("off-1").needing("new").needing("api"), false)];

    let plan = planned(&shelf, "top", present).await.unwrap();

    let order: Vec<&str> = plan.steps.iter().map(|one| one.project.as_str()).collect();
    assert_eq!(order, ["api", "new", "off", "top"]);
}

#[tokio::test]
async fn what_only_another_build_needed_does_not_come() {
    use DependencyKind::Required;
    let shelf = Shelf::with([
        release("top-1").needing("lib").needing("middle"),
        release("middle-1").says(Required, Some("lib"), Some("lib-1")),
        release("lib-1"),
        // The newest one is taken at first, until the other mod names its own.
        release("lib-2")
            .needing("extra")
            .needing("none")
            .against("top"),
        release("extra-1"),
    ]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    assert_eq!(fetched(&plan), ["lib-1", "middle-1", "top-1"]);
    assert_eq!(plan.problems, []);
}

#[tokio::test]
async fn a_build_that_only_a_dropped_build_names_does_not_come() {
    use DependencyKind::Required;
    let shelf = Shelf::with([
        release("top-1").needing("lib").needing("middle"),
        release("middle-1").says(Required, Some("lib"), Some("lib-1")),
        release("lib-1").says(Required, Some("core"), Some("core-1")),
        release("lib-2").says(Required, Some("core"), Some("core-2")),
        release("core-1"),
        release("core-2"),
    ]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    assert_eq!(fetched(&plan), ["core-1", "lib-1", "middle-1", "top-1"]);
}

#[tokio::test]
async fn mods_that_name_builds_in_a_circle_come_to_an_end() {
    use DependencyKind::Required;
    // The newest library needs a mod that names the older one, and that one does not need the mod.
    let shelf = Shelf::with([
        release("top-1").needing("lib"),
        release("lib-1"),
        release("lib-2").needing("odd"),
        release("odd-1").says(Required, Some("lib"), Some("lib-1")),
    ]);

    let plan = planned(&shelf, "top", vec![]).await.unwrap();

    assert_eq!(fetched(&plan), ["lib-1", "top-1"]);
    assert_eq!(plan.problems, []);
}

#[tokio::test]
async fn a_beta_that_a_mod_names_is_no_problem_when_there_is_a_release_too() {
    use DependencyKind::Required;
    let shelf = Shelf::with([
        release("top-1").says(Required, Some("lib"), Some("lib-2")),
        release("lib-1"),
        release("lib-2").at_stage(Stage::Beta),
    ]);
    let plan = planned(&shelf, "top", vec![]).await.unwrap();
    assert_eq!(fetched(&plan), ["lib-2", "top-1"]);
    assert_eq!(plan.problems, []);
}

#[tokio::test]
async fn a_mod_that_is_there_has_its_name_when_something_it_needs_is_not() {
    let shelf = Shelf::with([release("lib-1").at_stage(Stage::Beta)]);
    let present = vec![there(release("top-1").needing("lib"), true)];
    let plan = planned(&shelf, "top", present).await.unwrap();
    let shown = plan.for_the_player();
    assert_eq!((&*shown.name, shown.problems.len()), ("TOP", 1));
}

#[tokio::test]
async fn the_source_is_asked_only_so_much_for_one_mod() {
    let mut lost = release("top-1");
    let mut missing = release("top-1");
    for at in 0..4000 {
        lost = lost.says(DependencyKind::Required, None, Some(&format!("lost-{at}")));
        missing = missing.needing(&format!("none{at}"));
    }
    for top in [lost, missing] {
        let shelf = Shelf::with([top]);
        let error = planned(&shelf, "top", vec![]).await.unwrap_err();
        assert_eq!(error.message, say("mods.too-many"));
        // For a mod its name and its builds.
        assert!(shelf.asked.lock().unwrap().len() <= 2 * (MOST + 1));
    }
    // What is in the folder is not asked about, however much that is.
    let mut top = release("top-1");
    let mut present = Vec::new();
    for at in 0..100 {
        top = top.needing(&format!("lib{at}"));
        present.push(there(release(&format!("lib{at}-1")), true));
    }
    let plan = planned(&Shelf::with([top]), "top", present).await.unwrap();
    assert_eq!(fetched(&plan), ["top-1"]);
}

#[test]
fn a_problem_is_the_same_one_when_it_is_about_the_same_projects() {
    let called = |project: &str, name: &str| NamedMod {
        project: project.into(),
        name: name.into(),
    };
    let two = |other| ModProblem::Incompatible {
        one: named("top"),
        other,
    };
    let against = two(called("a", "Twin"));
    assert!(against.is_the_same_as(&two(called("a", "Another name"))));
    assert!(!against.is_the_same_as(&two(called("b", "Twin"))));

    let twin = || called("a", "Twin");
    let gone = |project: &str, by: &str| ModProblem::Gone {
        project: Some(project.into()),
        needed_by: named(by),
    };
    let missing = |by: &str| ModProblem::Missing {
        needed: twin(),
        needed_by: named(by),
    };
    let unfinished = |stage| ModProblem::Unfinished {
        needed: twin(),
        stage,
    };
    let all = [
        against,
        gone("a", "top"),
        gone("b", "top"),
        gone("a", "other"),
        missing("top"),
        missing("other"),
        unfinished(Stage::Beta),
        unfinished(Stage::Alpha),
    ];
    for (at, one) in all.iter().enumerate() {
        for (place, other) in all.iter().enumerate() {
            assert_eq!(one.is_the_same_as(other), at == place, "{one:?} {other:?}");
        }
    }
}

/// The lockfile can come from somebody else.
#[test]
fn a_name_from_the_lockfile_counts_only_for_a_mod_that_the_source_has_no_more() {
    let mut lib = there(release("lib-1"), true);
    lib.name = Some(Called::AtLeast("Of the lockfile".into()));
    let there = by_project(vec![lib]);
    for (said, expected) in [
        (Some("Of Modrinth".to_owned()), "Of Modrinth"),
        (None, "Of the lockfile"),
    ] {
        let mut told = Told::default();
        told.names.insert("lib".into(), said);
        assert_eq!(Names::new(&there, &told).of("lib"), expected);
    }
}
