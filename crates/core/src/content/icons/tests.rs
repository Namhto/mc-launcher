use std::fs::File;
use std::sync::Mutex;

use mc_launcher_test_server::{Answer as Reply, Server};
use serde_json::{Value, json};

use super::super::Services;
use super::super::about::tests::{a_mod, a_mod_with};
use super::super::modrinth::Modrinth;
use super::super::packs::tests::{a_pack, zip};
use super::super::picture::tests::png;
use super::*;
use crate::event::Event;
use crate::net;

/// A launcher whose Modrinth is a server here.
struct Trial {
    folder: tempfile::TempDir,
    server: Server,
    modrinth: Modrinth,
    icons: Icons,
    logged: Arc<Mutex<Vec<String>>>,
}

impl Trial {
    /// Modrinth has these projects, each with the address of its icon.
    fn new(projects: &[(&str, Value)]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("cache")).unwrap();
        let server = Server::start();
        let sent = projects.iter().map(|(id, icon)| {
            let icon = icon.as_str().map(|path| server.url(path));
            json!({ "id": id, "slug": id, "title": id, "description": "", "downloads": 1, "icon_url": icon })
        });
        let sent = Value::Array(sent.collect()).to_string();
        server.serve("/v2/projects", [Reply::status(200).body(sent)]);

        let settings = net::Settings {
            http_to_this_computer: true,
            ..net::Settings::default()
        };
        let logged = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&logged);
        let out = Arc::new(Outlet::to(move |event| {
            if let Event::Log(line) = event {
                log.lock().unwrap().push(line.text);
            }
        }));
        let patience = Duration::from_secs(5);
        let services = Services {
            modrinth: server.url("/v2"),
            hosts: vec!["127.0.0.1".into()],
            patience,
        };
        let net = Net::new("unused", settings, |_, _| {}).unwrap();
        Self {
            modrinth: Modrinth::new(services, net.clone(), Arc::clone(&out)),
            icons: Icons::new(folder.path(), net, out, patience),
            folder,
            server,
            logged,
        }
    }

    fn has(&self, path: &str, status: u16, picture: &[u8]) {
        let answer = Reply::status(status).body(picture.to_vec());
        self.server.serve(path, [answer]);
    }

    async fn fetch(&self, projects: &[&str]) -> Vec<Option<String>> {
        let projects = projects.iter().map(|id| (*id).to_owned()).collect();
        self.icons.fetch(&self.modrinth, projects).await
    }

    async fn kept(&self, id: &str) -> Icon {
        let of = vec![IconOf::Project(id.to_owned())];
        kept(self.folder.path(), of).await.remove(0)
    }

    /// What is kept for this project was asked for so long ago.
    fn is_of(&self, id: &str, age: Duration) {
        let file = File::options()
            .write(true)
            .open(place_of(self.folder.path(), id));
        file.unwrap().set_modified(SystemTime::now() - age).unwrap();
    }

    fn logged(&self) -> Vec<String> {
        self.logged.lock().unwrap().clone()
    }
}

fn nothing(is_fresh: bool) -> Icon {
    Icon {
        picture: None,
        is_fresh,
    }
}

#[tokio::test]
async fn an_icon_is_fetched_once_and_kept() {
    let trial = Trial::new(&[
        ("Sodium", json!("/sodium.png")),
        ("Iris", json!("/iris.png")),
    ]);
    let (sodium, iris) = (png(1, 1), png(2, 2));
    trial.has("/sodium.png", 200, &sodium);
    trial.has("/iris.png", 200, &iris);
    assert_eq!(trial.kept("Sodium").await, nothing(false));

    let fetched = trial.fetch(&["Iris", "Sodium"]).await;

    assert_eq!(fetched, [address_of(&iris), address_of(&sodium)]);
    let asked = trial.server.requests().len();
    assert_eq!(asked, 3, "one question for both, and their pictures");
    let there = Icon {
        picture: address_of(&sodium),
        is_fresh: true,
    };
    assert_eq!(trial.kept("Sodium").await, there);
    // Windows takes this for the same name.
    assert_eq!(trial.kept("sodium").await, nothing(false));
    assert_eq!(trial.server.requests().len(), asked, "a look asks nobody");
    assert_eq!(trial.logged(), Vec::<String>::new());
}

