use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::json;

use super::*;
use crate::content::{Answer, Build, BuildFile, Details, SourceId};
use crate::loader::{Loader, LoaderKind};

/// A source with these projects, each with the stages of its builds that fit.
#[derive(Default)]
struct Shelf {
    /// Whether a search finds nothing, but for those that are asked for by their IDs.
    is_empty: bool,
    projects: Vec<(&'static str, Vec<Stage>)>,
    /// Nobody can say which builds this one has.
    silent: Option<&'static str>,
    searched: Mutex<Vec<Search>>,
    looked_at: Mutex<Vec<(String, Fits)>>,
}

fn project(id: &str) -> Project {
    Project {
        id: id.into(),
        slug: id.into(),
        name: format!("\u{202e}{}", id.to_uppercase()),
        summary: format!("What {id}\n\ndoes.\u{200b}"),
        icon: None,
        downloads: 7,
        categories: ["fabric", "game-mechanics", "utility"]
            .map(String::from)
            .into(),
    }
}

fn build(project: &str, stage: Stage) -> Build {
    Build {
        id: "b1".into(),
        project: project.into(),
        version: "1".into(),
        stage,
        published: 0,
        games: vec![],
        file: BuildFile {
            name: "a.jar".into(),
            address: String::new(),
            size: 1,
            sha1: String::new(),
            sha512: String::new(),
        },
        is_main: true,
        needs: vec![],
    }
}

impl Source for Shelf {
    fn id(&self) -> SourceId {
        SourceId::Modrinth
    }

    fn search<'a>(&'a self, search: &'a Search) -> Answer<'a, Found> {
        self.searched.lock().unwrap().push(search.clone());
        let projects = self.projects.iter().map(|(id, _)| project(id)).collect();
        let total = match search.among.is_empty() {
            true if self.is_empty => 0,
            true => 42,
            false => search.among.len() as u32,
        };
        Box::pin(async move { Ok(Found { projects, total }) })
    }

    fn project<'a>(&'a self, _: &'a str) -> Answer<'a, Option<Details>> {
        unreachable!()
    }

    fn projects_of<'a>(&'a self, _: &'a [String]) -> Answer<'a, HashMap<String, Project>> {
        unreachable!()
    }

