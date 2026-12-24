//! The core of MC Launcher.
//!
//! This library is the only part of the launcher that touches the network, the disk and sign-in
//! tokens. It has no UI code and does not depend on Tauri, so everything in it can be called and
//! tested without a window: the command-line test binary in `crates/cli` does that. The app in
//! `src-tauri` connects it to the UI from story E1-2 on.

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
    fn app_info_names_the_launcher_and_a_three_part_version() {
        let info = app_info();

        assert_eq!(info.name, "MC Launcher");
        let parts: Vec<_> = info.version.split('.').collect();
        assert_eq!(parts.len(), 3, "version was {}", info.version);
        assert!(parts.iter().all(|part| part.parse::<u32>().is_ok()));
    }
}
