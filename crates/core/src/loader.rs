//! Mod loaders: what the game needs beside Mojang's files before it loads mods. Fabric is the only one
//! so far.

pub mod demand;
pub mod fabric;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::Result;
use crate::meta::description::kept::Sources;

/// What loads the mods of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Loader {
    pub kind: LoaderKind,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LoaderKind {
    Fabric,
}

/// What an instance plays: a version of the game, as it is or with a loader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Played {
    pub game: String,
    pub loader: Option<Loader>,
}

impl Played {
    pub fn vanilla(game: &str) -> Self {
        Self {
            game: game.to_owned(),
            loader: None,
        }
    }

    /// The version in the shared store. A loader makes one of its own, which builds on Mojang's.
    pub fn id(&self) -> String {
        match &self.loader {
            None => self.game.clone(),
            Some(Loader {
                kind: LoaderKind::Fabric,
                version,
            }) => fabric::id_of(&self.game, version),
        }
    }

    /// Makes the version of the loader in the shared store, unless it is there and whole. The answer says
    /// whether it was made.
    pub async fn bring_loader(&self, from: &Sources<'_>) -> Result<bool> {
        match &self.loader {
            None => Ok(false),
            Some(Loader {
                kind: LoaderKind::Fabric,
                version,
            }) => fabric::bring(&self.game, version, from).await,
        }
    }
}
