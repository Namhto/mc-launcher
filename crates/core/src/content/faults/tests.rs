use std::io::{Cursor, Write};

use serde_json::{Value, json};
use zip::write::{SimpleFileOptions, ZipWriter};

use super::choice::{Among, MOST_ASKED};
use super::*;
use crate::content::about::tests::a_mod;
use crate::content::add::tests::{Mod, Trial, build, needs, says};
use crate::error::ErrorCode;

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
pub(in crate::content) fn packed(about: &Value, inside: &[(&str, Vec<u8>)]) -> Vec<u8> {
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

fn write(trial: &Trial, file: &str, about: &Value) {
    fs::write(trial.mods().join(file), a_mod(&about.to_string())).unwrap();
}

fn found(trial: &Trial) -> Vec<ModFinding> {
    let instance = instance::one(trial.root.path(), "modded").unwrap();
    look(&trial.mods(), &instance, &[])
}

/// What is found among mods with these descriptions, in files with these names.
fn among(mods: &[(&str, Value)]) -> Vec<String> {
    let trial = Trial::new(&[], &[]);
    for (file, about) in mods {
        write(&trial, file, about);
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
        // One that is off needs nothing.
        ("c.jar.disabled", asks("Off", &json!({ "more": "*" }))),
    ];
    assert_eq!(among(&mods), ["Missing lamps: Bees, Iris"]);
}

#[test]
fn a_missing_mod_that_is_off_is_named_with_its_file() {
    let trial = Trial::new(&[], &[]);
    write(
        &trial,
        "iris.jar",
        &asks("Iris", &json!({ "lamps-api": "*" })),
    );
    let lamps = json!({ "id": "lamps", "name": "Lamps", "provides": ["lamps-api"] });
    write(&trial, "lamps.jar.disabled", &lamps);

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

/// Files, and what is found among them.
fn of_files(files: &[(&str, Vec<u8>)]) -> Vec<ModFinding> {
    let trial = Trial::new(&[], &[]);
    for (file, content) in files {
        fs::write(trial.mods().join(file), content).unwrap();
    }
    found(&trial)
}

fn files_of(finding: &ModFinding) -> Vec<&str> {
    finding.mods.iter().map(|one| one.file.as_str()).collect()
}

/// What Fabric Loader 0.20.1 itself did with these mods and Minecraft 26.4.1, asked on 28 and 29 Dec 2026.
#[test]
fn the_game_is_stopped_where_the_loader_stops_it() {
    let jar = |about: Value| a_mod(&about.to_string());
    let of = |id: &str, version: &str| jar(is(id, version));
    let needs = |id: &str, what: Value| jar(asks(id, &what));
    let host = |id: &str, key: &str, what: Value, inside: Vec<u8>| {
        let mut about = says_of_itself(id, "1.0.0", key, &what);
        about["jars"] = json!([{ "file": "in.jar" }]);
        packed(&about, &[("in.jar", inside)])
    };
    let host_of = |mut about: Value, inside: Vec<u8>| {
        about["jars"] = json!([{ "file": "in.jar" }]);
        packed(&about, &[("in.jar", inside)])
    };
    let stands_for =
        |name: &str, ids: &[&str]| says_of_itself(name, "1.0.0", "provides", &json!(ids));
    let server = |more: Value| {
        let mut about = says_of_itself("Srv", "1.0.0", "environment", &json!("server"));
        about["depends"] = more;
        jar(about)
    };
    let with_a_mark = |file: Vec<u8>| [b"\xef\xbb\xbf".to_vec(), file].concat();
    let marked = String::from_utf8(with_a_mark(is("Cloth", "2.0.0").to_string().into())).unwrap();
    let for_game = |version: &str, game: &str| {
        jar(says_of_itself(
            "Lamps",
            version,
            "depends",
            &json!({ "minecraft": game }),
        ))
    };
    let provides =
        |name: &str, id: &str| jar(says_of_itself(name, "3.0.0", "provides", &json!([id])));
    let old = || json!({ "minecraft": "~1.21" });
    let stands = |name: &str, ids: &[&str], what: Value| {
        let mut about = asks(name, &what);
        about["provides"] = json!(ids);
        jar(about)
    };
    let version = |version: &str, name: &str, ids: &[&str], what: Value| {
        let mut about = asks(name, &what);
        about["provides"] = json!(ids);
        about["version"] = json!(version);
        jar(about)
    };
    let breaks = |what: Value| jar(says_of_itself("Fire", "1.0.0", "breaks", &what));

    let cases: Vec<(&str, bool, Vec<Vec<u8>>)> = vec![
        (
            "missing",
            false,
            vec![needs("Iris", json!({ "none": "*" }))],
        ),
        (
            "twice",
            true,
            vec![of("Lamps", "1.0.0"), of("Lamps", "2.0.0")],
        ),
        (
            "twice, one fits",
            true,
            vec![for_game("1.0.0", "~26.4"), for_game("2.0.0", "~26.5")],
        ),
        (
            "twice, none fits",
            false,
            vec![for_game("1.0.0", "~1.21"), for_game("2.0.0", "~26.5")],
        ),
        (
            "the older is needed",
            true,
            vec![
                of("Lamps", "1.0.0"),
                of("Lamps", "2.0.0"),
                needs("Iris", json!({ "lamps": "<2" })),
            ],
        ),
        (
            "the packed one fits",
            true,
            vec![
                of("Cloth", "1.0.0"),
                host(
                    "Iris",
                    "depends",
                    json!({ "cloth": ">=2" }),
                    of("Cloth", "2.0.0"),
                ),
            ],
        ),
        (
            "the packed one does not fit",
            false,
            vec![host(
                "Iris",
                "depends",
                json!({ "cloth": ">=3" }),
                of("Cloth", "2.0.0"),
            )],
        ),
        (
            "breaks",
            false,
            vec![of("Cloth", "1.0.0"), breaks(json!({ "cloth": "*" }))],
        ),
        (
            "breaks one of two",
            true,
            vec![
                of("Cloth", "1.0.0"),
                of("Cloth", "2.0.0"),
                breaks(json!({ "cloth": ">=2" })),
            ],
        ),
        (
            "breaks the file and not the packed one",
            true,
            vec![
                of("Cloth", "1.0.0"),
                host(
                    "Iris",
                    "breaks",
                    json!({ "cloth": "<2" }),
                    of("Cloth", "2.0.0"),
                ),
            ],
        ),
        (
            "breaks a packed one",
            true,
            vec![
                host("Iris", "depends", json!({}), of("Cloth", "1.0.0")),
                breaks(json!({ "cloth": "*" })),
            ],
        ),
        (
            "needs one for servers",
            true,
            vec![needs("Iris", json!({ "srv": "*" })), server(json!({}))],
        ),
        (
            "needs a newer one for servers",
            false,
            vec![needs("Iris", json!({ "srv": ">=2" })), server(json!({}))],
        ),
        (
            "one for servers lacks something",
            true,
            vec![server(json!({ "none": "*", "minecraft": "1.0" }))],
        ),
        (
            "stands for the other",
            true,
            vec![of("Lamps", "1.0.0"), provides("Lights", "lamps")],
        ),
        (
            "is there under another ID",
            true,
            vec![
                provides("Lights", "lamps"),
                needs("Iris", json!({ "lamps": ">=2" })),
            ],
        ),
        (
            "a byte order mark",
            true,
            vec![a_mod(&marked), needs("Iris", json!({ "cloth": "*" }))],
        ),
        (
            "a byte order mark inside",
            true,
            vec![host(
                "Iris",
                "depends",
                json!({ "cloth": "*" }),
                a_mod(&marked),
            )],
        ),
        (
            "a packed one lacks something",
            true,
            vec![host(
                "Iris",
                "depends",
                json!({}),
                needs("Cloth", json!({ "none": "*" })),
            )],
        ),
        (
            "comes with the loader",
            true,
            vec![needs("Iris", json!({ "mixinextras": "*" }))],
        ),
        (
            "no ID of the loader",
            false,
            vec![needs("Iris", json!({ "fabric-loader": ">=0.15" }))],
        ),
        (
            "stands for the other and lacks something",
            false,
            vec![
                of("Lamps", "1.0.0"),
                stands("Lights", &["lamps"], json!({ "none": "*" })),
            ],
        ),
        (
            "stands for the other and is for another game",
            false,
            vec![of("Lamps", "1.0.0"), stands("Lights", &["lamps"], old())],
        ),
        (
            "stands for one that does not fit",
            true,
            vec![
                needs("Lamps", old()),
                stands("Lights", &["lamps"], json!({})),
            ],
        ),
        (
            "stands for two",
            true,
            vec![
                of("Lamps", "1.0.0"),
                of("Suns", "1.0.0"),
                stands("Lights", &["lamps", "suns"], json!({})),
            ],
        ),
        (
            "both stand for a third",
            false,
            vec![
                stands("Lamps", &["api"], json!({})),
                stands("Suns", &["api"], json!({})),
            ],
        ),
        (
            "both stand for a third, and one is there without it",
            true,
            vec![
                stands("Lamps", &["api"], json!({})),
                of("Lamps", "0.9.0"),
                stands("Suns", &["api"], json!({})),
            ],
        ),
        (
            "needs the one that is left out",
            false,
            vec![
                of("Lamps", "5.0.0"),
                provides("Lights", "lamps"),
                needs("Iris", json!({ "lamps": ">=5" })),
            ],
        ),
        (
            "each stands for the other, and one fits",
            true,
            vec![
                stands("Lamps", &["suns"], old()),
                stands("Suns", &["lamps"], json!({})),
            ],
        ),
        (
            "breaks the one that is left out",
            true,
            vec![
                of("Lamps", "1.0.0"),
                provides("Lights", "lamps"),
                breaks(json!({ "lamps": "1.0.0" })),
            ],
        ),
        (
            "breaks the one that is taken",
            false,
            vec![
                of("Lamps", "1.0.0"),
                provides("Lights", "lamps"),
                breaks(json!({ "lamps": "3.0.0" })),
            ],
        ),
        (
            "the packed one is for this game",
            true,
            vec![
                needs("Cloth", old()),
                host("Iris", "depends", json!({}), of("Cloth", "2.0.0")),
            ],
        ),
        (
            "the packed one stands for one of another game",
            true,
            vec![
                needs("Lamps", old()),
                host("Iris", "depends", json!({}), provides("Lights", "lamps")),
            ],
        ),
        (
            "needs a packed one of another game",
            false,
            vec![host(
                "Iris",
                "depends",
                json!({ "cloth": "*" }),
                needs("Cloth", old()),
            )],
        ),
        (
            "has a packed one of another game",
            true,
            vec![host("Iris", "depends", json!({}), needs("Cloth", old()))],
        ),
        (
            "one for servers has the same ID",
            false,
            vec![needs("Srv", old()), server(json!({}))],
        ),
        (
            "the newer stands for another as well, and is for another game",
            false,
            vec![
                of("Lamps", "1.0.0"),
                version("2.0.0", "Lamps", &["api"], old()),
            ],
        ),
        (
            "the older stands for another as well, and is for another game",
            false,
            vec![stands("Lamps", &["api"], old()), of("Lamps", "2.0.0")],
        ),
        (
            "both stand for the same one, and one fits",
            true,
            vec![
                stands("Lamps", &["api"], json!({})),
                version("2.0.0", "Lamps", &["api"], old()),
            ],
        ),
        (
            "each stands for another one",
            false,
            vec![
                stands("Lamps", &["one"], json!({})),
                version("2.0.0", "Lamps", &["two"], json!({})),
            ],
        ),
        (
            "a packed one shares an ID with its host",
            false,
            vec![
                host_of(
                    stands_for("Suns", &["moss"]),
                    stands("Fire", &["suns"], json!({})),
                ),
                stands("Fire", &["suns"], json!({})),
            ],
        ),
        (
            "the packed one goes with its host",
            false,
            vec![
                stands("Lamps", &["moss"], json!({})),
                version("2.0.0", "Lamps", &["suns"], json!({})),
                host_of(is("Lamps", "0.9.0"), of("Moss", "3.0.0")),
            ],
        ),
        (
            "breaks the one that another stands for as well",
            true,
            vec![
                version("3.0.0", "Lamps", &["fire"], json!({})),
                of("Lamps", "3.0.0"),
                needs("Lamps", json!({ "none": "*" })),
                breaks(json!({ "lamps": "*" })),
            ],
        ),
        (
            "needs a packed one that breaks this game",
            false,
            vec![host(
                "Iris",
                "depends",
                json!({ "cloth": "*" }),
                jar(says_of_itself(
                    "Cloth",
                    "1",
                    "breaks",
                    &json!({ "minecraft": ">=26" }),
                )),
            )],
        ),
        (
            "needs a packed one for another loader",
            false,
            vec![host(
                "Iris",
                "depends",
                json!({ "cloth": "*" }),
                needs("Cloth", json!({ "fabricloader": ">=0.21" })),
            )],
        ),
    ];
    for (what, starts, files) in cases {
        let names: Vec<String> = (0..files.len()).map(|at| format!("{at}.jar")).collect();
        let files: Vec<_> = names.iter().map(String::as_str).zip(files).collect();
        let found = of_files(&files);
        let stops = found.iter().any(|one| one.stops_the_game);
        let short: Vec<_> = found.iter().map(in_short).collect();
        assert_eq!(!stops, starts, "{what}: {short:?}");
    }
}

#[test]
fn of_two_files_of_a_mod_the_one_that_fits_worse_is_to_be_removed() {
    let lamps = |version: &str, game: &str| {
        let about = says_of_itself("Lamps", version, "depends", &json!({ "minecraft": game }));
        a_mod(&about.to_string())
    };
    for (one, other, files, is_either) in [
        // The older one.
        (
            lamps("1.10.0", "*"),
            lamps("1.9.0", "*"),
            ["b.jar", "a.jar"],
            false,
        ),
        // Before that, the one for another version of the game.
        (
            lamps("1.0+mc26.4", "~26.4"),
            lamps("1.0+mc1.21", "~1.21"),
            ["b.jar", "a.jar"],
            false,
        ),
        (
            lamps("1.0+mc1.21", "~1.21"),
            lamps("1.0+mc26.4", "~26.4"),
            ["a.jar", "b.jar"],
            false,
        ),
        (
            lamps("1.9", "~26.4"),
            lamps("2.0", "~26.5"),
            ["b.jar", "a.jar"],
            false,
        ),
        // Nobody can tell.
        (
            lamps("mc1-0.5", "*"),
            lamps("mc1-0.6", "*"),
            ["b.jar", "a.jar"],
            true,
        ),
        (
            lamps("1.0+fast", "*"),
            lamps("1.0+small", "*"),
            ["b.jar", "a.jar"],
            true,
        ),
        // One is a copy of the other.
        (
            lamps("mc1-0.5", "*"),
            lamps("mc1-0.5", "*"),
            ["b.jar", "a.jar"],
            false,
        ),
    ] {
        let found = of_files(&[("a.jar", one), ("b.jar", other)]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].problem, ModFault::Twice);
        assert_eq!(
            (files_of(&found[0]), found[0].is_either),
            (files.to_vec(), is_either)
        );
    }
}

#[test]
fn mods_that_stand_for_the_same_one_are_named_once() {
    let lights = json!({ "id": "lights", "name": "Lights", "provides": ["lamps", "suns"], "version": "0.1" });
    let mods = [
        ("a.jar", is("Lamps", "1.0")),
        ("b.jar", is("Suns", "0.5")),
        ("c.jar", lights),
        ("d.jar.disabled", is("Lamps", "3")),
    ];
    assert_eq!(
        among(&mods),
        [
            "SameId Lights: Lamps, Lights",
            "SameId Lights: Suns, Lights"
        ]
    );
}

#[test]
fn of_mods_with_a_common_id_the_one_that_stops_the_game_is_named() {
    let stands = |name: &str, id: &str, what: Value| {
        let mut about = asks(name, &what);
        about["provides"] = json!([id]);
        about
    };
    let old = json!({ "minecraft": "~1.21" });
    let mods = [
        ("a.jar", is("Lamps", "1.0")),
        ("b.jar", stands("Lights", "lamps", old)),
    ];
    // Lights is the one to remove, although the loader takes it.
    assert_eq!(
        among(&mods),
        ["OtherGame 26.4.1: Lights", "SameId Lamps: Lights, Lamps"]
    );
    let none = json!({});
    let mods = [
        ("a.jar", stands("Lamps", "api", none.clone())),
        ("b.jar", stands("Suns", "api", none)),
    ];
    assert_eq!(among(&mods), ["Together Suns: Lamps, Suns"]);
}

#[test]
fn between_two_mods_with_the_same_id_the_player_chooses() {
    let mut lights = is("Lights", "2.0");
    lights["provides"] = json!(["lamps"]);
    let jar = |about: &Value| a_mod(&about.to_string());
    let found = of_files(&[("a.jar", jar(&is("Lamps", "1.0"))), ("b.jar", jar(&lights))]);
    assert_eq!(found.len(), 1);
    // The versions of two mods say nothing about each other.
    assert!(found[0].is_either && !found[0].stops_the_game);

    // Of two files of a mod each has an ID that the other does not have, and no choice has both.
    let of =
        |version: &str, id: &str| jar(&says_of_itself("Lamps", version, "provides", &json!([id])));
    let found = of_files(&[("a.jar", of("1.0", "one")), ("b.jar", of("2.0", "two"))]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].problem, ModFault::Twice);
    assert!(found[0].is_either && found[0].stops_the_game);
}

