//! What Mojang says about the game: which versions there are.

pub mod versions;

use std::time::Duration;

pub use versions::{GameVersion, GameVersions, Kind};

/// Where Mojang is asked, and how long the player waits for the answer.
#[derive(Debug, Clone)]
pub struct Services {
    /// The list of every version of the game.
    pub versions: String,
    /// When there is a list from before to show in its place.
    pub patience: Duration,
    pub patience_without_a_list: Duration,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            versions: "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into(),
            patience: Duration::from_secs(5),
            patience_without_a_list: Duration::from_secs(30),
        }
    }
}
