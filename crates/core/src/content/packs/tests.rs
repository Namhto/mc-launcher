use std::io::{Cursor, Write};

use tempfile::TempDir;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::*;

/// An archive with these files.
pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        let options = SimpleFileOptions::default();
        archive.start_file(*name, options).unwrap();
        archive.write_all(content).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

/// A pack that says this about itself.
pub(crate) fn a_pack(description: &str, format: u32) -> Vec<u8> {
    let about = serde_json::json!({ "pack": { "description": description, "pack_format": format }});
    zip(&[(ABOUT, about.to_string().as_bytes())])
}

/// What the launcher finds when `pack` in the description is this.
fn found(pack: &str) -> InstancePack {
    let folder = tempfile::tempdir().unwrap();
    let about = format!(r#"{{ "pack": {pack} }}"#);
    fs::write(
        folder.path().join("a.zip"),
        zip(&[(ABOUT, about.as_bytes())]),
    )
    .unwrap();
    packs_in(folder.path(), PackKind::Resource, &Lock::default(), &[])
        .unwrap()
        .remove(0)
}

fn folder() -> TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn every_pack_in_the_folder_is_listed() {
    let folder = folder();
    let put = |name: &str, content: &[u8]| {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    put("zebra.zip", &a_pack("Stripes", 15));
    put("§6Fancy§r Pack.zip", &a_pack("§7All of it", 34));
    put(
        "Folder/pack.mcmeta",
        br#"{"pack":{"pack_format":1,"description":"Loose"}}"#,
    );
    put("Other folder/readme.txt", b"no pack");
    put("notes.txt", b"no pack");
    put("Large.ZIP", &a_pack("The game does not see it", 15));
    put("broken.zip", b"no archive");
    put("nested.zip", &zip(&[("Pack/pack.mcmeta", b"{}")]));
    put("odd.zip", &zip(&[(ABOUT, b"{ \"pack\": ")]));

    let packs = packs_in(folder.path(), PackKind::Resource, &Lock::default(), &[]).unwrap();

    let seen: Vec<_> = packs
        .iter()
        .map(|pack| (pack.name.as_str(), pack.description.as_str(), pack.fault))
        .collect();
    assert_eq!(
        seen,
        [
            ("broken", "", Some(PackFault::Damaged)),
            ("Fancy Pack", "All of it", None),
            ("Folder", "Loose", None),
            ("nested", "", Some(PackFault::NoPack)),
            ("odd", "", Some(PackFault::Unclear)),
            ("zebra", "Stripes", None),
        ]
    );
    assert_eq!(packs[1].file, "§6Fancy§r Pack.zip");
    assert_eq!(count(folder.path(), PackKind::Resource), 6);
    // An instance that never had one.
    let none = folder.path().join("none");
    assert_eq!(
        (
            packs_in(&none, PackKind::Resource, &Lock::default(), &[]).unwrap(),
            count(&none, PackKind::Resource)
        ),
        (Vec::new(), 0)
    );
}

#[test]
fn the_formats_of_a_pack_are_read_in_every_way_they_are_written() {
    for (pack, expected) in [
        (r#"{ "pack_format": 15 }"#, Some(("15", "15"))),
        (
            r#"{ "pack_format": 18, "supported_formats": [16, 34] }"#,
            Some(("16", "34")),
        ),
        (
            r#"{ "pack_format": 18, "supported_formats": { "min_inclusive": 18, "max_inclusive": 22 } }"#,
            Some(("18", "22")),
        ),
        (r#"{ "supported_formats": 18 }"#, Some(("18", "18"))),
        (
            r#"{ "min_format": 69, "max_format": 104 }"#,
            Some(("69", "104")),
        ),
        (
            r#"{ "pack_format": 34, "supported_formats": [34, 64], "min_format": [88, 1], "max_format": [104, 0] }"#,
            Some(("88.1", "104")),
        ),
        (
            r#"{ "min_format": [88], "max_format": 88 }"#,
            Some(("88", "88")),
        ),
        // What makes no sense leaves the rest.
        (
            r#"{ "pack_format": 15, "min_format": 30, "max_format": 20 }"#,
            Some(("15", "15")),
        ),
        (
            r#"{ "pack_format": 15, "min_format": 30 }"#,
            Some(("15", "15")),
        ),
        (r#"{ "pack_format": "15" }"#, None),
        (r#"{ "pack_format": -1 }"#, None),
        (r#"{ "pack_format": 99999999999 }"#, None),
        (r#"{ "min_format": [1, 2, 3], "max_format": [] }"#, None),
        ("{}", None),
    ] {
        let pack_found = found(pack);
        let formats = pack_found.formats;
        let formats = formats.map(|both| (both.from.to_string(), both.to.to_string()));
        let expected = expected.map(|(from, to)| (from.to_owned(), to.to_owned()));
        assert_eq!((formats, pack_found.fault), (expected, None), "{pack}");
    }
    for (pack, from, to) in [
        (r#"{ "pack_format": 15 }"#, "15", "15"),
        (
            r#"{ "min_format": [88, 1], "max_format": 104 }"#,
            "88.1",
            "104",
        ),
        (
            r#"{ "min_format": [88, 1], "max_format": 88 }"#,
            "88.1",
            "88.x",
        ),
        (
            r#"{ "min_format": [88, 1], "max_format": [88, 1] }"#,
            "88.1",
            "88.1",
        ),
    ] {
        let sent = serde_json::to_value(found(pack).formats).unwrap();
        assert_eq!(sent, serde_json::json!({ "from": from, "to": to }));
    }
}

#[test]
fn the_description_can_be_a_text_of_the_game() {
    for (says, expected) in [
        (r#""Plain §lbold""#, "Plain bold"),
        (r#""Two\nlines \u202e of it""#, "Two lines of it"),
        (
            r#"{ "text": "A ", "extra": ["b", { "text": "c", "color": "red" }] }"#,
            "A bc",
        ),
        (
            r#"["One", { "translate": "a.key", "fallback": " two" }]"#,
            "One two",
        ),
        (r#"{ "translate": "a.key" }"#, ""),
        ("7", ""),
        ("null", ""),
    ] {
        assert_eq!(
            found(&format!(r#"{{ "description": {says} }}"#)).description,
            expected
        );
    }
    // As some programs write it: with a byte order mark, and a text over two lines.
    let folder = folder();
    let about = "\u{feff}{ \"pack\": { \"pack_format\": 15, \"description\": \"One\ntwo\" } }";
    fs::write(
        folder.path().join("a.zip"),
        zip(&[(ABOUT, about.as_bytes())]),
    )
    .unwrap();
    assert_eq!(
        packs_in(folder.path(), PackKind::Resource, &Lock::default(), &[]).unwrap()[0].description,
        "One two"
    );
}

#[test]
fn a_huge_description_is_not_read_to_its_end() {
    let folder = folder();
    let long = format!(
        r#"{{ "pack": {{ "description": "{}" }} }}"#,
        "a".repeat(2 * LARGEST as usize)
    );
    fs::write(
        folder.path().join("a.zip"),
        zip(&[(ABOUT, long.as_bytes())]),
    )
    .unwrap();

    assert_eq!(
        packs_in(folder.path(), PackKind::Resource, &Lock::default(), &[]).unwrap()[0].fault,
        Some(PackFault::Unclear)
    );
}

#[test]
fn a_name_of_colours_alone_is_still_a_name() {
    assert_eq!(name_of("§6§l.zip"), "§6§l.zip");
    assert_eq!(name_of("A.b.zip"), "A.b");
    assert_eq!(name_of("Folder"), "Folder");
}

#[test]
fn another_file_with_the_same_name_has_another_stamp() {
    let folder = folder();
    let file = folder.path().join("a.zip");
    fs::write(&file, a_pack("One", 15)).unwrap();
    let before = stamp_of(&file);
    assert_eq!(stamp_of(&file), before);

    fs::write(&file, a_pack("Another one", 15)).unwrap();
    assert_ne!(stamp_of(&file), before);
}

/// A shader pack with this file in it.
pub(crate) fn a_shader_pack(content: &str) -> Vec<u8> {
    zip(&[("shaders/final.fsh", content.as_bytes())])
}

#[test]
fn a_shader_pack_is_one_when_iris_finds_shaders_in_it() {
    let folder = folder();
    let put = |name: &str, content: &[u8]| {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    put("§6Mist§r.zip", &a_shader_pack("fog"));
    put(
        "nested.zip",
        &zip(&[("Mist 1.2/shaders/world0/a.fsh", b"")]),
    );
    // Shaders of the game itself, in a resource pack.
    let core = "assets/minecraft/shaders/core/a.fsh";
    put("resources.zip", &zip(&[(ABOUT, b"{}"), (core, b"")]));
    put("file.zip", &zip(&[("shaders", b""), ("my-shaders/a", b"")]));
    put("broken.zip", b"no archive");
    put("Loose/shaders/final.fsh", b"");
    put("Deeper/Mist/shaders/final.fsh", b"");
    put("Resources/pack.mcmeta", b"{}");
    // What the player has set for a pack.
    put("§6Mist§r.zip.txt", b"FOG=1");

    let packs = packs_in(folder.path(), PackKind::Shader, &Lock::default(), &[]).unwrap();

    let seen: Vec<_> = packs
        .iter()
        .map(|pack| (pack.name.as_str(), pack.fault))
        .collect();
    assert_eq!(
        seen,
        [
            ("broken", Some(PackFault::Damaged)),
            ("file", Some(PackFault::NoPack)),
            ("Loose", None),
            ("Mist", None),
            ("nested", None),
            ("resources", Some(PackFault::NoPack)),
        ]
    );
    let is_plain = |pack: &InstancePack| pack.description.is_empty() && pack.formats.is_none();
    assert!(packs.iter().all(is_plain));
    assert_eq!(count(folder.path(), PackKind::Shader), 6);
}