#[test]
fn two_mods_that_each_name_the_other_are_one_finding() {
    let breaks =
        |name: &str, other: &str| says_of_itself(name, "1", "breaks", &json!({ other: "*" }));
    let mods = [
        ("a.jar", breaks("Fire", "moss")),
        ("b.jar", breaks("Moss", "fire")),
    ];
    assert_eq!(among(&mods), ["Together Moss: Fire, Moss"]);
    let loader = says_of_itself("Fire", "1", "breaks", &json!({ "fabricloader": ">=0.20" }));
    assert_eq!(among(&[("a.jar", loader)]), ["OtherLoader 0.20.1: Fire"]);
}

#[test]
fn with_a_mod_that_nobody_can_read_nothing_is_called_missing() {
    let iris = asks("Iris", &json!({ "lamps": "*", "minecraft": "1.0" }));
    let iris = a_mod(&iris.to_string());
    let broken = a_mod("{");
    let short =
        |files: &[(&str, Vec<u8>)]| of_files(files).iter().map(in_short).collect::<Vec<_>>();
    assert_eq!(
        short(&[("a.jar", iris.clone()), ("b.jar", broken.clone())]),
        ["OtherGame 26.4.1: Iris"]
    );
    let host = json!({ "id": "host", "jars": [{ "file": "in.jar" }] });
    let host = packed(&host, &[("in.jar", broken.clone())]);
    assert_eq!(
        short(&[("a.jar", iris.clone()), ("b.jar", host)]),
        ["OtherGame 26.4.1: Iris"]
    );
    // One that is off, or no mod at all, has nothing that counts.
    let others = [
        ("a.jar", iris),
        ("b.jar.disabled", broken),
        ("c.jar", b"no archive".to_vec()),
    ];
    assert_eq!(short(&others).len(), 2);
}

