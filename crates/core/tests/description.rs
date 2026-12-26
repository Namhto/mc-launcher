//! The description of a version through the core, as the stories that install and start a game will
//! ask for it, with a server on this computer in place of Mojang.

use std::fs;
use std::path::PathBuf;

use mc_launcher_core::error::ErrorCode;
use mc_launcher_core::meta::{Computer, Feature, Services};
use mc_launcher_core::store::DataFolder;
use mc_launcher_core::{Core, Outside, net};
use mc_launcher_test_server::{Answer, Server};
use serde_json::json;
use sha1::{Digest, Sha1};

fn recorded(id: &str) -> Vec<u8> {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mojang/versions")
        .join(format!("{id}.json"));
    fs::read(file).expect(id)
}

#[tokio::test]
async fn the_core_describes_a_version_that_mojang_lists_and_knows_no_other() {
    let server = Server::start();
    let description = recorded("26.4.1");
    let sha1: String = Sha1::digest(&description)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let list = json!({ "latest": { "release": "26.4.1" }, "versions": [{
        "id": "26.4.1", "type": "release", "url": server.url("/26.4.1.json"), "sha1": sha1,
        "releaseTime": "2026-12-01T12:00:00+00:00" }] });
    server.serve("/versions", [Answer::status(200).body(list.to_string())]);
    server.serve("/26.4.1.json", [Answer::status(200).body(description)]);
    let mut meta = Services {
        versions: server.url("/versions"),
        ..Services::default()
    };
    meta.hosts.push("127.0.0.1".to_owned());
    let outside = Outside {
        net: net::Settings {
            http_to_this_computer: true,
            ..net::Settings::default()
        },
        meta,
        ..Outside::default()
    };
    let folder = tempfile::tempdir().unwrap();
    let data = DataFolder::open(folder.path().join("data")).unwrap();
    let core = Core::with_outside(data, outside, |_| {});

    let described = core.describe_version("26.4.1").await.unwrap();
    let unknown = core.describe_version("26.4.2").await.unwrap_err();

    assert_eq!(described.not_understood, [""; 0]);
    assert!(
        folder
            .path()
            .join("data/shared/versions/26.4.1/26.4.1.json")
            .exists()
    );
    assert_eq!(unknown.code, ErrorCode::InvalidInput);

    // On this computer, whichever it is, and for a launch as a demo.
    let here = Computer::this();
    let resolved = described.description.resolve(&here, &[Feature::DemoUser]);
    let resolved = resolved.unwrap();
    assert_eq!(resolved.id, "26.4.1");
    assert!(resolved.game.contains(&"--demo".to_owned()));
    assert!(resolved.libraries.len() > 50, "{here:?}");
    // What a later story sends on has the names that the bridge uses.
    let sent = serde_json::to_value(&resolved).unwrap();
    assert_eq!(sent["mainClass"], "net.minecraft.client.main.Main");
    assert!(sent["assetIndex"]["file"]["sha1"].is_string());
    assert!(sent["defaultUserJvm"].is_array());
}
