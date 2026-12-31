use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mc_launcher_test_server::{Answer as Reply, Request, Server};

use super::*;
use crate::event::Event;
use crate::net;

const SODIUM: &str = "AANobbMI";
const FILE: &str = "sodium-fabric-0.9.4+mc26.4.jar";

/// A server in place of Modrinth.
struct Trial {
    server: Server,
    modrinth: Modrinth,
    logged: Arc<Mutex<Vec<String>>>,
}

impl Trial {
    fn new() -> Self {
        Self::with_patience(Services::default().patience)
    }

    fn with_patience(patience: Duration) -> Self {
        let server = Server::start();
        let settings = net::Settings {
            first_pause: Duration::from_millis(1),
            http_to_this_computer: true,
            ..net::Settings::default()
        };
        let logged = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&logged);
        let out = Outlet::to(move |event| {
            if let Event::Log(line) = event {
                log.lock().unwrap().push(line.text);
            }
        });
        let services = Services {
            modrinth: server.url("/v2"),
            patience,
            ..Services::default()
        };
        let net = Net::new("unused", settings, |_, _| {}).unwrap();
        Self {
            modrinth: Modrinth::new(services, net, Arc::new(out)),
            server,
            logged,
        }
    }

    fn says(&self, path: &str, answer: &Value) {
        let answer = Reply::status(200).body(answer.to_string());
        self.server.serve(path, [answer]);
    }

    fn asked(&self) -> Vec<Request> {
        self.server.requests()
    }

    /// Waits until so many questions have come.
    async fn is_asked(&self, times: usize) {
        while self.asked().len() < times {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    fn logged(&self) -> Vec<String> {
        self.logged.lock().unwrap().clone()
    }
}

/// The names and values of the query of a request.
fn query(request: &Request) -> HashMap<String, String> {
    let address = format!("http://a{}", request.path);
    let address = reqwest::Url::parse(&address).unwrap();
    address.query_pairs().into_owned().collect()
}

fn fits(kind: Kind) -> Fits {
    Fits {
        kind,
        game: Some("26.4.1".into()),
        loader: Some(LoaderKind::Fabric),
    }
}

fn search(kind: Kind) -> Search {
    Search {
        words: " sodium & co ".into(),
        fits: fits(kind),
        categories: vec![],
        without: vec![],
        among: vec![],
        order: Order::Relevance,
        skip: 0,
        take: 10,
    }
}

/// As Modrinth sent it on 28 Dec 2026, with fewer members.
fn hit() -> Value {
    json!({
        "project_id": SODIUM, "project_type": "mod", "slug": "sodium", "author": "jellysquid3",
        "title": "Sodium", "description": "A high-performance rendering engine.",
        "categories": ["fabric", "optimization"], "downloads": 270_933_383,
        "icon_url": "https://cdn.modrinth.com/data/AANobbMI/icon_96.webp",
        "date_modified": "2026-12-08T17:00:43.905879+00:00",
    })
}

fn build() -> Value {
    json!({
        "id": "Q5eO2uNw", "project_id": SODIUM, "name": "Sodium 0.9.4 for Fabric 26.4",
        "version_number": "mc26.4-0.9.4-fabric", "version_type": "release", "status": "listed",
        "date_published": "2026-12-08T17:00:48.347208Z",
        "game_versions": ["26.4", "26.4.1"], "loaders": ["fabric"],
        "files": [{
            "hashes": { "sha1": "db".repeat(20), "sha512": "E4".repeat(64) },
            "url": "https://cdn.modrinth.com/data/AANobbMI/versions/Q5eO2uNw/sodium.jar",
            "filename": FILE, "primary": true, "size": 2_228_088, "file_type": null,
        }],
        "dependencies": [
            { "version_id": null, "project_id": "P7dR8mSH", "file_name": null, "dependency_type": "required" },
        ],
    })
}

/// The build with one member changed, at a path such as `/files/0/url`.
fn build_with(path: &str, value: Value) -> Value {
    let mut build = build();
    *build.pointer_mut(path).unwrap() = value;
    build
}

#[tokio::test]
async fn a_search_asks_for_what_fits_and_gives_a_page() {
    let trial = Trial::new();
    trial.says(
        "/v2/search",
        &json!({ "hits": [hit()], "total_hits": 4420 }),
    );
    let wanted = Search {
        categories: vec![vec!["optimization".into(), "utility".into()]],
        order: Order::Downloads,
        skip: 20,
        take: 500,
        ..search(Kind::Mod)
    };

    let found = trial.modrinth.search(&wanted).await.unwrap();

    assert_eq!(found.total, 4420);
    let project = Project {
        id: SODIUM.into(),
        slug: "sodium".into(),
        name: "Sodium".into(),
        summary: "A high-performance rendering engine.".into(),
        icon: Some("https://cdn.modrinth.com/data/AANobbMI/icon_96.webp".into()),
        downloads: 270_933_383,
        categories: vec!["fabric".into(), "optimization".into()],
    };
    assert_eq!(found.projects, [project]);
    let asked = query(&trial.asked()[0]);
    let of = |name: &str| asked[name].as_str();
    assert_eq!(of("query"), "sodium & co");
    assert_eq!(
        of("facets"),
        r#"[["project_type:mod"],["categories:fabric"],["versions:26.4.1"],["categories:optimization","categories:utility"]]"#
    );
    assert_eq!(
        (of("index"), of("offset"), of("limit")),
        ("downloads", "20", "100")
    );
}

#[tokio::test]
async fn projects_can_be_left_out_of_a_search_or_be_the_only_ones() {
    let trial = Trial::new();
    trial.says("/v2/search", &json!({ "hits": [], "total_hits": 0 }));
    let ids = [SODIUM, "x\",\"y", "P7dR8mSH"].map(str::to_owned).to_vec();
    let mut wanted = search(Kind::ResourcePack);
    wanted.fits.game = None;
    wanted.without = ids.clone();
    trial.modrinth.search(&wanted).await.unwrap();
    // The longest address that can come of it is one that can be asked.
    wanted.without = (0..1200).map(|at| format!("{at:016}")).collect();
    wanted.without.insert(0, "x".repeat(17));
    trial.modrinth.search(&wanted).await.unwrap();
    (wanted.without, wanted.among) = (vec![], ids);
    trial.modrinth.search(&wanted).await.unwrap();
    // None of these can be an ID, so nothing fits. Modrinth would take an empty list for no filter.
    wanted.among = vec!["a b".into()];
    let found = trial.modrinth.search(&wanted).await.unwrap();
    assert_eq!((found.projects.len(), found.total), (0, 0));

    let asked = trial.asked();
    let facets = |at: usize| query(&asked[at])["facets"].clone();
    assert_eq!(
        facets(0),
        r#"[["project_type:resourcepack"],["project_id!=AANobbMI"],["project_id!=P7dR8mSH"]]"#
    );
    assert_eq!(facets(1).matches("project_id!=").count(), 1000);
    assert!(!facets(1).contains('x'));
    assert_eq!(
        facets(2),
        r#"[["project_type:resourcepack"],["project_id:AANobbMI","project_id:P7dR8mSH"]]"#
    );
    assert_eq!(asked.len(), 3);
}

#[tokio::test]
async fn each_kind_is_searched_and_its_builds_are_asked_for_in_its_own_way() {
    for (kind, facets, loaders) in [
        (
            Kind::Modpack,
            r#"[["project_type:modpack"],["categories:fabric"]]"#,
            r#"["fabric"]"#,
        ),
        (
            Kind::ResourcePack,
            r#"[["project_type:resourcepack"]]"#,
            r#"["minecraft"]"#,
        ),
        (
            Kind::ShaderPack,
            r#"[["project_type:shader"],["categories:iris"]]"#,
            r#"["iris"]"#,
        ),
        (
            Kind::DataPack,
            r#"[["project_type:datapack"]]"#,
            r#"["datapack"]"#,
        ),
    ] {
        let trial = Trial::new();
        trial.says("/v2/search", &json!({ "hits": [], "total_hits": 0 }));
        trial.says("/v2/project/AANobbMI/version", &json!([]));
        let mut wanted = search(kind);
        wanted.fits.game = None;

        trial.modrinth.search(&wanted).await.unwrap();
        trial.modrinth.builds(SODIUM, &wanted.fits).await.unwrap();

        let asked = trial.asked();
        assert_eq!(query(&asked[0])["facets"], facets);
        let builds = query(&asked[1]);
        assert_eq!(builds["loaders"], loaders);
        assert!(
            !builds.contains_key("game_versions"),
            "any version of the game"
        );
    }
}

#[tokio::test]
async fn a_project_has_to_be_in_one_of_each_group_of_categories() {
    let trial = Trial::new();
    trial.says("/v2/search", &json!({ "hits": [], "total_hits": 0 }));
    let mut wanted = search(Kind::ResourcePack);
    let group = |names: &[&str]| names.iter().copied().map(String::from).collect();
    wanted.categories = vec![group(&["themed"]), group(&[]), group(&["8x-", "16x"])];

    trial.modrinth.search(&wanted).await.unwrap();

    assert_eq!(
        query(&trial.asked()[0])["facets"],
        r#"[["project_type:resourcepack"],["versions:26.4.1"],["categories:themed"],["categories:8x-","categories:16x"]]"#
    );
}

#[tokio::test]
async fn many_projects_come_in_few_questions() {
    let trial = Trial::new();
    let sent = |id: &str, title: &str| json!({ "id": id, "slug": "a", "title": title, "description": "", "downloads": 1 });
    let answer = json!([sent(SODIUM, "Sodium"), sent("../x", "Wrong"), { "id": "half" }]);
    trial.says("/v2/projects", &answer);
    let mut ids: Vec<String> = (0..MOST_PROJECTS).map(|at| format!("mod{at}")).collect();
    ids.extend([SODIUM.to_owned(), "../x".to_owned()]);

    let known = trial.modrinth.projects_of(&ids).await.unwrap();

    let names: Vec<_> = known.iter().map(|(id, one)| (&**id, &*one.name)).collect();
    assert_eq!(names, [(SODIUM, "Sodium")]);
    let asked: Vec<Vec<String>> = trial
        .asked()
        .iter()
        .map(|one| serde_json::from_str(&query(one)["ids"]).unwrap())
        .collect();
    let counts: Vec<usize> = asked.iter().map(Vec::len).collect();
    assert_eq!(counts, [MOST_PROJECTS, 1]);
    assert_eq!(asked[1], [SODIUM]);
    assert!(trial.modrinth.projects_of(&[]).await.unwrap().is_empty());
    assert_eq!(trial.asked().len(), 2);
}

#[tokio::test]
async fn the_same_question_at_the_same_time_is_asked_once() {
    let trial = Trial::new();
    let slow = |status| Reply::status(status).after(Duration::from_millis(50));
    let found = json!([hit()]).to_string();
    trial.server.serve("/v2/projects", [slow(200).body(found)]);
    let ids = [SODIUM.to_owned()];
    let ask = || trial.modrinth.projects_of(&ids);
    let (one, other) = tokio::join!(ask(), ask());
    assert_eq!(one.unwrap().len(), 1);
    assert_eq!(other.unwrap().len(), 1);
    assert_eq!(trial.asked().len(), 1);

    // One who no longer waits holds nobody up.
    trial.modrinth.forget();
    let is_gone = Arc::new(AtomicBool::new(false));
    let found = json!([hit()]).to_string();
    let held = Reply::status(200).body(found).once(&is_gone);
    trial.server.serve("/v2/projects", [held]);
    let gives_up = async {
        tokio::select! {
            biased;
            _ = ask() => panic!("nobody has answered yet"),
            () = trial.is_asked(2) => is_gone.store(true, Ordering::SeqCst),
        }
    };
    let ((), other) = tokio::join!(gives_up, ask());
    assert_eq!(other.unwrap().len(), 1);
}

#[tokio::test]
async fn who_waits_for_the_same_question_hears_at_once_why_there_is_no_answer() {
    let trial = Trial::new();
    let is_heard = Arc::new(AtomicBool::new(false));
    let refusal = Reply::status(404).once(&is_heard);
    trial.server.serve("/v2/search", [refusal]);
    let looked = search(Kind::Mod);
    let ask = || trial.modrinth.search(&looked);
    let answers = async {
        trial.is_asked(1).await;
        is_heard.store(true, Ordering::SeqCst);
    };
    let (one, other, ()) = tokio::join!(ask(), ask(), answers);
    assert_eq!(one.unwrap_err(), other.unwrap_err());
    assert_eq!(trial.asked().len(), 1);
    // Whoever asks later asks anew.
    ask().await.unwrap_err();
    assert_eq!(trial.asked().len(), 2);
}

#[tokio::test]
async fn a_question_that_hangs_holds_nobody_up() {
    let trial = Trial::with_patience(Duration::from_secs(5));
    let is_over = Arc::new(AtomicBool::new(false));
    let found = json!([hit()]).to_string();
    let hangs = || Reply::status(200).body(found.clone()).once(&is_over);
    let good = || Reply::status(200).body(found.clone());
    trial.server.serve("/v2/projects", [hangs(), good()]);
    let ids = [SODIUM.to_owned()];
    let ask = || trial.modrinth.projects_of(&ids);
    let others = async {
        trial.is_asked(1).await;
        // The same question is soon asked again.
        assert_eq!(ask().await.unwrap().len(), 1);
        assert!(!is_over.load(Ordering::SeqCst));
        is_over.store(true, Ordering::SeqCst);
    };
    let (first, ()) = tokio::join!(ask(), others);
    first.unwrap();
}

#[tokio::test]
async fn an_old_failure_is_not_told_while_another_one_still_asks() {
    let trial = Trial::with_patience(Duration::from_secs(5));
    let [is_refused, is_over] = [(); 2].map(|()| Arc::new(AtomicBool::new(false)));
    let good = Reply::status(200).body(json!([hit()]).to_string());
    let refusal = Reply::status(404).once(&is_refused);
    let answers = [refusal, good.clone().once(&is_over), good];
    trial.server.serve("/v2/projects", answers);
    let ids = [SODIUM.to_owned()];
    let ask = || trial.modrinth.projects_of(&ids);
    let has_failed = tokio::sync::Notify::new();
    let first = async {
        ask().await.unwrap_err();
        has_failed.notify_one();
    };
    let later = async {
        // The second one no longer waits for the first.
        trial.is_asked(2).await;
        is_refused.store(true, Ordering::SeqCst);
        has_failed.notified().await;
        assert_eq!(ask().await.unwrap().len(), 1);
        is_over.store(true, Ordering::SeqCst);
    };
    let ((), second, ()) = tokio::join!(first, ask(), later);
    assert_eq!(second.unwrap().len(), 1);
}

#[tokio::test]
async fn who_asks_anew_or_something_else_waits_for_no_question_from_before() {
    let trial = Trial::with_patience(Duration::from_secs(300));
    let is_over = Arc::new(AtomicBool::new(false));
    let good = Reply::status(200).body(json!([hit()]).to_string());
    let answers = [good.clone().once(&is_over), good];
    trial.server.serve("/v2/projects", answers);
    let ids = [SODIUM.to_owned()];
    let ask = || trial.modrinth.projects_of(&ids);
    let empty = json!({ "hits": [], "total_hits": 0 });
    trial.says("/v2/search", &empty);
    let looked = search(Kind::Mod);
    // Far less than those with the same question wait for each other.
    let soon = Duration::from_secs(10);
    let anew = async {
        trial.is_asked(1).await;
        // Another question has nothing to do with it.
        let other = timeout(soon, trial.modrinth.search(&looked)).await;
        other.unwrap().unwrap();
        trial.modrinth.forget();
        let answer = timeout(soon, ask()).await;
        assert_eq!(answer.unwrap().unwrap().len(), 1);
        is_over.store(true, Ordering::SeqCst);
    };
    let (first, ()) = tokio::join!(ask(), anew);
    first.unwrap();
}

#[tokio::test]
async fn a_project_that_a_search_has_found_is_not_asked_for_again() {
    let trial = Trial::new();
    trial.says("/v2/search", &json!({ "hits": [hit()], "total_hits": 1 }));
    let mut other = hit();
    other["project_id"] = json!("YL57xq9U");
    trial.says("/v2/projects", &json!([other]));
    let found = trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    let ids = [SODIUM.to_owned(), "YL57xq9U".to_owned()];

    let known = trial.modrinth.projects_of(&ids[..1]).await.unwrap();
    assert_eq!(known[SODIUM], found.projects[0]);
    assert_eq!(trial.asked().len(), 1, "the search alone");

    // Only the one that is not known yet is asked for, and once.
    for _ in 0..2 {
        assert_eq!(trial.modrinth.projects_of(&ids).await.unwrap().len(), 2);
    }
    let asked = trial.asked();
    assert_eq!(asked.len(), 2);
    assert_eq!(query(&asked[1])["ids"], r#"["YL57xq9U"]"#);

    trial.modrinth.forget();
    trial.modrinth.projects_of(&ids).await.unwrap();
    let asked = trial.asked();
    assert_eq!(query(&asked[2])["ids"], json!(ids).to_string());
}

#[tokio::test]
async fn a_project_is_known_as_long_as_the_newest_answer_that_has_it() {
    let trial = Trial::new();
    let now = Instant::now();
    let named = |name: &str| {
        let mut hit = hit();
        hit["title"] = json!(name);
        vec![hit]
    };
    let kept = || {
        let seen = trial.modrinth.seen();
        seen.get(SODIUM).map(|(_, project)| project.name.clone())
    };
    let ago = |seconds| now.checked_sub(Duration::from_secs(seconds)).unwrap();

    trial.modrinth.projects_in(named("Old"), ago(200));
    assert_eq!(kept().as_deref(), Some("Old"));
    trial.modrinth.projects_in(named("New"), ago(60));
    assert_eq!(kept().as_deref(), Some("New"));
    // The older answer is read again.
    trial.modrinth.projects_in(named("Old"), ago(200));
    assert_eq!(kept().as_deref(), Some("New"));

    trial.modrinth.forget();
    trial.modrinth.projects_in(named("Old"), ago(300));
    assert_eq!(kept(), None);

    // An answer that is read again from memory is as old as it is.
    trial.says("/v2/search", &json!({ "hits": [hit()], "total_hits": 1 }));
    trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    let came = Instant::now();
    trial.modrinth.seen().clear();
    trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    assert_eq!(trial.asked().len(), 1);
    assert!(trial.modrinth.seen()[SODIUM].0 <= came);
}

#[tokio::test]
async fn a_project_comes_with_all_about_it_and_one_that_is_gone_is_nothing() {
    let trial = Trial::new();
    let mut sent = hit();
    let members = sent.as_object_mut().unwrap();
    let id = members.remove("project_id").unwrap();
    members.insert("id".into(), id);
    members.insert("body".into(), json!("**Sodium**"));
    members.insert("game_versions".into(), json!(["26.4", "26.4.1"]));
    members.insert("updated".into(), json!("2026-12-08T17:00:43.905879Z"));
    trial.says("/v2/project/AANobbMI", &sent);

    let details = trial.modrinth.project(SODIUM).await.unwrap().unwrap();

    assert_eq!(
        (&*details.project.name, &*details.about),
        ("Sodium", "**Sodium**")
    );
    assert_eq!(details.games, ["26.4", "26.4.1"]);
    assert_eq!(details.updated, 1_796_749_243);
    assert_eq!(trial.modrinth.project("nothing1").await.unwrap(), None);
    assert_eq!(
        trial
            .modrinth
            .builds("nothing1", &fits(Kind::Mod))
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn builds_come_with_their_file_and_what_they_need_the_newest_first() {
    let trial = Trial::new();
    let mut older = build_with("/date_published", json!("2026-11-01T00:00:00Z"));
    older["version_type"] = json!("beta");
    trial.says("/v2/project/AANobbMI/version", &json!([older, build()]));

    let builds = trial
        .modrinth
        .builds(SODIUM, &fits(Kind::Mod))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(builds.len(), 2);
    assert_eq!(builds[1].stage, Stage::Beta);
    let newest = &builds[0];
    assert_eq!((&*newest.id, &*newest.project), ("Q5eO2uNw", SODIUM));
    assert_eq!(newest.version, "mc26.4-0.9.4-fabric");
    assert_eq!(
        (newest.stage, newest.published),
        (Stage::Release, 1_796_749_248)
    );
    assert_eq!(newest.games, ["26.4", "26.4.1"]);
    let needed = Dependency {
        kind: DependencyKind::Required,
        project: Some("P7dR8mSH".into()),
        build: None,
    };
    assert_eq!(newest.needs, [needed]);
    let download = newest.file.into_folder(Path::new("mods")).unwrap();
    assert_eq!(download.target, Path::new("mods").join(FILE));
    let (sha1, sha512) = ("db".repeat(20), "e4".repeat(64));
    assert_eq!(
        download.expected,
        net::Expected::both(2_228_088, &sha1, &sha512).unwrap()
    );
    let asked = query(&trial.asked()[0]);
    assert_eq!(asked["loaders"], r#"["fabric"]"#);
    assert_eq!(asked["game_versions"], r#"["26.4.1"]"#);
    assert_eq!(asked["include_changelog"], "false");
}

#[tokio::test]
async fn the_builds_for_several_versions_come_with_one_question() {
    let trial = Trial::new();
    trial.says("/v2/project/AANobbMI/version", &json!([build()]));
    let games = ["26.4.1".to_owned(), "1.20.1".to_owned()];

    let builds = trial
        .modrinth
        .builds_for(SODIUM, LoaderKind::Fabric, &games);
    assert_eq!(builds.await.unwrap().unwrap().len(), 1);

    let asked = query(&trial.asked()[0]);
    assert_eq!(asked["loaders"], r#"["fabric"]"#);
    assert_eq!(asked["game_versions"], r#"["26.4.1","1.20.1"]"#);
    assert_eq!(trial.asked().len(), 1);
}

#[tokio::test]
async fn the_file_of_a_build_is_the_main_one_or_else_the_first() {
    let file = |name: &str, primary: bool| {
        let mut file = build()["files"][0].clone();
        file["filename"] = json!(name);
        file["primary"] = json!(primary);
        file
    };
    for (files, name) in [
        (
            json!([file("sources.jar", false), file("mod.jar", true)]),
            "mod.jar",
        ),
        (
            json!([file("first.jar", false), file("second.jar", false)]),
            "first.jar",
        ),
    ] {
        let trial = Trial::new();
        trial.says(
            "/v2/project/AANobbMI/version",
            &json!([build_with("/files", files)]),
        );
        let builds = trial
            .modrinth
            .builds(SODIUM, &fits(Kind::Mod))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(builds[0].file.name, name);
    }
}

#[tokio::test]
async fn what_is_not_safe_or_makes_no_sense_is_left_out_and_the_rest_stays() {
    let trial = Trial::new();
    let bad = [
        build_with("/files/0/filename", json!("../../evil.jar")),
        build_with("/files/0/filename", json!("evil.jar:stream")),
        build_with("/files/0/url", json!("https://example.org/sodium.jar")),
        build_with(
            "/files/0/url",
            json!("https://name\u{40}cdn.modrinth.com/sodium.jar"),
        ),
        build_with("/files/0/hashes/sha512", json!("e4")),
        build_with("/files/0/hashes/sha1", json!("not a hash")),
        build_with("/files", json!([])),
        build_with("/id", json!("../other")),
        build_with("/project_id", json!("")),
        build_with("/version_type", json!("nightly")),
        build_with("/date_published", json!("yesterday")),
        build_with("/dependencies/0/project_id", json!("a/b")),
        build_with("/dependencies/0/version_id", json!("a/b")),
        build_with("/dependencies/0/dependency_type", json!("wished")),
        json!("no build"),
    ];
    let count = bad.len();
    let mut all = bad.to_vec();
    // A file alone cannot be looked up, and nothing is missing without it.
    all.push(build_with("/dependencies/0/project_id", Value::Null));
    trial.says("/v2/project/AANobbMI/version", &json!(all));

    let builds = trial
        .modrinth
        .builds(SODIUM, &fits(Kind::Mod))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0].needs, []);
    let line = format!("Modrinth: {count} of {} builds cannot be used", count + 1);
    assert_eq!(trial.logged(), [line]);
}

#[tokio::test]
async fn a_picture_from_another_server_is_left_out() {
    let trial = Trial::new();
    let mut other = hit();
    other["icon_url"] = json!("https://example.org/icon.png");
    let mut bad = hit();
    bad["project_id"] = json!("a/b");
    trial.says(
        "/v2/search",
        &json!({ "hits": [other, bad], "total_hits": 2 }),
    );

    let found = trial.modrinth.search(&search(Kind::Mod)).await.unwrap();

    assert_eq!(found.projects.len(), 1);
    assert_eq!(found.projects[0].icon, None);
}

#[test]
fn only_an_address_of_modrinth_over_https_is_used() {
    let hosts = Services::default().hosts;
    assert!(is_ours("https://cdn.modrinth.com/data/a.jar", &hosts));
    for address in [
        "http://cdn.modrinth.com/data/a.jar",
        "ftp://cdn.modrinth.com/a.jar",
        "https://name:word\u{40}cdn.modrinth.com/a.jar",
        "https://name\u{40}cdn.modrinth.com/a.jar",
        "https://cdn.modrinth.com.example.org/a.jar",
        "https://127.0.0.1/a.jar",
        "data/a.jar",
    ] {
        assert!(!is_ours(address, &hosts), "{address}");
    }
    // A test has its server on this computer.
    assert!(is_ours(
        "http://127.0.0.1:5000/a.jar",
        &["127.0.0.1".into()]
    ));
}

#[tokio::test]
async fn one_build_is_found_by_its_id() {
    let trial = Trial::new();
    trial.says("/v2/version/Q5eO2uNw", &build());

    let found = trial.modrinth.build("Q5eO2uNw").await.unwrap();

    assert_eq!(found.unwrap().project, SODIUM);
    assert_eq!(trial.modrinth.build("gone").await.unwrap(), None);
    assert_eq!(trial.modrinth.build("../search").await.unwrap(), None);
    assert_eq!(trial.asked().len(), 2);
}

#[tokio::test]
async fn no_more_is_given_than_was_asked_for() {
    let trial = Trial::new();
    let hits = vec![hit(); 200];
    trial.says("/v2/search", &json!({ "hits": hits, "total_hits": 200 }));
    let mut few = search(Kind::Mod);
    few.take = 3;

    let found = trial.modrinth.search(&few).await.unwrap();

    assert_eq!((found.projects.len(), found.total), (3, 200));
}

#[tokio::test]
async fn a_name_that_is_no_part_of_an_address_gives_way_to_the_id() {
    let trial = Trial::new();
    let mut odd = hit();
    odd["slug"] = json!("../../x?y");
    trial.says("/v2/search", &json!({ "hits": [odd], "total_hits": 1 }));

    let found = trial.modrinth.search(&search(Kind::Mod)).await.unwrap();

    assert_eq!(found.projects[0].slug, SODIUM);
}

#[tokio::test]
async fn a_build_says_what_it_is_to_others() {
    let trial = Trial::new();
    let of = |kind: &str, project: Option<&str>, build: Option<&str>| json!({ "dependency_type": kind, "project_id": project, "version_id": build });
    let sent = json!([
        of("required", Some("a1"), None),
        of("optional", Some("a2"), Some("b2")),
        of("incompatible", Some("a3"), None),
        of("embedded", None, Some("b4")),
    ]);
    let build = build_with("/dependencies", sent);
    trial.says("/v2/project/AANobbMI/version", &json!([build]));

    let builds = trial.modrinth.builds(SODIUM, &fits(Kind::Mod)).await;

    let needs = &builds.unwrap().unwrap()[0].needs;
    let read: Vec<_> = needs
        .iter()
        .map(|one| (one.kind, one.project.as_deref(), one.build.as_deref()))
        .collect();
    let expected = [
        (DependencyKind::Required, Some("a1"), None),
        (DependencyKind::Optional, Some("a2"), Some("b2")),
        (DependencyKind::Incompatible, Some("a3"), None),
        (DependencyKind::Embedded, None, Some("b4")),
    ];
    assert_eq!(read, expected);
}

#[test]
fn each_order_has_its_name() {
    let names = [
        Order::Relevance,
        Order::Downloads,
        Order::Follows,
        Order::Newest,
        Order::Updated,
    ];
    let expected = ["relevance", "downloads", "follows", "newest", "updated"];
    assert_eq!(names.map(index), expected);
}

#[tokio::test]
async fn a_project_that_makes_no_sense_is_not_kept_and_a_question_about_files_needs_an_answer() {
    let trial = Trial::new();
    let answers = ["{}", "{}"].map(|body| Reply::status(200).body(body));
    trial.server.serve("/v2/project/AANobbMI", answers);

    for _ in 0..2 {
        let error = trial.modrinth.project(SODIUM).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::WrongContent);
    }
    assert_eq!(trial.asked().len(), 2);
    // With a 404 nobody knows whether Modrinth has them.
    for _ in 0..2 {
        let error = trial.modrinth.builds_of(&["00".repeat(64)]).await;
        assert_eq!(error.unwrap_err().code, ErrorCode::WrongContent);
    }
    assert_eq!(trial.asked().len(), 4);
}

#[tokio::test]
async fn an_id_that_is_none_asks_nothing() {
    let trial = Trial::new();
    for id in ["", "..", "a/b", "a?b", "a b", "ä", &"a".repeat(65)] {
        assert_eq!(trial.modrinth.project(id).await.unwrap(), None, "{id}");
        assert_eq!(
            trial.modrinth.builds(id, &fits(Kind::Mod)).await.unwrap(),
            None
        );
    }
    assert_eq!(trial.modrinth.builds_of(&[]).await.unwrap(), HashMap::new());
    let mods = fits(Kind::Mod);
    let none = trial.modrinth.newest_of(&[], &mods, Stage::Release);
    assert_eq!(none.await.unwrap(), HashMap::new());
    assert!(trial.asked().is_empty());
}

#[tokio::test]
async fn files_are_looked_up_by_their_hash_in_one_question() {
    let trial = Trial::new();
    let known = "e4".repeat(64);
    let hashes = [known.clone(), "00".repeat(64)];
    trial.says("/v2/version_files", &json!({ &known: build() }));

    let builds = trial.modrinth.builds_of(&hashes).await.unwrap();

    assert_eq!(builds.len(), 1);
    assert_eq!(builds[&known].version, "mc26.4-0.9.4-fabric");
    let asked = trial.asked();
    assert_eq!(asked.len(), 1);
    let question: Value = serde_json::from_slice(&asked[0].body).unwrap();
    assert_eq!(question, json!({ "hashes": hashes, "algorithm": "sha512" }));
}

#[tokio::test]
async fn a_build_comes_with_the_very_file_that_was_asked_about() {
    let trial = Trial::new();
    let (main, second, none) = ("e4".repeat(64), "ab".repeat(64), "00".repeat(64));
    let mut build = build();
    let mut other = build["files"][0].clone();
    other["primary"] = json!(false);
    other["filename"] = json!("other.jar");
    other["hashes"]["sha512"] = json!(second);
    build["files"].as_array_mut().unwrap().push(other);
    let known = json!({ &main: build, &second: build, &none: build });
    trial.says("/v2/version_files", &known);

    let hashes = [main.clone(), second.clone(), none];
    let builds = trial.modrinth.builds_of(&hashes).await.unwrap();

    assert_eq!(builds.len(), 2);
    assert_eq!(builds[&main].file.name, FILE);
    assert_eq!(builds[&second].file.name, "other.jar");
    assert!(builds[&main].is_main && !builds[&second].is_main);
}

#[tokio::test]
async fn of_a_data_pack_with_a_resource_pack_each_kind_gets_its_own_file() {
    let trial = Trial::new();
    let mut build = build();
    build["loaders"] = json!(["datapack", "minecraft"]);
    let mut pack = build["files"][0].clone();
    let sha512 = "ab".repeat(64);
    pack["primary"] = json!(false);
    pack["filename"] = json!("rp.zip");
    pack["file_type"] = json!("required-resource-pack");
    pack["hashes"]["sha512"] = json!(sha512);
    build["files"].as_array_mut().unwrap().push(pack);
    trial.says("/v2/project/AANobbMI/version", &json!([build]));
    let newest = json!({ "00".repeat(64): build });
    trial.says("/v2/version_files/update", &newest);
    trial.says("/v2/version_files", &json!({ &sha512: build }));

    let modrinth = &trial.modrinth;
    for (kind, name) in [(Kind::ResourcePack, "rp.zip"), (Kind::DataPack, FILE)] {
        let builds = modrinth.builds(SODIUM, &fits(kind)).await.unwrap().unwrap();
        assert_eq!((&*builds[0].file.name, builds[0].is_main), (name, true));
        let hashes = ["00".repeat(64)];
        let fits = fits(kind);
        let newest = modrinth.newest_of(&hashes, &fits, Stage::Release).await;
        assert_eq!(newest.unwrap()[&hashes[0]].file.name, name);
    }
    let known = modrinth.builds_of(std::slice::from_ref(&sha512)).await;
    assert!(known.unwrap()[&sha512].is_main);
}

#[tokio::test]
async fn what_adds_to_a_resource_pack_does_not_stand_for_it() {
    // As Patrix 32x is on Modrinth.
    let trial = Trial::new();
    let mut build = build();
    build["loaders"] = json!(["minecraft"]);
    build["files"][0]["filename"] = json!("basic.zip");
    let mut more = build["files"][0].clone();
    let sha512 = "ab".repeat(64);
    more["primary"] = json!(false);
    more["filename"] = json!("addon.zip");
    more["file_type"] = json!("optional-resource-pack");
    more["hashes"]["sha512"] = json!(sha512);
    build["files"].as_array_mut().unwrap().push(more);
    trial.says("/v2/project/AANobbMI/version", &json!([build]));
    trial.says("/v2/version_files", &json!({ &sha512: build }));

    let modrinth = &trial.modrinth;
    let builds = modrinth.builds(SODIUM, &fits(Kind::ResourcePack)).await;
    let first = &builds.unwrap().unwrap()[0];
    assert_eq!((&*first.file.name, first.is_main), ("basic.zip", true));
    let known = modrinth.builds_of(std::slice::from_ref(&sha512)).await;
    assert!(!known.unwrap()[&sha512].is_main);
}

#[tokio::test]
async fn the_newest_builds_are_no_less_finished_than_asked_for() {
    for (least, stages) in [
        (Stage::Release, json!(["release"])),
        (Stage::Beta, json!(["release", "beta"])),
        (Stage::Alpha, json!(["release", "beta", "alpha"])),
    ] {
        let trial = Trial::new();
        let hash = "00".repeat(64);
        trial.says("/v2/version_files/update", &json!({ &hash: build() }));

        let hashes = [hash.clone()];
        let newest = trial
            .modrinth
            .newest_of(&hashes, &fits(Kind::Mod), least)
            .await;

        assert_eq!(newest.unwrap()[&hash].id, "Q5eO2uNw");
        let question: Value = serde_json::from_slice(&trial.asked()[0].body).unwrap();
        let expected = json!({
            "hashes": hashes, "algorithm": "sha512", "version_types": stages,
            "loaders": ["fabric"], "game_versions": ["26.4.1"],
        });
        assert_eq!(question, expected);
    }
}

#[tokio::test]
async fn the_same_question_is_answered_from_memory_for_a_while() {
    let mut trial = Trial::new();
    trial.says("/v2/search", &json!({ "hits": [hit()], "total_hits": 1 }));
    trial.says("/v2/version_files", &json!({}));

    let first = trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    let again = trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    assert_eq!(first, again);
    assert_eq!(trial.modrinth.project("nothing1").await.unwrap(), None);
    assert_eq!(trial.modrinth.project("nothing1").await.unwrap(), None);
    assert_eq!(trial.asked().len(), 2);
    // Another page and another hash are other questions.
    let next = Search {
        skip: 10,
        ..search(Kind::Mod)
    };
    trial.modrinth.search(&next).await.unwrap();
    for hash in ["00", "11"] {
        trial.modrinth.builds_of(&[hash.repeat(64)]).await.unwrap();
    }
    assert_eq!(trial.asked().len(), 5);

    trial.modrinth.recent = Recent::new(Duration::ZERO, KEPT);
    trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    trial.modrinth.search(&search(Kind::Mod)).await.unwrap();
    assert_eq!(trial.asked().len(), 7);
}

#[tokio::test]
async fn an_answer_that_cannot_be_read_is_an_error_and_is_not_kept() {
    let trial = Trial::new();
    let good = json!({ "hits": [], "total_hits": 0 }).to_string();
    let answers = ["<html>", &good].map(|body| Reply::status(200).body(body));
    trial.server.serve("/v2/search", answers);

    let error = trial.modrinth.search(&search(Kind::Mod)).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert_eq!(
        error.message,
        "MC Launcher cannot read what Modrinth sent. Try again later."
    );
    assert!(trial.modrinth.search(&search(Kind::Mod)).await.is_ok());
}

#[tokio::test]
async fn it_asks_no_more_often_than_modrinth_allows() {
    let mut trial = Trial::new();
    // Modrinth allows 300.
    let rate = trial.modrinth.budget.rate();
    assert_eq!(rate, (250, Duration::from_secs(60)));
    let period = Duration::from_millis(300);
    trial.modrinth.budget = Budget::new(2, period);

    // When the questions arrive depends on how busy the computer is, and how long all of them take does not.
    let began = std::time::Instant::now();
    for id in ["a", "b", "c"] {
        trial.modrinth.project(id).await.unwrap();
    }

    assert!(began.elapsed() >= period);
    assert_eq!(trial.asked().len(), 3);
}

#[test]
fn a_mod_has_a_page_when_its_id_is_one() {
    let page = Some("https://modrinth.com/mod/AANobbMI".to_owned());
    assert_eq!(page_of("AANobbMI"), page);
    for wrong in ["", "../user", "a/b", "a?b", "a b"] {
        assert_eq!(page_of(wrong), None, "{wrong}");
    }
}