#[test]
fn what_waits_for_the_end_of_the_game_counts_as_done() {
    let trial = Trial::new(&[], &[]);
    write(&trial, "iris.jar", &asks("Iris", &json!({ "lamps": "*" })));
    write(&trial, "lamps.jar.disabled", &is("Lamps", "1"));
    let instance = instance::one(trial.root.path(), "modded").unwrap();
    let left = |file: &str, change| {
        let waiting = Waiting {
            file: file.to_owned(),
            sha512: sha512_of(&trial.mods().join(file)).unwrap(),
            change,
        };
        look(&trial.mods(), &instance, &[waiting]).len()
    };
    assert_eq!(left("lamps.jar.disabled", ModChange::TurnOn), 0);
    assert_eq!(left("iris.jar", ModChange::TurnOff), 0);
    assert_eq!(left("iris.jar", ModChange::Remove), 0);
    assert_eq!(left("iris.jar", ModChange::Keep), 1);
    // Another file with the name of one that waits is left alone.
    let other = Waiting {
        file: "iris.jar".to_owned(),
        sha512: "0".to_owned(),
        change: ModChange::Remove,
    };
    assert_eq!(look(&trial.mods(), &instance, &[other]).len(), 1);
}

#[tokio::test]
async fn the_findings_of_an_instance_know_what_waits() {
    let trial = Trial::new(&[], &[]);
    write(&trial, "iris.jar", &asks("Iris", &json!({ "lamps": "*" })));
    assert_eq!(projects(&trial).await.len(), 1);

    let folder = instance::folder_of(trial.root.path(), "modded").unwrap();
    let mut lock = Lock::read(&folder).unwrap_or_default();
    lock.waiting.push(Waiting {
        file: "iris.jar".to_owned(),
        sha512: sha512_of(&trial.mods().join("iris.jar")).unwrap(),
        change: ModChange::TurnOff,
    });
    lock.write(&folder).unwrap();

    assert_eq!(projects(&trial).await, []);
}

