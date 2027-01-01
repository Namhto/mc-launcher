//! Which mods add something to the worlds that are played with them: blocks, items, creatures or land. Without such a mod
//! the game takes all of that out of a world for good, as soon as the world is opened.
//!
//! No mod says it of itself. What it ships tells it: the game wants the look of each block and item, what a creature
//! leaves behind and what land is made of in files at fixed places. A mod that makes these files only while the game
//! runs is not recognised, and neither is one that is packed into another.

use std::fs::File;
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use super::about::About;
use super::faults::files_in;
use super::folder::is_on;

/// The mods of an instance, as far as its worlds go.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct InWorlds {
    /// The IDs of those that add something to worlds.
    pub mods: Vec<String>,
    /// The IDs of all that the loader loads, and of what they stand for.
    ids: Vec<String>,
}

impl InWorlds {
    /// Looks at the mods in a folder that are on. It blocks.
    pub fn of(folder: &Path) -> Self {
        let files = files_in(folder, &[]).into_iter();
        let mut on: Vec<PathBuf> = files.map(|(file, _)| file).filter(|it| is_on(it)).collect();
        on.sort();
        let mut all = Self::default();
        for file in on {
            let Some(about) = About::read(&file).filter(|about| !about.is_for_a_server()) else {
                continue;
            };
            let ids = about.ids();
            let Some(id) = ids.first().cloned() else {
                continue;
            };
            if !about.is_for_a_player() && adds_to_worlds(&file) {
                all.mods.push(id);
            }
            all.ids.extend(ids);
        }
        all
    }

    /// Whether one of these mods is not there any more, by their IDs.
    pub fn lacks_one_of(&self, ids: &[String]) -> bool {
        ids.iter().any(|id| !self.ids.contains(id))
    }
}

/// Whether the archive of a mod has something for worlds. Only the names of its files are read.
fn adds_to_worlds(file: &Path) -> bool {
    let archive = File::open(file)
        .ok()
        .and_then(|it| ZipArchive::new(it).ok());
    archive.is_some_and(|archive| {
        let mut names = archive.file_names().flatten();
        names.any(|name| is_for_worlds(&name))
    })
}

/// Whether a mod with a file of this name adds something to worlds.
fn is_for_worlds(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    let is_json = name.ends_with(".json");
    is_json
        && match parts[..] {
            // Under the name of the game stands what only changes the look of its own blocks and items.
            ["assets", of, "blockstates" | "items", _, ..]
            | ["assets", of, "models", "item", _, ..] => of != "minecraft",
            ["data", of, "loot_table" | "loot_tables", "entities", _, ..] => of != "minecraft",
            // Land goes by the name of the game as well.
            [
                "data",
                _,
                "worldgen" | "dimension" | "dimension_type",
                _,
                ..,
            ] => true,
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::about::tests::a_mod_with;
    use super::*;

    fn put(folder: &Path, file: &str, about: &str, files: &[&str]) {
        let files: Vec<(&str, &[u8])> = files.iter().map(|name| (*name, &b"{}"[..])).collect();
        fs::write(folder.join(file), a_mod_with(about, &files)).unwrap();
    }

    #[test]
    fn what_a_mod_ships_says_whether_it_adds_to_worlds() {
        for name in [
            "assets/create/blockstates/cogwheel.json",
            "assets/waystones/items/warp_scroll.json",
            "assets/create/models/item/wrench.json",
            "data/naturalist/loot_table/entities/bear.json",
            "data/naturalist/loot_tables/entities/bear.json",
            "data/minecraft/worldgen/biome/plains.json",
            "data/aether/dimension/the_aether.json",
            "data/aether/dimension_type/the_aether.json",
        ] {
            assert!(is_for_worlds(name), "{name}");
        }
        for name in [
            "assets/minecraft/blockstates/grass_block.json",
            "assets/minecraft/models/item/bow.json",
            "assets/create/blockstates/",
            "assets/create/models/block/cogwheel.json",
            "assets/sodium/lang/en_us.json",
            "data/minecraft/loot_table/entities/cow.json",
            "data/c/tags/item/ores.json",
            "data/mod/recipe/door.json",
            "blockstates/a.json",
            "extra/assets/create/blockstates/cogwheel.json",
            "",
        ] {
            assert!(!is_for_worlds(name), "{name}");
        }
    }

    #[test]
    fn only_mods_that_the_game_of_a_player_loads_add_to_its_worlds() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let blocks = ["assets/any/blockstates/a.json"];
        put(
            folder,
            "a.jar",
            r#"{"id":"create","name":"Create","provides":["gears"]}"#,
            &blocks,
        );
        put(
            folder,
            "b.jar",
            r#"{"id":"sodium"}"#,
            &["assets/sodium/lang/en_us.json"],
        );
        put(folder, "c.jar.disabled", r#"{"id":"off"}"#, &blocks);
        put(
            folder,
            "d.jar",
            r#"{"id":"server","environment":"server"}"#,
            &blocks,
        );
        put(
            folder,
            "e.jar",
            r#"{"id":"client","environment":"client"}"#,
            &blocks,
        );
        fs::write(folder.join("f.jar"), "no archive").unwrap();

        let all = InWorlds::of(folder);

        assert_eq!(all.mods, ["create"]);
        let lacks = |id: &str| all.lacks_one_of(&[id.to_owned()]);
        for there in ["create", "gears", "sodium", "client"] {
            assert!(!lacks(there), "{there}");
        }
        for gone in ["off", "server", "aether"] {
            assert!(lacks(gone), "{gone}");
        }
        assert!(!all.lacks_one_of(&[]));
        // One of several is enough.
        let several = ["create", "aether"].map(str::to_owned);
        assert!(all.lacks_one_of(&several));
        assert_eq!(InWorlds::of(&folder.join("nothing")), InWorlds::default());
    }
}