#[tokio::test]
async fn an_old_icon_is_shown_until_there_is_a_new_one() {
    let trial = Trial::new(&[("Sodium", json!("/sodium.png"))]);
    trial.has("/sodium.png", 200, &png(1, 1));
    trial.fetch(&["Sodium"]).await;
    trial.is_of("Sodium", FRESH + Duration::from_secs(60));

    let old = Icon {
        picture: address_of(&png(1, 1)),
        is_fresh: false,
    };
    assert_eq!(trial.kept("Sodium").await, old);
    // Without an answer it stays, and the next look asks again.
    trial.has("/sodium.png", 500, b"");
    assert_eq!(
        trial.fetch(&["Sodium"]).await,
        std::slice::from_ref(&old.picture)
    );
    assert_eq!(trial.kept("Sodium").await, old);
    assert!(trial.logged()[0].starts_with("1 icons did not come"));

    trial.has("/sodium.png", 200, &png(2, 2));
    let new = address_of(&png(2, 2));
    assert_eq!(trial.fetch(&["Sodium"]).await, std::slice::from_ref(&new));
    let there = Icon {
        picture: new,
        is_fresh: true,
    };
    assert_eq!(trial.kept("Sodium").await, there);
}

#[tokio::test]
async fn that_a_project_has_no_icon_is_kept_as_well() {
    let elsewhere = json!("/elsewhere.png");
    let trial = Trial::new(&[
        ("none", Value::Null),
        ("gone", elsewhere),
        ("drawn", json!("/drawn.svg")),
    ]);
    trial.has("/elsewhere.png", 404, b"");
    trial.has("/drawn.svg", 200, b"<svg/>");

    let fetched = trial
        .fetch(&["none", "gone", "drawn", "unknown", "../x"])
        .await;

    assert_eq!(fetched, vec![None; 5]);
    for id in ["none", "gone", "drawn", "unknown"] {
        assert_eq!(trial.kept(id).await, nothing(true), "{id}");
    }
    let icons = fs::read_dir(trial.folder.path().join("cache").join("icons"));
    let mut names = icons.unwrap().map(|one| one.unwrap().file_name());
    assert!(names.all(|name| name.len() == 40), "an ID is never a path");
}

#[tokio::test]
async fn the_icon_of_a_project_that_is_gone_stays() {
    let trial = Trial::new(&[]);
    let place = place_of(trial.folder.path(), "Sodium");
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    fs::write(place, png(1, 1)).unwrap();
    trial.is_of("Sodium", FRESH * 2);

    let icon = address_of(&png(1, 1));
    assert_eq!(trial.fetch(&["Sodium"]).await, std::slice::from_ref(&icon));
    let there = Icon {
        picture: icon,
        is_fresh: true,
    };
    assert_eq!(trial.kept("Sodium").await, there);
}

#[tokio::test]
async fn without_an_answer_nothing_is_kept() {
    let trial = Trial::new(&[]);
    trial.has("/v2/projects", 400, b"");
    assert_eq!(trial.fetch(&["Sodium", "Iris"]).await, [None, None]);
    assert_eq!(trial.kept("Sodium").await, nothing(false));
    let logged = trial.logged();
    assert_eq!(logged.len(), 1);
    assert!(
        logged[0].starts_with("the icons of 2 projects: "),
        "{logged:?}"
    );
}

#[tokio::test]
async fn an_answer_that_is_too_long_is_not_read_to_its_end() {
    let trial = Trial::new(&[("Sodium", json!("/sodium.png"))]);
    let mut heavy = png(1, 1);
    heavy.resize(picture::LARGEST + 1, 0);
    trial.has("/sodium.png", 200, &heavy);
    assert_eq!(trial.fetch(&["Sodium"]).await, [None]);
    // One that was read and is no picture would be kept as such.
    assert_eq!(trial.kept("Sodium").await, nothing(false));
}

#[tokio::test]
async fn a_damaged_file_among_the_icons_is_no_picture() {
    let trial = Trial::new(&[]);
    let place = place_of(trial.folder.path(), "Sodium");
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    fs::write(place, b"<script>").unwrap();
    assert_eq!(trial.kept("Sodium").await, nothing(true));
}