#[test]
fn a_mod_that_asks_for_no_end_of_things_is_not_followed() {
    let asked: serde_json::Map<String, Value> = (0..5000)
        .map(|at| (format!("mod{at}"), json!("*")))
        .collect();
    assert_eq!(
        among(&[("a.jar", asks("Iris", &Value::Object(asked)))]).len(),
        MOST_FOUND
    );
}

#[test]
fn what_stops_the_game_is_found_among_any_number_of_doubles() {
    let mut files = Vec::new();
    for at in 0..=MOST_FOUND {
        for version in ["1.0", "2.0"] {
            let about = is(&format!("Double{at}"), version);
            files.push((format!("{at}-{version}.jar"), about));
        }
    }
    // Neither of the two fits, and both come after all others.
    for (version, game) in [("1.0", "~1.21"), ("2.0", "~26.5")] {
        let game = json!({ "minecraft": game });
        let about = says_of_itself("Zoo", version, "depends", &game);
        files.push((format!("zoo-{version}.jar"), about));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(file, about)| (&**file, about.clone()))
        .collect();
    let found = among(&files);
    assert_eq!(found.len(), MOST_FOUND);
    assert_eq!(found[0], "OtherGame 26.4.1: Zoo");
    assert!(found[1].starts_with("Twice Double"));
}

