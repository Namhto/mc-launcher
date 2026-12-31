use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;

use super::*;
use crate::content::lock::Lock;
use crate::content::packs::tests::zip;
use crate::content::packs::{PackKind, packs_in};

const YEAR: i64 = 365 * 24 * 60 * 60;

/// The list of versions, each with the year of its release.
fn all() -> Releases {
    let years = [
        ("1.8.9", 2015),
        ("1.12.2", 2017),
        ("1.13", 2018),
        ("1.14.4", 2019),
        ("1.19.2", 2022),
        ("1.20.4", 2023),
        ("1.21.4", 2024),
        ("1.21.11", 2025),
        ("26.3", 2026),
        ("26.4.1", 2026),
        ("26.5-snapshot-1", 2027),
    ];
    let releases = years.map(|(id, year)| (id.to_owned(), i64::from(year) * YEAR));
    releases.into_iter().collect()
}

/// A folder with one pack that says this about its formats.
fn a_pack(says: &str) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let about = format!(r#"{{ "pack": {{ "description": "", {says} }} }}"#);
    fs::write(
        folder.path().join("a.zip"),
        zip(&[("pack.mcmeta", about.as_bytes())]),
    )
    .unwrap();
    folder
}

/// What the player hears of a pack in a version whose client is at this place.
fn hint_with(says: &str, game: &str, client: &Path, all: &Releases) -> Option<OtherVersion> {
    let mut packs = packs_in(
        a_pack(says).path(),
        PackKind::Resource,
        &Lock::default(),
        &[],
    )
    .unwrap();
    compare(&mut packs, game, Some(client), all);
    packs.remove(0).other_version
}

fn hint(says: &str, game: &str) -> Option<OtherVersion> {
    hint_with(says, game, Path::new("none.jar"), &all())
}

fn is(age: PackAge, game: Option<&str>) -> Option<OtherVersion> {
    let game = game.map(String::from);
    Some(OtherVersion { age, game })
}

