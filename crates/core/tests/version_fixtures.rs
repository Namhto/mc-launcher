//! The recorded version descriptions in `fixtures/mojang/versions` are exactly what Mojang serves.
//! One per era of the format; the parser of story E4-2 is tested on them. Each came from
//! `https://piston-meta.mojang.com/v1/packages/<sha1>/<id>.json` on 24 Dec 2026.
//!
//! The profiles in `fixtures/fabric/profiles` are what Fabric Meta answered on 26 and 28 Dec 2026 at
//! `https://meta.fabricmc.net/v2/versions/loader/<game>/0.20.1/profile/json`: one for a version of the
//! game whose classes Fabric has to map, one for a version from 26.1 on, where it does not, and one for a
//! version with a space in its name.

use std::fs;
use std::path::PathBuf;

use sha1::{Digest, Sha1};

/// Version and the SHA-1 that Mojang's version manifest gives for its description.
const VERSIONS: [(&str, &str); 5] = [
    ("26.4.1", "2e78ccd27d8b41f8450ba452a9d47689ee544578"),
    ("1.21.11", "4d5135cf09ae5cffc9af649d7a5ab24934ebca7b"),
    ("1.20.1", "7d22ec1fc932b4fcd0606ad7d076e47c31bb98c9"),
    ("1.16.5", "fba9f7833e858a1257d810d21a3a9e3c967f9077"),
    ("1.8.9", "d546f1707a3f2b7d034eece5ea2e311eda875787"),
];

/// Fabric publishes no hash of a profile, so these are the hashes of the files as they were recorded.
const PROFILES: [(&str, &str); 3] = [
    (
        "fabric-loader-0.20.1-1.14 Pre-Release 5",
        "2399899edf190c14ce6109f2b06fd73a82d9cd4f",
    ),
    (
        "fabric-loader-0.20.1-1.20.1",
        "4020fd5ecd1909569bd2e7dcce3ef16994f77c45",
    ),
    (
        "fabric-loader-0.20.1-26.4.1",
        "c56149cec953a935ae11be9bfe198f96afc015bc",
    ),
];

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mojang/versions")
}

#[test]
fn every_fixture_is_byte_for_byte_what_mojang_published() {
    for (id, sha1) in VERSIONS {
        let bytes = fs::read(folder().join(format!("{id}.json"))).expect(id);

        let actual: String = Sha1::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(actual, sha1, "{id}.json was changed after it was recorded");
    }
}

#[test]
fn every_profile_of_fabric_is_byte_for_byte_what_was_recorded() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fabric/profiles");
    for (id, sha1) in PROFILES {
        let bytes = fs::read(folder.join(format!("{id}.json"))).expect(id);

        let actual: String = Sha1::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(actual, sha1, "{id}.json was changed after it was recorded");
        let profile: serde_json::Value = serde_json::from_slice(&bytes).expect(id);
        assert_eq!(profile["id"], id);
        assert_eq!(
            format!(
                "fabric-loader-0.20.1-{}",
                profile["inheritsFrom"].as_str().unwrap()
            ),
            id
        );
    }
}

#[test]
fn every_fixture_describes_the_version_it_is_named_after() {
    for (id, _) in VERSIONS {
        let text = fs::read_to_string(folder().join(format!("{id}.json"))).expect(id);

        let description: serde_json::Value = serde_json::from_str(&text).expect(id);
        assert_eq!(description["id"], id);
        assert_eq!(description["type"], "release");
    }
}