#[test]
fn a_search_that_is_given_up_says_only_what_is_certain() {
    let trial = Trial::new(&[], &[]);
    write(&trial, "a.jar", &is("Lamps", "1.0.0"));
    write(&trial, "b.jar", &is("Lamps", "2.0.0"));
    write(&trial, "c.jar", &asks("Iris", &json!({ "lamps": "<2" })));
    write(
        &trial,
        "d.jar",
        &asks("Bees", &json!({ "none": "*", "lamps": "<2" })),
    );
    let on = ["a.jar", "b.jar", "c.jar", "d.jar"].map(|file| {
        There::read(trial.mods().join(file))
            .unwrap()
            .unwrap_or_else(|_| panic!())
    });
    let among = Among::of(&on, &[], [None, None]);
    let wrong = |judged: Vec<Taken>| -> Vec<String> {
        let wrong = judged.iter().filter(|one| !one.wrongs.is_empty());
        wrong.map(|one| one.this.this.name.clone()).collect()
    };
    let done = || Instant::now() + LONGEST_SEARCH;
    // The newer one of the two is tried first, and Iris does not run with it.
    let given_up = among.judge(Instant::now());
    // Bees does not run with that one either, and with the other one it does.
    let of_bees = given_up.iter().find(|one| one.this.this.name == "Bees");
    let of_bees = &of_bees.unwrap().wrongs;
    assert!(
        matches!(of_bees[..], [Wrong::Lacks("none")]),
        "{}",
        of_bees.len()
    );
    // Nobody can say which of the two is the one to remove.
    let doubles = |judged: &[Taken]| -> Vec<bool> {
        let all = judged.iter().flat_map(|one| &one.others);
        all.map(|double| double.is_equal).collect()
    };
    assert_eq!(doubles(&given_up), [true]);
    assert_eq!(wrong(given_up), ["Bees"]);
    assert_eq!(wrong(among.judge(done())), ["Bees"]);

    // Of two that are the same any will do.
    let copies = ["a.jar", "e.jar"].map(|file| {
        write(&trial, "e.jar", &is("Lamps", "1.0.0"));
        There::read(trial.mods().join(file))
            .unwrap()
            .unwrap_or_else(|_| panic!())
    });
    let among = Among::of(&copies, &[], [None, None]);
    assert_eq!(doubles(&among.judge(Instant::now())), [false]);
}

