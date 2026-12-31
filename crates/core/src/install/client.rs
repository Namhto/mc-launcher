//! What the game itself says of its version, in a file inside its archive that is there since 1.14.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use serde_json::Value;
use zip::ZipArchive;

/// More than the file has in any version.
const LARGEST: u64 = 1024 * 1024;

/// The description inside the client at this place, when it has one that can be read. It blocks.
pub(crate) fn about(client: &Path) -> Option<Value> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(client).ok()?)).ok()?;
    let about = archive.by_name("version.json").ok()?;
    let mut content = Vec::new();
    about.take(LARGEST).read_to_end(&mut content).ok()?;
    serde_json::from_slice(&content).ok()
}

/// The number that a world carries which this client has saved. A newer version has a higher one.
pub(crate) fn data_version(client: &Path) -> Option<i64> {
    about(client)?.get("world_version")?.as_i64()
}
