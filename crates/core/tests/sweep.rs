//! Every description that Mojang publishes, read and resolved: about 900 files, from the first
//! version of the game to the newest snapshot. It is no part of a check. Whoever changes how a
//! description is read runs it by hand:
//!
//! ```text
//! cargo test --locked -p mc-launcher-core --test sweep -- --ignored --nocapture
//! ```

mod common;

use std::sync::Arc;

use common::{Asked, Mojang, computers};
use mc_launcher_core::error::ErrorCode;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

/// As many at a time as the launcher asks of one server.
const AT_ONCE: usize = 8;

#[test]
#[ignore = "asks Mojang for about 900 files"]
fn every_version_that_mojang_publishes_is_understood() {
    let mojang = Mojang::new();
    let versions = match mojang.versions() {
        Asked::Answered(versions) => versions.versions,
        Asked::NotReached(error) => return println!("NOT RUN: {error}"),
    };
    let all = versions.len();

    let at_once = Arc::new(Semaphore::new(AT_ONCE));
    let mut asking = JoinSet::new();
    for version in versions {
        let (core, at_once) = (Arc::clone(&mojang.core), Arc::clone(&at_once));
        asking.spawn_on(
            async move {
                let _turn = at_once.acquire().await.expect("nobody closes it");
                let described = core.describe_version(&version.id).await;
                (version.id, described)
            },
            mojang.runtime.handle(),
        );
    }

    let (mut problems, mut not_reached) = (Vec::new(), Vec::new());
    while let Some(described) = mojang.runtime.block_on(asking.join_next()) {
        let (id, described) = described.expect("no task panics");
        let described = match described {
            Ok(described) => described,
            Err(error) if matches!(error.code, ErrorCode::Network | ErrorCode::Unavailable) => {
                not_reached.push(format!("{id}: {error}"));
                continue;
            }
            Err(error) => {
                problems.push(format!("{id}: {error}"));
                continue;
            }
        };
        problems.extend(described.not_understood);
        for computer in computers() {
            match described.description.resolve(&computer, &[]) {
                Ok(resolved) => {
                    if resolved.jvm.is_empty() || resolved.game.is_empty() {
                        problems.push(format!("{id} on {computer:?}: no options"));
                    }
                }
                Err(error) => problems.push(format!("{id} on {computer:?}: {error}")),
            }
        }
    }

    println!(
        "{all} versions, {} problems, {} not reached",
        problems.len(),
        not_reached.len()
    );
    for line in not_reached.iter().chain(&problems) {
        println!("{line}");
    }
    assert!(
        problems.is_empty(),
        "{} problems, see above",
        problems.len()
    );
    assert!(
        not_reached.is_empty(),
        "NOT RUN for {} versions",
        not_reached.len()
    );
}
