//! What the tests against the real Mojang share: a core on a data folder of its own.

use std::sync::Arc;

use mc_launcher_core::Core;
use mc_launcher_core::error::{Error, ErrorCode, Result};
use mc_launcher_core::meta::{Arch, Computer, Described, GameVersions, Os};
use mc_launcher_core::store::DataFolder;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// What came of asking Mojang. An answer that is wrong is a panic.
pub enum Asked<T> {
    Answered(T),
    /// Mojang gave no answer, so nothing can be said about the launcher.
    NotReached(Error),
}

pub struct Mojang {
    pub core: Arc<Core>,
    pub runtime: Runtime,
    _folder: TempDir,
}

impl Mojang {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let data = DataFolder::open(folder.path().join("data")).expect("a new data folder");
        Self {
            core: Arc::new(Core::new(data, |_| {})),
            runtime: tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("the runtime starts"),
            _folder: folder,
        }
    }

    pub fn versions(&self) -> Asked<GameVersions> {
        asked(self.runtime.block_on(self.core.game_versions()))
    }

    #[allow(dead_code, reason = "each test binary uses a part of this file")]
    pub fn describe(&self, id: &str) -> Asked<Described> {
        asked(self.runtime.block_on(self.core.describe_version(id)))
    }
}

pub fn asked<T>(answer: Result<T>) -> Asked<T> {
    match answer {
        Ok(answer) => Asked::Answered(answer),
        Err(error) if matches!(error.code, ErrorCode::Network | ErrorCode::Unavailable) => {
            Asked::NotReached(error)
        }
        Err(error) => panic!("{error}"),
    }
}

/// The kinds of computer that a description can tell apart.
pub fn computers() -> Vec<Computer> {
    let on = |os, arch, os_version: &str| Computer {
        os,
        arch,
        os_version: os_version.to_owned(),
    };
    vec![
        on(Os::Windows, Arch::X64, "10.0.26100"),
        on(Os::Windows, Arch::X86, "10.0.19045"),
        on(Os::Windows, Arch::Arm64, "10.0.26100"),
        on(Os::MacOs, Arch::X64, "14.5"),
        on(Os::MacOs, Arch::Arm64, "15.2"),
        on(Os::Linux, Arch::X64, "6.8"),
        on(Os::Linux, Arch::Arm64, "6.8"),
    ]
}