#[test]
fn a_mod_is_named_when_the_packed_one_that_stands_for_it_cannot_be_taken() {
    let old = json!({ "minecraft": "~1.21" });
    let jar = |about: Value| a_mod(&about.to_string());
    let host = |name: &str, version: &str, inside: Value| {
        let mut about = is(name, version);
        about["jars"] = json!([{ "file": "in.jar" }]);
        packed(&about, &[("in.jar", jar(inside))])
    };
    let mut stands = is("Cloth", "2.0");
    stands["provides"] = json!(["extra"]);
    // The packed one has an ID that one of two other files takes.
    let found = of_files(&[
        ("a.jar", jar(asks("Cloth", &old))),
        ("b.jar", host("Host", "1.0", stands)),
        ("c.jar", jar(is("Extra", "3.0"))),
        ("d.jar", jar(is("Extra", "4.0"))),
        ("e.jar", jar(asks("Iris", &json!({ "extra": ">=3" })))),
    ]);
    assert_eq!(in_short(&found[0]), "Together Cloth: Extra, Cloth");
    assert!(found[0].stops_the_game && found[0].is_either);

    // That is so in some choices only, so a search that is given up says nothing of it.
    let trial = Trial::new(&[], &[]);
    let mut stands = is("Cloth", "2.0");
    stands["provides"] = json!(["extra"]);
    let files = [
        ("a.jar", jar(asks("Cloth", &old))),
        ("b.jar", host("Host", "1.0", stands)),
        ("c.jar", jar(is("Extra", "3.0"))),
        ("d.jar", jar(is("Extra", "4.0"))),
    ];
    let on = files.map(|(file, content)| {
        fs::write(trial.mods().join(file), content).unwrap();
        let read = There::read(trial.mods().join(file)).unwrap();
        read.unwrap_or_else(|_| panic!())
    });
    let mut among = Among::of(&on, &[], [Version::read("26.4.1"), None]);
    assert!(among.look_inside());
    let judged = among.judge(Instant::now());
    let mut wrongs = judged.iter().flat_map(|one| &one.wrongs);
    assert!(!wrongs.any(|wrong| matches!(wrong, Wrong::SameId(_))));

    // The file that it is packed into is left out for a newer one.
    let found = of_files(&[
        ("a.jar", jar(asks("Cloth", &old))),
        ("b.jar", host("Host", "1.0", is("Cloth", "2.0"))),
        ("c.jar", jar(is("Host", "2.0"))),
        ("d.jar", jar(asks("Iris", &json!({ "host": ">=2" })))),
    ]);
    assert_eq!(in_short(&found[0]), "Together Cloth: Host, Cloth");
    assert!(found[0].stops_the_game);
}

#[test]
fn only_the_first_things_that_a_mod_asks_for_are_looked_at() {
    let ids: Vec<_> = (0..MOST_ASKED).map(|at| format!("a{at}")).collect();
    let mut asked: serde_json::Map<String, Value> =
        ids.iter().map(|id| (id.clone(), json!("*"))).collect();
    let provided: Vec<_> = ids
        .chunks(50)
        .enumerate()
        .map(|(at, ids)| {
            let about = says_of_itself(&format!("Lamps{at}"), "1", "provides", &json!(ids));
            (format!("lamps{at}.jar"), about)
        })
        .collect();
    let found = |asked: &serde_json::Map<String, Value>| {
        let mut mods = vec![("a.jar", asks("Iris", &Value::Object(asked.clone())))];
        mods.extend(
            provided
                .iter()
                .map(|(file, about)| (&**file, about.clone())),
        );
        among(&mods)
    };
    asked.insert("z".to_owned(), json!("*"));
    assert_eq!(found(&asked), [""; 0]);
    asked.remove("a0");
    assert_eq!(found(&asked), ["Missing z: Iris"]);
}

#[test]
fn a_mod_has_so_many_ids_and_each_once() {
    let mut ids = vec!["one".to_owned(); 60_000];
    ids.extend((0..200).map(|at| format!("a{at}")));
    ids.insert(0, "a".repeat(300));
    let about = |id: &str| json!({ "id": id, "provides": ids });
    let trial = Trial::new(&[], &[]);
    let file = trial.mods().join("many.jar");
    let ids_of = |about: &Value| {
        fs::write(&file, a_mod(&about.to_string())).unwrap();
        About::read(&file).unwrap().ids()
    };
    let ids = ids_of(&about("many"));
    assert_eq!(
        (ids.len(), &*ids[0], &*ids[1], &*ids[2]),
        (100, "many", "one", "a0")
    );
    assert_eq!(ids_of(&about("")), [""; 0]);

    // What is packed into it is read once, however often it is named.
    let jars = vec![json!({ "file": "in.jar" }); 5000];
    let host = json!({ "id": "host", "jars": jars });
    let inside = a_mod(&about("many").to_string());
    fs::write(&file, packed(&host, &[("in.jar", inside)])).unwrap();
    let inside = About::read(&file).unwrap().inside(&file, &|_| true);
    assert_eq!((inside.mods.len(), inside.is_all), (1, true));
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
    let library = (
        "META-INF/library.jar",
        ZipWriter::new(Cursor::new(Vec::new()))
            .finish()
            .unwrap()
            .into_inner(),
    );
    let outer = json!({ "id": "outer", "jars": [{ "file": "META-INF/middle.jar" }, { "file": library.0 }] });
    let outer = packed(&outer, &[("META-INF/middle.jar", middle), library]);
    fs::write(trial.mods().join("outer.jar"), outer).unwrap();
    let asked = json!({ "middle": "*", "deep": "*", "deeper": "*", "deepest": "*" });
    write(&trial, "a.jar", &asks("Iris", &asked));

    let short = || found(&trial).iter().map(in_short).collect::<Vec<_>>();
    assert_eq!(short(), ["Missing deepest: Iris"]);

    // What is missing can be in a file that nobody can read.
    let broken = json!({ "id": "broken", "jars": jars("gone.jar") });
    write(&trial, "b.jar", &broken);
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
    write(
        &trial,
        "a.jar",
        &asks("Iris", &json!({ "minecraft": "1.21" })),
    );
    let mut instance = instance::one(trial.root.path(), "modded").unwrap();
    assert_eq!(look(&trial.mods(), &instance, &[]).len(), 1);

    instance.game.kind = Kind::Snapshot;
    assert_eq!(look(&trial.mods(), &instance, &[]), []);
    instance.game.kind = Kind::Release;
    instance.loader = None;
    assert_eq!(look(&trial.mods(), &instance, &[]), []);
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
        let inside = About::read(&file).unwrap().inside(&file, &|_| true);
        assert_eq!(inside.is_all, depth <= 5, "{depth}");
        let is_there = inside.mods.iter().any(|one| one.ids == ["deepest"]);
        assert_eq!(is_there, depth <= 5, "{depth}");
    }
}

