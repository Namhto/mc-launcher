use std::io::{Cursor, Write};

use serde_json::json;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::*;
use crate::content::about::tests::a_mod;
use crate::content::add::tests::{Mod, Trial, build, needs, says};

/// A finding as one text: "Missing Lamps: Iris, Sodium".
fn in_short(finding: &ModFinding) -> String {
    let names: Vec<_> = finding.mods.iter().map(|one| one.name.as_str()).collect();
    format!(
        "{:?} {}: {}",
        finding.problem,
        finding.other,
        names.join(", ")
    )
}

/// A mod with packed ones.
fn packed(about: &Value, inside: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let about = about.to_string().into_bytes();
    let files = [("fabric.mod.json", about)];
    for (name, content) in files.iter().chain(inside) {
        let options = SimpleFileOptions::default();
        archive.start_file(*name, options).unwrap();
        archive.write_all(content).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

fn put(trial: &Trial, file: &str, about: &Value) {
    fs::write(trial.mods().join(file), a_mod(&about.to_string())).unwrap();
}

fn found(trial: &Trial) -> Vec<ModFinding> {
    let instance = instance::one(trial.root.path(), "modded").unwrap();
    let found = look(&trial.mods(), &instance).into_iter();
    found.map(|one| one.finding).collect()
}

/// What is found among mods with these descriptions, in files with these names.
fn among(mods: &[(&str, Value)]) -> Vec<String> {
    let trial = Trial::new(&[], &[]);
    for (file, about) in mods {
        put(&trial, file, about);
    }
    found(&trial).iter().map(in_short).collect()
}

/// A mod with this name that says one more thing about itself.
fn says_of_itself(name: &str, version: &str, key: &str, what: &Value) -> Value {
    json!({ "id": name.to_lowercase(), "name": name, "version": version, key: what })
}

fn asks(name: &str, depends: &Value) -> Value {
    says_of_itself(name, "1.0.0", "depends", depends)
}

fn is(name: &str, version: &str) -> Value {
    says_of_itself(name, version, "depends", &json!({}))
}

#[test]
fn mods_that_fit_are_no_finding() {
    let all = json!({ "minecraft": ">=26.4 <26.5", "fabricloader": ">=0.20", "java": ">=99",
        "mixinextras": "*", "lamps": ">=2" });
    let mods = [
        ("a.jar", asks("Iris", &all)),
        ("b.jar", is("Lamps", "2.1.0")),
        ("notes.txt", json!({})),
        (
            "c.jar",
            says_of_itself(
                "Fire",
                "1",
                "breaks",
                &json!({ "lamps": "<2", "none": "*" }),
            ),
        ),
        // It is said in a way that nobody knows, and a word is no version to compare with.
        (
            "d.jar",
            asks("Odd", &json!({ "minecraft": 7, "lamps": "a word" })),
        ),
        (
            "e.jar",
            asks("Bees", &json!({ "minecraft": ">=26.4 ||", "words": ">=2" })),
        ),
        ("f.jar", is("Words", "of-summer")),
    ];
    assert_eq!(among(&mods), [""; 0]);
}

#[test]
fn what_is_missing_is_said_once_with_all_that_need_it() {
    let lamps = json!({ "lamps": "*" });
    let mods = [
        ("a.jar", asks("Iris", &lamps)),
        ("b.jar", asks("Bees", &lamps)),
        // One that is off needs nothing, and a server's own mod is not loaded.
        ("c.jar.disabled", asks("Off", &json!({ "more": "*" }))),
        (
            "d.jar",
            json!({ "id": "lamps", "environment": "server", "depends": { "more": "*" } }),
        ),
    ];
    assert_eq!(among(&mods), ["Missing lamps: Bees, Iris"]);
}

#[test]
fn a_missing_mod_that_is_off_is_named_with_its_file() {
    let trial = Trial::new(&[], &[]);
    put(
        &trial,
        "iris.jar",
        &asks("Iris", &json!({ "lamps-api": "*" })),
    );
    let lamps = json!({ "id": "lamps", "name": "Lamps", "provides": ["lamps-api"] });
    put(&trial, "lamps.jar.disabled", &lamps);

    let found = found(&trial);

    assert_eq!(in_short(&found[0]), "Missing Lamps: Iris");
    assert_eq!(found[0].off.as_deref(), Some("lamps.jar.disabled"));
    assert_eq!(found[0].mods[0].file, "iris.jar");
}

#[test]
fn another_version_of_the_game_of_the_loader_or_of_a_mod_is_found() {
    let mods = [
        ("a.jar", asks("Iris", &json!({ "minecraft": "1.21.x" }))),
        ("b.jar", asks("Bees", &json!({ "fabricloader": ">=0.21" }))),
        ("c.jar", asks("Fire", &json!({ "lamps": ">=2" }))),
        ("d.jar", is("Lamps", "1.9")),
        (
            "e.jar",
            says_of_itself("Moss", "1", "breaks", &json!({ "minecraft": ">=26" })),
        ),
    ];
    assert_eq!(
        among(&mods),
        [
            "OtherLoader 0.20.1: Bees",
            "OtherBuild Lamps: Fire",
            "OtherGame 26.4.1: Iris",
            "OtherGame 26.4.1: Moss",
        ]
    );
}

#[test]
fn mods_that_do_not_run_together_are_found() {
    for (breaks, version, is_found) in [
        (json!("*"), "of-summer", true),
        (json!("<2"), "1.9", true),
        (json!("<2"), "2.0", false),
    ] {
        let mods = [
            (
                "a.jar",
                says_of_itself("Fire", "1", "breaks", &json!({ "lamps": breaks })),
            ),
            ("b.jar", is("Lamps", version)),
        ];
        let expected: &[&str] = match is_found {
            true => &["Together Lamps: Fire, Lamps"],
            false => &[],
        };
        assert_eq!(among(&mods), expected);
    }
}

#[test]
fn of_two_mods_with_one_id_the_older_is_the_one_to_remove() {
    let trial = Trial::new(&[], &[]);
    put(&trial, "a.jar", &is("Lamps", "1.10.0"));
    put(&trial, "b.jar", &is("Lamps", "1.9.0"));
    // Another one stands for it, and nothing is said twice.
    let other =
        json!({ "id": "lights", "name": "Lights", "provides": ["lamps"], "version": "0.1" });
    put(&trial, "c.jar", &other);
    put(&trial, "d.jar.disabled", &is("Lamps", "3"));
    // Which one is there in the end nobody knows yet.
    put(
        &trial,
        "e.jar",
        &asks("Iris", &json!({ "lamps": ">=1.10" })),
    );

    let found = found(&trial);

    let short: Vec<_> = found.iter().map(in_short).collect();
    assert_eq!(
        short,
        ["Twice Lamps: Lamps, Lamps", "Twice Lamps: Lights, Lamps"]
    );
    let files = found[0]
        .mods
        .iter()
        .map(|one| (one.file.as_str(), one.version.as_str()));
    assert_eq!(
        files.collect::<Vec<_>>(),
        [("b.jar", "1.9.0"), ("a.jar", "1.10.0")]
    );
}

#[test]
fn a_mod_that_is_packed_into_another_is_there() {
    let trial = Trial::new(&[], &[]);
    let deep = a_mod(r#"{ "id": "deep", "provides": ["deeper"] }"#);
    let jars = |file: &str| json!([{ "file": file }]);
    let middle = packed(
        &json!({ "id": "middle", "jars": jars("deep.jar") }),
        &[("deep.jar", deep)],
    );
    let library = ("META-INF/library.jar", packed(&json!(7), &[]));
    let outer = json!({ "id": "outer", "jars": [{ "file": "META-INF/middle.jar" }, { "file": library.0 }] });
    let outer = packed(&outer, &[("META-INF/middle.jar", middle), library]);
    fs::write(trial.mods().join("outer.jar"), outer).unwrap();
    let asked = json!({ "middle": "*", "deep": "*", "deeper": "*", "deepest": "*" });
    put(&trial, "a.jar", &asks("Iris", &asked));

    let short = || found(&trial).iter().map(in_short).collect::<Vec<_>>();
    assert_eq!(short(), ["Missing deepest: Iris"]);

    // What is missing can be in a file that nobody can read.
    let broken = json!({ "id": "broken", "jars": jars("gone.jar") });
    put(&trial, "b.jar", &broken);
    assert_eq!(short(), [""; 0]);
}

#[test]
fn the_parts_of_fabric_api_are_one_library() {
    let parts = json!({ "fabric-rendering-v1": "*", "fabric-api-base": "*", "fabric": "*",
        "fabric-permissions-api-v0": "*", "fabric-language-kotlin": "*" });
    let iris = ("a.jar", asks("Iris", &parts));
    let others = [
        "Missing fabric-language-kotlin: Iris",
        "Missing fabric-permissions-api-v0: Iris",
    ];
    let mut with_the_api = vec!["Missing Fabric API: Iris"];
    with_the_api.extend(others);
    let mut short = among(std::slice::from_ref(&iris));
    short.sort_by_key(|one| !one.contains("Fabric API"));
    assert_eq!(short, with_the_api);

    // One that is there and has no such part is of another version.
    let api = json!({ "id": "fabric-api", "name": "Fabric API", "version": "0.1.0" });
    let short = among(&[iris, ("b.jar", api)]);
    let of_the_api: Vec<_> = short
        .iter()
        .filter(|one| one.contains("Fabric API"))
        .collect();
    assert_eq!(of_the_api, ["OtherBuild Fabric API: Iris"]);
}

#[test]
fn only_a_release_is_compared_and_only_with_a_loader() {
    let trial = Trial::new(&[], &[]);
    put(
        &trial,
        "a.jar",
        &asks("Iris", &json!({ "minecraft": "1.21" })),
    );
    let mut instance = instance::one(trial.root.path(), "modded").unwrap();
    assert_eq!(look(&trial.mods(), &instance).len(), 1);

    instance.game.kind = Kind::Snapshot;
    assert_eq!(look(&trial.mods(), &instance), []);
    instance.game.kind = Kind::Release;
    instance.loader = None;
    assert_eq!(look(&trial.mods(), &instance), []);
}

#[test]
fn a_mod_is_not_looked_into_without_an_end() {
    let mut archive = a_mod(r#"{ "id": "deepest" }"#);
    for depth in 1..=6 {
        let about = json!({ "id": format!("level{depth}"), "jars": [{ "file": "a.jar" }] });
        archive = packed(&about, &[("a.jar", archive)]);
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("outer.jar");
        fs::write(&file, &archive).unwrap();
        let inside = About::read(&file).unwrap().inside(&file);
        assert_eq!(inside.is_all, depth <= 5, "{depth}");
        assert_eq!(inside.ids.contains("deepest"), depth <= 5, "{depth}");
    }
}

/// From now on Modrinth knows this file as a build of the first project, which needs others.
fn is_known(trial: &Trial, file: &str, one: &Mod) {
    let path = trial.mods().join(file);
    let sha512 = crate::net::sha512_of(&path).unwrap();
    let mut known = build(&trial.server, one);
    known["files"][0]["hashes"]["sha512"] = json!(sha512);
    let mut answer = serde_json::Map::new();
    answer.insert(sha512, known);
    says(&trial.server, "/v2/version_files", Value::Object(answer));
}

async fn projects(trial: &Trial) -> Vec<(String, Option<String>)> {
    let found = trial.core.mod_findings("modded").await.unwrap();
    let found = found.into_iter();
    found.map(|one| (one.other, one.project)).collect()
}

fn pair(name: &str, project: Option<&str>) -> (String, Option<String>) {
    (name.to_owned(), project.map(str::to_owned))
}

#[tokio::test]
async fn what_the_page_of_a_mod_names_can_be_installed() {
    let lamps: Mod = ("lamps", "light", json!([]));
    let bees: Mod = ("bees", "honey", json!([]));
    let mut needed = needs("lamps");
    needed
        .as_array_mut()
        .unwrap()
        .extend(needs("bees").as_array().unwrap().clone());
    for (needs, asked, expected) in [
        // The only one that is missing has another name on its page.
        (
            needs("lamps"),
            json!({ "lights": "*" }),
            vec![pair("LAMPS", Some("lamps"))],
        ),
        // Of several it is the one with the same name.
        (
            needed.clone(),
            json!({ "la_mps": "*", "lights": "*" }),
            vec![pair("LAMPS", Some("lamps")), pair("lights", None)],
        ),
        (
            json!([]),
            json!({ "lamps": "*" }),
            vec![pair("lamps", None)],
        ),
        // That one needs no page.
        (
            json!([]),
            json!({ "fabric-api": "*" }),
            vec![pair("Fabric API", Some(FABRIC_API_PROJECT))],
        ),
    ] {
        let trial = Trial::new(&[lamps.clone(), bees.clone()], &[]);
        put(&trial, "iris.jar", &asks("Iris", &asked));
        is_known(&trial, "iris.jar", &("iris", "", needs));
        assert_eq!(projects(&trial).await, expected, "{asked}");
    }
}

#[tokio::test]
async fn without_an_answer_of_modrinth_the_findings_are_there_all_the_same() {
    let trial = Trial::new(&[], &[]);
    trial.server.serve(
        "/v2/version_files",
        [mc_launcher_test_server::Answer::status(503)],
    );
    put(&trial, "iris.jar", &asks("Iris", &json!({ "lamps": "*" })));

    assert_eq!(projects(&trial).await, [pair("lamps", None)]);
}
