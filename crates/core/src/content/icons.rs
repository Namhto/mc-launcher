//! The icons of mods and packs, and the pictures of worlds. That of a project comes from its source and is kept on the disk, so a list looks the
//! same without a network. That of a file which no source knows is inside the file.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::time::timeout;

use super::about::icon_in;
use super::packs::{self, PackKind};
use super::picture::{self, address_of};
use super::{Source, folder, side_by_side};
use crate::Outlet;
use crate::error::Result;
use crate::event::LogLevel;
use crate::instance;
use crate::net::{Net, sha1_of};
use crate::store::{not_saved, on_the_disk, replace};
use crate::world;

/// How long an icon is used before its source is asked whether there is another one.
const FRESH: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// What an icon belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum IconOf {
    /// A project, by its ID.
    Project(String),
    /// A mod in the folder of an instance, by the name of its file.
    File { instance: String, file: String },
    /// A resource pack in the folder of an instance, by the name of its file or folder.
    Pack { instance: String, file: String },
    /// A world of an instance, by the name of its folder.
    World { instance: String, folder: String },
}

/// What is known of an icon without asking anybody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Icon {
    /// The whole picture, as an address that the page can draw. Nothing when there is none.
    pub picture: Option<String>,
    /// Whether that is all there is to know. If not, the source can be asked for a newer one.
    pub is_fresh: bool,
}

/// The icons that the launcher has.
#[derive(Clone)]
pub(crate) struct Icons {
    root: PathBuf,
    net: Net,
    out: Arc<Outlet>,
    /// How long one may take to come.
    patience: Duration,
}

impl Icons {
    pub fn new(root: &Path, net: Net, out: Arc<Outlet>, patience: Duration) -> Self {
        let root = root.to_owned();
        Self {
            root,
            net,
            out,
            patience,
        }
    }

    /// Fetches the icons of these projects, and gives what each has then, in the same order. One that does not come
    /// stays as it was.
    pub async fn fetch(&self, source: &dyn Source, projects: Vec<String>) -> Vec<Option<String>> {
        if let Err(error) = self.renew(source, &projects).await {
            let line = format!("the icons of {} projects: {error}", projects.len());
            self.out.log(LogLevel::Warning, line);
        }
        let of = projects.into_iter().map(IconOf::Project).collect();
        let icons = kept(&self.root, of).await;
        icons.into_iter().map(|icon| icon.picture).collect()
    }

    async fn renew(&self, source: &dyn Source, projects: &[String]) -> Result<()> {
        let known = source.projects_of(projects).await?;
        let wanted = projects.iter().map(|id| {
            let address = known.get(id).map(|project| project.icon.clone());
            (id.clone(), address)
        });
        let missing = side_by_side(wanted.collect(), |(id, address)| {
            let icons = self.clone();
            async move {
                let new = match address {
                    Some(Some(address)) => icons.ask(&address).await.map(Some),
                    // The project has none.
                    Some(None) => Ok(Some(Vec::new())),
                    // It is gone. What the launcher has of it is all there will be.
                    None => Ok(None),
                };
                match new {
                    Ok(new) => icons.keep(&id, new).await.map(|()| None),
                    Err(reason) => Ok(Some(reason)),
                }
            }
        });
        let missing: Vec<String> = missing.await?.into_iter().flatten().collect();
        // Without a network there is the same reason for every one of them.
        if let Some(reason) = missing.first() {
            let count = missing.len();
            let line = format!("{count} icons did not come, one because of this: {reason}");
            self.out.log(LogLevel::Warning, line);
        }
        Ok(())
    }

    /// The picture at this address, or an empty one when there is none that can be used.
    async fn ask(&self, address: &str) -> std::result::Result<Vec<u8>, String> {
        let reply = timeout(self.patience, self.net.get_up_to(picture::LARGEST, address))
            .await
            .map_err(|_| format!("no answer in {:?}", self.patience))?
            .map_err(|error| error.to_string())?;
        match reply.status {
            200 if address_of(&reply.body).is_some() => Ok(reply.body),
            200 | 404 | 410 => Ok(Vec::new()),
            status => Err(format!("{}: status {status}", reply.asked)),
        }
    }

    /// Puts a picture in its place. Without a new one, what is there counts as new.
    async fn keep(&self, id: &str, new: Option<Vec<u8>>) -> Result<()> {
        on_the_disk(&place_of(&self.root, id), move |place| {
            fs::create_dir_all(place.parent().unwrap_or(place))
                .map_err(|error| not_saved(place, error))?;
            let picture = new.unwrap_or_else(|| fs::read(place).unwrap_or_default());
            replace(place, &picture)
        })
        .await
    }
}

/// Where the icon of a project is. An ID can differ from another in small and capital letters alone, which Windows
/// takes for the same name, so the file has the name of its hash.
fn place_of(root: &Path, id: &str) -> PathBuf {
    let icons = root.join("cache").join("icons");
    icons.join(sha1_of(id.as_bytes()))
}

/// The icons that the launcher has of these, in the same order. It asks nobody.
pub(crate) async fn kept(root: &Path, of: Vec<IconOf>) -> Vec<Icon> {
    let look = move |root: &Path| Ok(of.iter().map(|one| one.look(root)).collect());
    let looked = on_the_disk(root, look).await;
    looked.expect("a look at an icon cannot fail")
}

impl IconOf {
    fn look(&self, root: &Path) -> Icon {
        match self {
            Self::Project(id) => {
                let (picture, is_fresh) = of_project(root, id).unwrap_or_default();
                Icon {
                    picture: address_of(&picture),
                    is_fresh,
                }
            }
            Self::File { instance, file } => {
                let folder = instance::mods_of(root, instance).ok();
                let path = folder.and_then(|mods| folder::path_of(&mods, file));
                let picture = path.and_then(|(path, ..)| icon_in(&path));
                Icon {
                    picture: picture.and_then(|picture| address_of(&picture)),
                    is_fresh: true,
                }
            }
            Self::Pack { instance, file } => {
                let folder = instance::packs_of(root, instance, PackKind::Resource).ok();
                let picture = folder.and_then(|packs| packs::picture_of(&packs, file));
                Icon {
                    picture: picture.and_then(|picture| address_of(&picture)),
                    is_fresh: true,
                }
            }
            Self::World { instance, folder } => {
                let saves = instance::worlds_of(root, instance).ok();
                let world = saves.and_then(|saves| world::place_of(&saves, folder));
                // One byte more shows that it is too large.
                let most = picture::LARGEST as u64 + 1;
                let picture = world.and_then(|world| world::picture_of(&world, most));
                Icon {
                    picture: picture.and_then(|picture| address_of(&picture)),
                    is_fresh: true,
                }
            }
        }
    }
}

/// What is kept for a project, and whether it is new enough. It is empty for a project without an icon.
fn of_project(root: &Path, id: &str) -> io::Result<(Vec<u8>, bool)> {
    let place = place_of(root, id);
    let kept = fs::metadata(&place)?.modified()?;
    // The clock can have been put back since.
    let age = SystemTime::now().duration_since(kept).unwrap_or_default();
    Ok((fs::read(&place)?, age < FRESH))
}

#[cfg(test)]
mod tests;
