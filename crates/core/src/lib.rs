//! The core of MC Launcher.
//!
//! This library is the only part of the launcher that touches the network, the disk and sign-in
//! tokens. It has no UI code and does not depend on Tauri, so everything in it can be called and
//! tested without a window: the command-line test binary in `crates/cli` does that. The app in
//! `src-tauri` connects it to the UI from story E1-2 on.

pub mod auth;

/// What the launcher says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
}

/// The launcher's name and version.
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "MC Launcher",
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_gives_the_name_and_the_version_of_the_workspace() {
        let info = app_info();

        assert_eq!(info.name, "MC Launcher");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }
}