/// From now on Modrinth knows these files as builds of these projects, which need others.
fn are_known(trial: &Trial, files: &[(&str, &Mod)]) {
    let mut answer = serde_json::Map::new();
    for (file, one) in files {
        let sha512 = crate::net::sha512_of(&trial.mods().join(file)).unwrap();
        let mut known = build(&trial.server, one);
        known["files"][0]["hashes"]["sha512"] = json!(sha512);
        answer.insert(sha512, known);
    }
    says(&trial.server, "/v2/version_files", Value::Object(answer));
}

async fn projects(trial: &Trial) -> Vec<(String, Option<String>)> {
    let found = trial.core.mod_findings("modded", true).await.unwrap();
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
        // Which of the two it is nobody can tell.
        (
            needs("lamps"),
            json!({ "lights": "*", "words": "*" }),
            vec![pair("lights", None), pair("words", None)],
        ),
        // That one needs no page.
        (
            json!([]),
            json!({ "fabric-api": "*" }),
            vec![pair("Fabric API", Some(FABRIC_API_PROJECT))],
        ),
    ] {
        let trial = Trial::new(&[lamps.clone(), bees.clone()], &[]);
        write(&trial, "iris.jar", &asks("Iris", &asked));
        are_known(&trial, &[("iris.jar", &("iris", "", needs))]);
        assert_eq!(projects(&trial).await, expected, "{asked}");
    }
}

#[tokio::test]
async fn two_ids_in_one_project_are_one_finding_that_knows_both() {
    let trial = Trial::new(&[("lamps", "light", json!([]))], &[]);
    write(&trial, "bees.jar", &asks("Bees", &json!({ "lamps": "*" })));
    write(&trial, "iris.jar", &asks("Iris", &json!({ "suns": "*" })));
    let known = [
        ("bees.jar", &("bees", "", needs("lamps"))),
        ("iris.jar", &("iris", "", needs("lamps"))),
    ];
    are_known(&trial, &known);

    let found = trial.core.mod_findings("modded", true).await.unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(in_short(&found[0]), "Missing LAMPS: Bees, Iris");
    assert_eq!(found[0].needs, ["lamps", "suns"]);
}

#[tokio::test]
async fn a_project_that_is_there_already_is_not_offered() {
    let trial = Trial::new(&[("lamps", "light", json!([]))], &[]);
    write(&trial, "iris.jar", &asks("Iris", &json!({ "lights": "*" })));
    write(&trial, "lamps.jar", &is("Lamps", "1"));
    let iris: Mod = ("iris", "", needs("lamps"));
    are_known(
        &trial,
        &[
            ("iris.jar", &iris),
            ("lamps.jar", &("lamps", "", json!([]))),
        ],
    );

    assert_eq!(projects(&trial).await, [pair("lights", None)]);
}

#[tokio::test]
async fn without_an_answer_of_modrinth_the_findings_are_there_all_the_same() {
    let trial = Trial::new(&[], &[]);
    trial.server.serve(
        "/v2/version_files",
        [mc_launcher_test_server::Answer::status(503)],
    );
    write(&trial, "iris.jar", &asks("Iris", &json!({ "lamps": "*" })));

    let findings = |projects| trial.core.mod_findings("modded", projects);
    // Whoever asks for more hears why there is none.
    assert_eq!(findings(true).await.unwrap_err().code, ErrorCode::Network);
    let found = findings(false).await.unwrap();
    assert_eq!(
        found.iter().map(in_short).collect::<Vec<_>>(),
        ["Missing lamps: Iris"]
    );
}

#[tokio::test]
async fn of_a_library_in_another_version_the_project_is_known_from_the_lockfile() {
    let trial = Trial::new(&[], &[]);
    write(
        &trial,
        "iris.jar",
        &asks("Iris", &json!({ "lamps": ">=2" })),
    );
    write(
        &trial,
        "moss.jar",
        &asks("Moss", &json!({ "lamps": ">=3" })),
    );
    write(&trial, "lamps.jar", &is("Lamps", "1.0.0"));
    assert_eq!(
        projects(&trial).await,
        [pair("Lamps", None), pair("Lamps", None)]
    );

    let lamps: Mod = ("lamps", "", json!([]));
    are_known(&trial, &[("lamps.jar", &lamps)]);
    let about = json!([{ "id": "lamps", "slug": "lamps", "title": "Lamps", "description": "", "downloads": 1 }]);
    says(&trial.server, "/v2/projects", about);
    says(&trial.server, "/v2/version_files/update", json!({}));
    assert!(trial.core.mod_updates("modded", true).await.unwrap().joined);

    // Each stays a finding of its own, because each mod can want another version.
    let known = pair("Lamps", Some("lamps"));
    assert_eq!(projects(&trial).await, [known.clone(), known]);

    write(&trial, "lamps.jar", &is("Lamps", "1.5.0"));
    assert_eq!(projects(&trial).await[0], pair("Lamps", None));
}