#[tokio::test]
async fn a_pack_shows_its_picture() {
    let folder = tempfile::tempdir().unwrap();
    let packs = folder.path().join("instances/pvp/.minecraft/resourcepacks");
    fs::create_dir_all(packs.join("Folder")).unwrap();
    let picture = png(64, 64);
    let huge = png(4000, 64);
    let with = |picture: &[u8]| zip(&[("pack.mcmeta", b"{}"), ("pack.png", picture)]);
    fs::write(packs.join("Fancy.zip"), with(&picture)).unwrap();
    fs::write(packs.join("Huge.zip"), with(&huge)).unwrap();
    fs::write(packs.join("Plain.zip"), a_pack("Plain", 15)).unwrap();
    fs::write(packs.join("Folder/pack.mcmeta"), "{}").unwrap();
    fs::write(packs.join("Folder/pack.png"), &picture).unwrap();
    fs::write(packs.parent().unwrap().join("out.zip"), with(&picture)).unwrap();

    for (instance, name, expected) in [
        ("pvp", "Fancy.zip", address_of(&picture)),
        ("pvp", "Folder", address_of(&picture)),
        ("pvp", "Huge.zip", None),
        ("pvp", "Plain.zip", None),
        ("pvp", "gone.zip", None),
        ("pvp", "../out.zip", None),
        ("../pvp", "Fancy.zip", None),
    ] {
        let of = IconOf::Pack {
            instance: instance.into(),
            file: name.into(),
        };
        let found = kept(folder.path(), vec![of]).await;
        assert_eq!(found[0].picture, expected, "{instance} {name}");
        assert!(found[0].is_fresh);
    }
}

#[tokio::test]
async fn a_world_shows_the_picture_that_the_game_took() {
    let folder = tempfile::tempdir().unwrap();
    let saves = folder.path().join("instances/pvp/.minecraft/saves");
    let picture = png(64, 64);
    let put = |world: &str, picture: &[u8]| {
        fs::create_dir_all(saves.join(world)).unwrap();
        fs::write(saves.join(world).join("level.dat"), "").unwrap();
        fs::write(saves.join(world).join("icon.png"), picture).unwrap();
    };
    put("Mine", &picture);
    put("Huge", &[&picture[..], &vec![0; picture::LARGEST]].concat());
    put("Text", b"no picture");
    put("../Outside", &picture);

    for (instance, name, expected) in [
        ("pvp", "Mine", address_of(&picture)),
        ("pvp", "Huge", None),
        ("pvp", "Text", None),
        ("pvp", "Gone", None),
        ("pvp", "../Outside", None),
        ("../pvp", "Mine", None),
    ] {
        let of = IconOf::World {
            instance: instance.into(),
            folder: name.into(),
        };
        let found = kept(folder.path(), vec![of]).await;
        assert_eq!(found[0].picture, expected, "{instance} {name}");
        assert!(found[0].is_fresh);
    }
}

#[tokio::test]
async fn a_file_shows_the_icon_inside_it() {
    let folder = tempfile::tempdir().unwrap();
    let mods = folder.path().join("instances/modded/.minecraft/mods");
    fs::create_dir_all(&mods).unwrap();
    let about = r#"{ "id": "lamps", "icon": "icon.png" }"#;
    let icon = png(3, 3);
    let file = a_mod_with(about, &[("icon.png", &icon)]);
    fs::write(mods.join("lamps.jar"), &file).unwrap();
    fs::write(mods.join("off.jar.disabled"), &file).unwrap();
    fs::write(mods.join("plain.jar"), a_mod(r#"{ "id": "plain" }"#)).unwrap();
    fs::write(mods.join("broken.jar"), "no archive").unwrap();
    fs::write(mods.join("other.txt"), &file).unwrap();
    fs::write(mods.parent().unwrap().join("outside.jar"), &file).unwrap();

    for (instance, name, expected) in [
        ("modded", "lamps.jar", address_of(&icon)),
        ("modded", "off.jar.disabled", address_of(&icon)),
        ("modded", "plain.jar", None),
        ("modded", "broken.jar", None),
        ("modded", "other.txt", None),
        ("modded", "gone.jar", None),
        ("modded", "../outside.jar", None),
        ("gone", "lamps.jar", None),
        ("../modded", "lamps.jar", None),
    ] {
        let of = IconOf::File {
            instance: instance.into(),
            file: name.into(),
        };
        let found = kept(folder.path(), vec![of]).await;
        let there = Icon {
            picture: expected,
            is_fresh: true,
        };
        assert_eq!(found, [there], "{instance} {name}");
    }
}