#[test]
fn a_pack_for_the_version_of_the_instance_gets_no_hint() {
    for (says, game) in [
        (r#""pack_format": 104"#, "26.4.1"),
        (r#""pack_format": 104"#, "26.4"),
        (r#""pack_format": 1"#, "1.7.10"),
        (r#""pack_format": 3"#, "1.12.2"),
        (r#""pack_format": 97"#, "26.3"),
        (
            r#""pack_format": 15, "supported_formats": [15, 200]"#,
            "26.4.1",
        ),
        (r#""min_format": 34, "max_format": [104, 0]"#, "26.4.1"),
        (r#""min_format": [97, 1], "max_format": 97"#, "26.3"),
        // It does not say what it is made for.
        (r#""pack_format": "new""#, "26.4.1"),
    ] {
        assert_eq!(hint(says, game), None, "{says} in {game}");
    }
}

#[test]
fn a_pack_for_another_version_says_which_and_how_far_away_that_is() {
    use PackAge::{Newer, Older, TooOld};
    for (says, game, expected) in [
        (r#""pack_format": 97"#, "26.4.1", is(Older, Some("26.3"))),
        (r#""pack_format": 75"#, "26.4.1", is(Older, Some("1.21.11"))),
        // Two years are the border.
        (r#""pack_format": 46"#, "26.4.1", is(Older, Some("1.21.4"))),
        (r#""pack_format": 22"#, "26.4.1", is(TooOld, Some("1.20.4"))),
        (r#""pack_format": 4"#, "26.4.1", is(TooOld, Some("1.14.4"))),
        (r#""pack_format": 1"#, "1.12.2", is(Older, Some("1.8.9"))),
        // The textures got other names between them.
        (r#""pack_format": 3"#, "1.13", is(TooOld, Some("1.12.2"))),
        (r#""pack_format": 4"#, "1.12.2", is(Newer, Some("1.13"))),
        (r#""pack_format": 104"#, "1.8.9", is(Newer, Some("26.4"))),
        // The release that is nearest.
        (
            r#""min_format": 1, "max_format": 80"#,
            "26.4.1",
            is(Older, Some("1.21.11")),
        ),
        (
            r#""min_format": 80, "max_format": 104"#,
            "1.21.11",
            is(Newer, Some("26.1")),
        ),
        // No release has it.
        (r#""pack_format": 80"#, "26.4.1", is(Older, None)),
        (r#""pack_format": 11"#, "26.4.1", is(TooOld, None)),
        (r#""pack_format": 4"#, "1.21.4", is(TooOld, Some("1.14.4"))),
        (r#""pack_format": 0"#, "26.4.1", is(Older, None)),
        (r#""pack_format": 900"#, "26.4.1", is(Newer, None)),
        (
            r#""min_format": [97, 2], "max_format": 97"#,
            "26.3",
            is(Newer, None),
        ),
    ] {
        assert_eq!(hint(says, game), expected, "{says} in {game}");
    }
}

#[test]
fn without_the_list_of_versions_no_pack_is_too_old() {
    let none = Releases::default();
    let hint = hint_with(
        r#""pack_format": 1"#,
        "26.4.1",
        Path::new("none.jar"),
        &none,
    );
    assert_eq!(hint, is(PackAge::Older, Some("1.8.9")));
}

#[test]
fn the_client_of_the_game_says_which_format_it_takes() {
    let folder = tempfile::tempdir().unwrap();
    let client = |version: &str| -> PathBuf {
        let path = folder.path().join("client.jar");
        fs::write(&path, zip(&[("version.json", version.as_bytes())])).unwrap();
        path
    };
    let hint = |says: &str, version: &str| {
        hint_with(says, "26.5-snapshot-1", &client(version), &all()).map(|hint| hint.age)
    };
    let (old, new) = (r#""pack_format": 104"#, r#""pack_format": 107"#);

    let split = r#"{ "pack_version": { "resource_major": 107, "resource_minor": 1 } }"#;
    assert_eq!(hint(old, split), Some(PackAge::Older));
    assert_eq!(hint(new, split), None);
    let next = r#""min_format": [107, 2], "max_format": 108"#;
    assert_eq!(hint(next, split), Some(PackAge::Newer));
    let whole = r#"{ "pack_version": { "resource": 107, "data": 104 } }"#;
    assert_eq!(hint(old, whole), Some(PackAge::Older));
    assert_eq!(hint(new, whole), None);
    assert_eq!(
        hint(old, r#"{ "pack_version": 107 }"#),
        Some(PackAge::Older)
    );
    // What the client says comes before the table.
    let of_a_release = hint_with(new, "26.4.1", &client(whole), &all());
    assert_eq!(of_a_release, None);
    // Nothing is known of this version, so nothing is said.
    for unclear in ["{}", "[", r#"{ "pack_version": { "resource_major": 1 } }"#] {
        assert_eq!(hint(old, unclear), None, "{unclear}");
    }
}

#[test]
fn a_client_that_says_nothing_leaves_it_to_the_table() {
    let folder = tempfile::tempdir().unwrap();
    let client = folder.path().join("client.jar");
    fs::write(&client, "no archive").unwrap();
    let hint = hint_with(r#""pack_format": 97"#, "26.4.1", &client, &all());
    assert_eq!(hint, is(PackAge::Older, Some("26.3")));
}

#[test]
fn a_version_that_is_in_no_row_has_no_format() {
    for game in ["1.5.2", "26.5", "1.20.3-pre1", "23w31a", "b1.7.3", ""] {
        assert_eq!(listed(game), None, "{game}");
    }
    let of = |game| listed(game).map(|format| (format.major, format.minor));
    assert_eq!(of("1.21.1"), Some((34, 0)));
    assert_eq!(of("26.3"), Some((97, 1)));
}

#[test]
fn the_rows_are_in_order() {
    let versions = |row: &Row| {
        let [first, last] = [row.first, row.last].map(|one| Version::read(one).unwrap());
        (first, last)
    };
    for pair in ROWS.windows(2) {
        assert!(pair[0].format < pair[1].format, "{}", pair[1].first);
        assert!(versions(&pair[0]).1 < versions(&pair[1]).0);
    }
    assert!(ROWS.iter().map(versions).all(|(first, last)| first <= last));
}

#[test]
fn in_1_6_the_pack_is_chosen_in_the_game() {
    for game in ["1.6.1", "1.6.4"] {
        assert!(is_chosen_in_game(game), "{game}");
    }
    for game in [
        "1.5.2",
        "1.7.2",
        "1.8.9",
        "26.4.1",
        "26.5-snapshot-1",
        "13w47e",
    ] {
        assert!(!is_chosen_in_game(game), "{game}");
    }
}