#[tokio::test]
async fn of_two_mods_with_the_same_name_the_one_that_is_asked_for_counts() {
    let trial = Trial::new(&[], &[]);
    let other = json!({ "id": "other", "name": "Lamps", "version": "1.0.0" });
    write(&trial, "a.jar", &other);
    write(&trial, "z.jar", &is("Lamps", "1.0.0"));
    write(
        &trial,
        "iris.jar",
        &asks("Iris", &json!({ "lamps": ">=2" })),
    );
    let mods: [Mod; 2] = [("other", "", json!([])), ("lamps", "", json!([]))];
    are_known(&trial, &[("a.jar", &mods[0]), ("z.jar", &mods[1])]);
    let about =
        |id: &str| json!({ "id": id, "slug": id, "title": id, "description": "", "downloads": 1 });
    says(
        &trial.server,
        "/v2/projects",
        json!([about("other"), about("lamps")]),
    );
    says(&trial.server, "/v2/version_files/update", json!({}));
    trial.core.mod_updates("modded", true).await.unwrap();

    assert_eq!(projects(&trial).await, [pair("Lamps", Some("lamps"))]);
}

#[tokio::test]
async fn no_other_version_is_offered_of_a_mod_that_the_loader_does_not_load() {
    let trial = Trial::new(&[], &[]);
    let mut server = says_of_itself("Lamps", "1.0.0", "environment", &json!("server"));
    server["depends"] = json!({});
    write(&trial, "lamps.jar", &server);
    write(
        &trial,
        "iris.jar",
        &asks("Iris", &json!({ "lamps": ">=2" })),
    );
    are_known(&trial, &[("lamps.jar", &("lamps", "", json!([])))]);
    let about = json!([{ "id": "lamps", "slug": "lamps", "title": "Lamps", "description": "", "downloads": 1 }]);
    says(&trial.server, "/v2/projects", about);
    says(&trial.server, "/v2/version_files/update", json!({}));
    assert!(trial.core.mod_updates("modded", true).await.unwrap().joined);

    assert_eq!(projects(&trial).await, [pair("Lamps", None)]);
}

#[test]
fn a_finding_covers_only_one_about_the_same_files() {
    let of = |file: &str| {
        let one = FaultyMod {
            file: file.to_owned(),
            name: "Lamps".to_owned(),
            version: String::new(),
        };
        ModFinding::of(ModFault::OtherGame, "26.4.1", vec![one])
    };
    let mut both = of("a.jar");
    both.adds(of("b.jar"));

    assert!(of("a.jar").covers(&of("a.jar")));
    // Two mods can have the same name.
    assert!(!of("a.jar").covers(&of("b.jar")));
    assert!(both.covers(&of("b.jar")) && !of("b.jar").covers(&both));
}

#[test]
fn a_mod_of_the_same_name_is_another_one() {
    // The two with one name are packed into a third, so they have no file of their own.
    let trial = Trial::new(&[], &[]);
    let twin = |id: &str| {
        let about = json!({ "id": id, "name": "Twin", "version": "1.0.0" });
        a_mod(&about.to_string())
    };
    let jars = json!([{ "file": "one.jar" }, { "file": "two.jar" }]);
    let box_of = says_of_itself("Box", "1.0.0", "jars", &jars);
    let inside = [("one.jar", twin("one")), ("two.jar", twin("two"))];
    fs::write(trial.mods().join("box.jar"), packed(&box_of, &inside)).unwrap();
    let asking = |depends: Value| {
        write(&trial, "moss.jar", &asks("Moss", &depends));
        let [finding] = found(&trial).try_into().unwrap();
        assert_eq!(in_short(&finding), "OtherBuild Twin: Moss");
        finding
    };
    let one = asking(json!({ "one": ">=2" }));
    let two = asking(json!({ "two": ">=2" }));
    // The player reads one line about both.
    let both = asking(json!({ "one": ">=2", "two": ">=2" }));

    assert!(!one.covers(&two) && !two.covers(&one));
    assert!(both.covers(&one) && both.covers(&two) && !one.covers(&both));
}

#[test]
fn a_mod_that_lacks_something_else_now_is_a_new_finding() {
    let trial = Trial::new(&[], &[]);
    let lacking = |id: &str| {
        write(&trial, "moss.jar", &asks("Moss", &json!({ id: "*" })));
        let [finding] = found(&trial).try_into().unwrap();
        finding
    };
    let (lens, ghost) = (lacking("lens"), lacking("ghost"));
    assert_eq!(lens.problem, ModFault::Missing);
    assert!(lens.covers(&lens) && !lens.covers(&ghost));

    // The parts of Fabric API are in one file, and an old one may lack any of them.
    let api = json!({ "id": "fabric-api", "name": "Fabric API", "version": "0.1.0" });
    write(&trial, "api.jar", &api);
    let parts = ["fabric-rendering-v1", "fabric-item-v1"].map(lacking);
    assert_eq!(in_short(&parts[0]), "OtherBuild Fabric API: Moss");
    assert!(parts[0].covers(&parts[0]) && !parts[0].covers(&parts[1]));
}