    fn builds<'a>(&'a self, id: &'a str, fits: &'a Fits) -> Answer<'a, Option<Vec<Build>>> {
        let mut looked_at = self.looked_at.lock().unwrap();
        looked_at.push((id.to_owned(), fits.clone()));
        let one = self.projects.iter().find(|(one, _)| *one == id);
        let builds = one.map(|(id, stages)| stages.iter().map(|stage| build(id, *stage)).collect());
        let answer = match self.silent == Some(id) {
            true => Err(Error::new(ErrorCode::Network, say("mods.no-loader"), "")),
            false => Ok(builds),
        };
        Box::pin(async move { answer })
    }

    fn builds_for<'a>(
        &'a self,
        _: &'a str,
        _: LoaderKind,
        _: &'a [String],
    ) -> Answer<'a, Option<Vec<Build>>> {
        unreachable!()
    }

    fn build<'a>(&'a self, _: &'a str) -> Answer<'a, Option<Build>> {
        unreachable!()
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

fn with_fabric() -> Played {
    Played {
        game: "26.4.1".into(),
        loader: Some(Loader {
            kind: LoaderKind::Fabric,
            version: "0.20.1".into(),
        }),
    }
}

fn wanted() -> ModSearch {
    serde_json::from_value(json!({
        "words": "", "categories": [], "order": "downloads", "page": 0, "unfinished": false,
        "without": [],
    }))
    .unwrap()
}

fn fits() -> Fits {
    Fits {
        kind: Kind::Mod,
        game: Some("26.4.1".into()),
        loader: Some(LoaderKind::Fabric),
    }
}

/// A shelf with a finished mod, one that is not, one with both, and one without a build that fits.
fn shelf() -> Arc<Shelf> {
    Arc::new(Shelf {
        projects: vec![
            ("done", vec![Stage::Release]),
            ("early", vec![Stage::Alpha, Stage::Beta]),
            ("both", vec![Stage::Beta, Stage::Release]),
            ("other", vec![]),
        ],
        ..Shelf::default()
    })
}

fn seen(found: &FoundMods) -> Vec<(&str, Stage)> {
    let mods = found.mods.iter();
    mods.map(|one| (one.id.as_str(), one.stage.unwrap()))
        .collect()
}

#[tokio::test]
async fn only_mods_with_a_release_for_the_instance_stay_and_the_rest_is_counted() {
    let shelf = shelf();

    let found = find(shelf.clone(), &with_fabric(), wanted()).await.unwrap();

    let expected = [("done", Stage::Release), ("both", Stage::Release)];
    assert_eq!(seen(&found), expected);
    assert_eq!((found.total, found.left_out), (42, 1));
    let searched = shelf.searched.lock().unwrap();
    assert_eq!(searched[0].fits, fits());
    let mut looked_at = shelf.looked_at.lock().unwrap().clone();
    looked_at.sort_by(|one, other| one.0.cmp(&other.0));
    let every = ["both", "done", "early", "other"].map(|id| (id.to_owned(), fits()));
    assert_eq!(looked_at, every);
    // What the launcher does not know stays out of the categories.
    let first = &found.mods[0];
    let known = [ModCategory::GameMechanics, ModCategory::Utility];
    assert_eq!(first.categories, known);
    assert_eq!((first.name.as_str(), first.downloads), ("DONE", 7));
    assert_eq!(first.summary, "What done does.");
}

#[tokio::test]
async fn betas_and_alphas_come_when_they_are_wanted() {
    let mut wanted = wanted();
    wanted.unfinished = true;

    let found = find(shelf(), &with_fabric(), wanted).await.unwrap();

    let expected = [
        ("done", Stage::Release),
        ("early", Stage::Beta),
        ("both", Stage::Release),
    ];
    assert_eq!(seen(&found), expected);
    assert_eq!(found.left_out, 0);
}

#[tokio::test]
async fn the_search_is_the_one_of_the_player() {
    let shelf = Arc::new(Shelf::default());
    let wanted = ModSearch {
        words: format!("  é{}", "x".repeat(200)),
        categories: vec![ModCategory::Optimization, ModCategory::GameMechanics],
        order: Order::Updated,
        page: 3,
        unfinished: false,
        without: vec!["iris".into()],
    };

    find(shelf.clone(), &with_fabric(), wanted.clone())
        .await
        .unwrap();
    let far = ModSearch {
        page: u32::MAX,
        ..wanted
    };
    find(shelf.clone(), &with_fabric(), far).await.unwrap();

    let searched = shelf.searched.lock().unwrap();
    let expected = Search {
        words: format!("é{}", "x".repeat(99)),
        fits: fits(),
        categories: vec![vec!["optimization".into(), "game-mechanics".into()]],
        without: vec!["iris".into()],
        among: vec![],
        order: Order::Updated,
        skip: 30,
        take: 10,
    };
    assert_eq!(searched[0], expected);
    // Beside each stands the question how many of those that are not wanted fit.
    assert_eq!(searched[2].skip, u32::MAX);
}

#[tokio::test]
async fn a_page_is_whole_or_an_error_and_a_vanilla_instance_has_none() {
    let shelf = Arc::new(Shelf {
        projects: vec![("one", vec![Stage::Release]), ("two", vec![])],
        silent: Some("two"),
        ..Shelf::default()
    });
    let error = find(shelf.clone(), &with_fabric(), wanted()).await;
    assert_eq!(error.unwrap_err().code, ErrorCode::Network);

    shelf.searched.lock().unwrap().clear();
    let vanilla = Played {
        loader: None,
        ..with_fabric()
    };
    let error = find(shelf.clone(), &vanilla, wanted()).await;
    assert_eq!(error.unwrap_err().message, say("mods.no-loader"));
    assert!(shelf.searched.lock().unwrap().is_empty());
}

#[tokio::test]
async fn without_an_instance_no_build_is_looked_at() {
    let shelf = Arc::new(Shelf {
        projects: vec![("sodium", vec![]), ("iris", vec![Stage::Alpha])],
        ..Shelf::default()
    });
    let wanted = ModSearch {
        words: " light ".into(),
        categories: vec![ModCategory::GameMechanics],
        order: Order::Updated,
        page: 2,
        unfinished: false,
        without: vec![],
    };
    let source = Arc::clone(&shelf) as Arc<dyn Source>;
    let found = find_any(source, LoaderKind::Fabric, wanted).await.unwrap();
    let mods: Vec<_> = found.mods.iter().map(|one| (&*one.id, one.stage)).collect();
    assert_eq!(mods, [("sodium", None), ("iris", None)]);
    assert_eq!(found.total, 42);
    assert_eq!(found.left_out, 0);
    assert!(shelf.looked_at.lock().unwrap().is_empty());
    let searched = shelf.searched.lock().unwrap();
    let fits = Fits {
        kind: Kind::Mod,
        game: None,
        loader: Some(LoaderKind::Fabric),
    };
    let search = Search {
        words: "light".into(),
        fits,
        categories: vec![vec!["game-mechanics".into()]],
        without: vec![],
        among: vec![],
        order: Order::Updated,
        skip: 20,
        take: 10,
    };
    assert_eq!(*searched, [search]);
}

#[tokio::test]
async fn what_the_player_has_is_counted_when_it_can_be_what_they_look_for() {
    let has = |words: &str| ModSearch {
        words: words.into(),
        page: 1,
        without: vec!["iris".into(), "sodium".into()],
        ..wanted()
    };
    for (words, is_empty, there) in [("", false, 0), ("light", false, 2), ("", true, 2)] {
        let shelf = Arc::new(Shelf {
            is_empty,
            ..Shelf::default()
        });
        let source = Arc::clone(&shelf) as Arc<dyn Source>;
        let any = find_any(Arc::clone(&source), LoaderKind::Fabric, has(words));
        assert_eq!(any.await.unwrap().there, there, "{words:?}");
        let found = find(source, &with_fabric(), has(words)).await.unwrap();
        assert_eq!(found.there, there, "{words:?}");

        let searched = shelf.searched.lock().unwrap();
        let counts = searched.iter().filter(|one| !one.among.is_empty());
        let counts: Vec<_> = counts.collect();
        assert_eq!(counts.len(), if there > 0 { 2 } else { 0 });
        for one in counts {
            assert_eq!(one.among, has(words).without);
            assert_eq!((one.words.as_str(), one.skip), (words, 0));
            assert!(one.without.is_empty());
        }
    }
    // Whoever has nothing needs no second question.
    let shelf = Arc::new(Shelf::default());
    let wanted = ModSearch {
        words: "light".into(),
        ..wanted()
    };
    find(shelf.clone(), &with_fabric(), wanted).await.unwrap();
    assert_eq!(shelf.searched.lock().unwrap().len(), 1);
}
