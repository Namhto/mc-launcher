use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::json;

use super::*;
use crate::content::{Answer, BuildFile, Details, Kind, SourceId};
use crate::loader::LoaderKind;

/// A source with these projects, each with its builds: how finished one is, when it came, and for which versions.
#[derive(Default)]
struct Shelf {
    projects: Vec<(&'static str, Vec<Build>)>,
    /// How many there are for the version of the instance, for any version, and of those that the player has.
    counts: (u32, u32, u32),
    searched: Mutex<Vec<Search>>,
    looked_at: Mutex<Vec<Fits>>,
}

fn build(file: &str, stage: Stage, published: i64, games: &[&str]) -> Build {
    Build {
        id: format!("b{published}"),
        project: "any".into(),
        version: "1".into(),
        stage,
        published,
        games: games.iter().copied().map(String::from).collect(),
        file: BuildFile {
            name: file.into(),
            address: String::new(),
            size: 4_000_000 + published as u64,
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
        let project = |(id, _): &(&str, Vec<Build>)| Project {
            id: (*id).into(),
            slug: (*id).into(),
            name: format!("\u{202e}{}", id.to_uppercase()),
            summary: format!("What {id}\n\nlooks like.\u{200b}"),
            icon: None,
            downloads: 7,
            categories: ["minecraft", "tweaks", "vanilla-like", "8x-", "512x+"]
                .map(String::from)
                .into(),
        };
        let (here, anywhere, there) = self.counts;
        let total = match (&search.fits.game, search.among.is_empty()) {
            (_, false) => there,
            (Some(_), true) => here,
            (None, true) => anywhere,
        };
        let projects = self.projects.iter().map(project).collect();
        Box::pin(async move { Ok(Found { projects, total }) })
    }

    fn project<'a>(&'a self, _: &'a str) -> Answer<'a, Option<Details>> {
        unreachable!()
    }

    fn projects_of<'a>(&'a self, _: &'a [String]) -> Answer<'a, HashMap<String, Project>> {
        unreachable!()
    }

    fn builds<'a>(&'a self, id: &'a str, fits: &'a Fits) -> Answer<'a, Option<Vec<Build>>> {
        self.looked_at.lock().unwrap().push(fits.clone());
        let one = self.projects.iter().find(|(one, _)| *one == id);
        let builds = one.map(|(_, builds)| builds.clone());
        Box::pin(async move { Ok(builds) })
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

const GAME: &str = "26.4.1";

/// When some versions came out, in years after the first one.
fn all() -> Releases {
    let years = [
        ("1.8", 0),
        ("1.13", 4),
        ("1.21.11", 11),
        ("26.4", 12),
        (GAME, 12),
    ];
    let releases = years.map(|(id, year)| (id.to_owned(), year * 365 * 24 * 60 * 60));
    releases.into_iter().collect()
}

fn wanted() -> PackSearch {
    serde_json::from_value(json!({
        "words": "", "categories": [], "order": "downloads", "page": 0, "older": false,
        "without": [],
    }))
    .unwrap()
}

#[tokio::test]
async fn a_pack_says_what_would_be_installed_of_it() {
    let shelf = Arc::new(Shelf {
        projects: vec![
            (
                "both",
                vec![
                    build("beta.zip", Stage::Beta, 9, &[GAME]),
                    build("old.zip", Stage::Release, 8, &["26.3"]),
                    build("new.zip", Stage::Release, 7, &["26.3", GAME]),
                    build("first.zip", Stage::Release, 6, &[GAME]),
                ],
            ),
            ("early", vec![build("a.zip", Stage::Alpha, 1, &[GAME])]),
            ("none", vec![]),
            // The game reads neither of them.
            ("jar", vec![build("a.jar", Stage::Release, 1, &[GAME])]),
            ("large", vec![build("a.ZIP", Stage::Release, 1, &[GAME])]),
        ],
        counts: (42, 99, 3),
        ..Shelf::default()
    });

    let found = find(
        shelf.clone(),
        Some(GAME),
        PackKind::Resource,
        wanted(),
        &all(),
    )
    .await
    .unwrap();

    let seen: Vec<_> = found
        .packs
        .iter()
        .map(|one| (one.id.as_str(), one.stage, one.size, &one.newest_for))
        .collect();
    let expected = [
        ("both", Stage::Release, 4_000_007, &None),
        ("early", Stage::Alpha, 4_000_001, &None),
    ];
    assert_eq!(seen, expected);
    let first = &found.packs[0];
    assert_eq!(
        (first.name.as_str(), first.summary.as_str()),
        ("BOTH", "What both looks like.")
    );
    let known = [
        PackCategory::VanillaLike,
        PackCategory::UpTo8,
        PackCategory::From512,
    ];
    assert_eq!(first.categories, known);
    // Nothing is missing in a list that nobody searches, so nothing more is asked.
    assert_eq!((found.total, found.there, found.older), (42, 0, 0));
    assert_eq!(shelf.searched.lock().unwrap().len(), 1);
    let looked_at = shelf.looked_at.lock().unwrap();
    assert_eq!(looked_at.len(), 5);
    assert!(
        looked_at
            .iter()
            .all(|one| *one == fits(PackKind::Resource, Some(GAME)))
    );
}

#[tokio::test]
async fn an_older_pack_says_which_version_its_newest_build_is_for() {
    let old = |games| vec![build("a.zip", Stage::Release, 5, games)];
    let shelf = Arc::new(Shelf {
        projects: vec![
            (
                "old",
                vec![
                    build("a.zip", Stage::Release, 5, &["1.21.9", "1.21.11", "1.8"]),
                    build("b.zip", Stage::Release, 4, &["26.2"]),
                    build("c.zip", Stage::Beta, 6, &["26.3"]),
                ],
            ),
            ("snapshot", old(&["26.4-snapshot-5", "26.4", "23w31a"])),
            ("odd", old(&["23w31a\u{200b}"])),
            ("nameless", old(&[])),
            ("ancient", old(&["1.8"])),
            ("mine", old(&["1.8", GAME])),
        ],
        counts: (42, 99, 3),
        ..Shelf::default()
    });
    let mut wanted = wanted();
    wanted.older = true;
    wanted.words = "stone".into();

    let found = find(
        shelf.clone(),
        Some(GAME),
        PackKind::Resource,
        wanted,
        &all(),
    )
    .await
    .unwrap();

    let versions = found.packs.iter().map(|one| one.newest_for.as_deref());
    let expected = [
        Some("1.21.11"),
        Some("26.4"),
        Some("23w31a"),
        None,
        Some("1.8"),
        None,
    ];
    assert_eq!(versions.collect::<Vec<_>>(), expected);
    let too_old = found.packs.iter().filter(|one| one.is_too_old);
    assert_eq!(too_old.map(|one| &one.id).collect::<Vec<_>>(), ["ancient"]);
    // They are in the list, so nobody has to know how many they are.
    assert_eq!((found.total, found.older), (99, 0));
    assert_eq!(
        shelf.searched.lock().unwrap()[0].fits,
        fits(PackKind::Resource, None)
    );
    let looked_at = shelf.looked_at.lock().unwrap();
    assert!(
        looked_at
            .iter()
            .all(|one| *one == fits(PackKind::Resource, None))
    );
}

#[tokio::test]
async fn a_search_says_how_many_others_fit_it() {
    let look = async |change: fn(&mut PackSearch), counts| {
        let shelf = Arc::new(Shelf {
            counts,
            ..Shelf::default()
        });
        let mut wanted = wanted();
        change(&mut wanted);
        let found = find(shelf, Some(GAME), PackKind::Resource, wanted, &all())
            .await
            .unwrap();
        (found.total, found.there, found.older)
    };
    let of_a_word = |one: &mut PackSearch| {
        one.words = "stone".into();
        one.without = vec!["mine".into()];
    };
    assert_eq!(look(of_a_word, (2, 9, 1)).await, (2, 1, 7));
    // Nothing else is there.
    let of_nothing = |one: &mut PackSearch| one.without = vec!["mine".into()];
    assert_eq!(look(of_nothing, (0, 9, 1)).await, (0, 1, 9));
    // Without anything that is left out the player is told of nothing.
    assert_eq!(look(|_| {}, (0, 0, 1)).await, (0, 0, 0));
}

#[tokio::test]
async fn the_search_is_the_one_of_the_player() {
    let shelf = Arc::new(Shelf {
        counts: (42, 99, 3),
        ..Shelf::default()
    });
    let wanted = PackSearch {
        words: format!("  é{}", "x".repeat(200)),
        categories: vec![
            vec![PackCategory::Themed, PackCategory::VanillaLike],
            vec![PackCategory::UpTo8, PackCategory::Of16],
        ],
        order: Order::Updated,
        page: 3,
        older: false,
        without: vec!["mine".into()],
    };

    find(
        shelf.clone(),
        Some(GAME),
        PackKind::Resource,
        wanted,
        &all(),
    )
    .await
    .unwrap();

    let first = Search {
        words: format!("é{}", "x".repeat(99)),
        fits: fits(PackKind::Resource, Some(GAME)),
        categories: vec![
            vec!["themed".into(), "vanilla-like".into()],
            vec!["8x-".into(), "16x".into()],
        ],
        without: vec!["mine".into()],
        among: vec![],
        order: Order::Updated,
        skip: 30,
        take: 10,
    };
    let searched = shelf.searched.lock().unwrap();
    assert_eq!(searched[0], first);
    // The other two only count.
    let counts = Search {
        skip: 0,
        take: 1,
        ..first
    };
    let there = Search {
        without: vec![],
        among: vec!["mine".into()],
        ..counts.clone()
    };
    assert!(searched.contains(&there));
    let anywhere = Search {
        fits: fits(PackKind::Resource, None),
        ..counts
    };
    assert!(searched.contains(&anywhere));
    assert_eq!(searched.len(), 3);
}

#[tokio::test]
async fn shader_packs_are_those_for_iris_by_their_style_and_the_graphics_card() {
    let shelf = Arc::new(Shelf {
        projects: vec![(
            "mist",
            vec![build("mist.zip", Stage::Release, 1, &["26.4"])],
        )],
        ..Shelf::default()
    });
    let wanted: PackSearch = serde_json::from_value(json!({
        "words": "", "order": "downloads", "page": 0, "older": true, "without": [],
        "categories": [["realistic", "semi-realistic", "fantasy", "cartoon"], ["potato", "low", "medium", "high", "screenshot"]],
    }))
    .unwrap();

    let found = find(shelf.clone(), Some(GAME), PackKind::Shader, wanted, &all()).await;

    assert_eq!(found.unwrap().packs[0].newest_for.as_deref(), Some("26.4"));
    let any = Fits {
        kind: Kind::ShaderPack,
        game: None,
        loader: None,
    };
    let searched = shelf.searched.lock().unwrap();
    assert_eq!(searched[0].fits, any);
    let categories = [
        &["realistic", "semi-realistic", "fantasy", "cartoon"][..],
        &["potato", "low", "medium", "high", "screenshot"],
    ];
    assert_eq!(searched[0].categories, categories);
    assert_eq!(*shelf.looked_at.lock().unwrap(), [any]);
}

#[tokio::test]
async fn for_a_preset_a_pack_is_made_for_every_version() {
    let build = |games| vec![build("a.zip", Stage::Release, 5, games)];
    let shelf = Arc::new(Shelf {
        projects: vec![
            ("ancient", build(&["1.8"])),
            ("new", build(&[GAME])),
            ("none", vec![]),
        ],
        counts: (42, 42, 3),
        ..Shelf::default()
    });

    let games = all();
    let found = find(shelf.clone(), None, PackKind::Shader, wanted(), &games);
    let found = found.await.unwrap();

    let packs = found.packs.iter();
    let seen: Vec<_> = packs
        .map(|one| (one.id.as_str(), &one.newest_for, one.is_too_old))
        .collect();
    assert_eq!(seen, [("ancient", &None, false), ("new", &None, false)]);
    assert_eq!(found.older, 0);
    let looked_at = shelf.looked_at.lock().unwrap();
    assert!(
        looked_at
            .iter()
            .all(|one| *one == fits(PackKind::Shader, None))
    );
}
