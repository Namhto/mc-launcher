//! The live scenarios of the gold set that need no window (`docs/process/e2e-gold-set.md`). They ask
//! the real services, so they are ignored on an ordinary check; `bash tools/check.sh --live` runs them.
//!
//! A scenario that cannot reach its service prints a line with "NOT RUN" and ends: that is neither
//! passed nor failed, and the check says so.

mod common;

use common::{Asked, Mojang, computers};
use mc_launcher_core::meta::Kind;

/// G1-8. Mojang changed the format of the descriptions in 26.1 and may do so again. A snapshot shows
/// it weeks before the release does.
#[test]
#[ignore = "asks Mojang: bash tools/check.sh --live"]
fn g1_8_the_newest_snapshot_still_parses() {
    let mojang = Mojang::new();
    let versions = match mojang.versions() {
        Asked::Answered(versions) => versions,
        Asked::NotReached(error) => return println!("NOT RUN: G1-8: {error}"),
    };
    // The newest first.
    let snapshots = versions.versions.iter();
    let snapshot = snapshots
        .filter(|version| version.kind == Kind::Snapshot)
        .map(|version| &version.id)
        .next();
    let snapshot = snapshot.expect("Mojang lists snapshots");
    // The release as well: on the day it comes out it is newer than any snapshot.
    let mut newest = vec![snapshot];
    if *snapshot != versions.latest {
        newest.push(&versions.latest);
    }

    for id in newest {
        let described = match mojang.describe(id) {
            Asked::Answered(described) => described,
            Asked::NotReached(error) => return println!("NOT RUN: G1-8: {error}"),
        };

        assert!(
            described.not_understood.is_empty(),
            "the description of {id} has places that the launcher does not understand: {:#?}",
            described.not_understood
        );
        for computer in computers() {
            let resolved = described.description.resolve(&computer, &[]);
            let resolved = resolved.unwrap_or_else(|error| panic!("{id} on {computer:?}: {error}"));
            assert_eq!(resolved.id, *id);
            assert!(!resolved.main_class.is_empty(), "{id}");
            assert!(resolved.libraries.len() > 10, "{id} on {computer:?}");
            assert!(resolved.jvm.contains(&"${classpath}".to_owned()), "{id}");
            assert!(resolved.game.contains(&"--version".to_owned()), "{id}");
        }
        println!("G1-8: everything in the description of {id} is understood");
    }
}
