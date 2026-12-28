//! What Mojang says about the game: which versions there are, and what each one is made of.

pub mod description;
pub(crate) mod java;
pub(crate) mod list;
pub mod versions;

use std::time::Duration;

pub use description::kept::Described;
pub(crate) use description::unreadable;
pub use description::{Arch, Computer, Description, Feature, Native, Os, Remote, Resolved};
pub use versions::{GameVersion, GameVersions, Kind};

/// Where Mojang is asked, and how long the player waits for the answer.
#[derive(Debug, Clone)]
pub struct Services {
    /// The list of every version of the game.
    pub versions: String,
    /// The list of the Java runtimes.
    pub java: String,
    /// What Fabric Meta knows: the versions of its loader, and the game versions it is for.
    pub fabric: String,
    /// When there is a list from before to show in its place.
    pub patience: Duration,
    pub patience_without_a_list: Duration,
    /// The servers that the files of a game version may come from: Mojang's, and Fabric's for its
    /// loader. A description that names another one is not used.
    pub hosts: Vec<String>,
    /// Where the assets are, each under its hash.
    pub assets: String,
}

/// Mojang has moved its files more than once, and old descriptions name the earlier servers.
const HOSTS: [&str; 7] = [
    "piston-meta.mojang.com",
    "piston-data.mojang.com",
    "launchermeta.mojang.com",
    "launcher.mojang.com",
    "libraries.minecraft.net",
    "resources.download.minecraft.net",
    "maven.fabricmc.net",
];

impl Default for Services {
    fn default() -> Self {
        Self {
            versions: "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into(),
            java: "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json".into(),
            fabric: "https://meta.fabricmc.net/v2/versions".into(),
            patience: Duration::from_secs(5),
            patience_without_a_list: Duration::from_secs(30),
            hosts: HOSTS.map(str::to_owned).to_vec(),
            assets: "https://resources.download.minecraft.net".into(),
        }
    }
}
