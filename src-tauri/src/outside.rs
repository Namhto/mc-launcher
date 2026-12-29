//! What the core reaches outside of itself: the real services, the browser of the player, and the
//! credential store and the recycle bin of the system. In a test build variables put a stand-in in their place. A
//! release build has no code that reads them, so nobody can send a player's sign-in elsewhere with them.

use mc_launcher_core::{Outside, credentials};

use crate::system;

/// Names the server that stands in for the services of the sign-in and for Mojang, such as `http://127.0.0.1:5000`.
#[cfg(debug_assertions)]
pub const SERVICES_VARIABLE: &str = "MC_LAUNCHER_TEST_SERVICES";

/// Names the file that gets each address in place of the browser, and each folder in place of the Explorer,
/// one per line. No page and no folder is opened then.
#[cfg(debug_assertions)]
pub const BROWSER_VARIABLE: &str = "MC_LAUNCHER_TEST_BROWSER";

/// Names the entries of a test in the credential store, so that it never touches those of the player.
#[cfg(debug_assertions)]
pub const CREDENTIALS_VARIABLE: &str = "MC_LAUNCHER_TEST_CREDENTIALS";

/// Any value starts the demo of the game, which needs no account.
#[cfg(debug_assertions)]
pub const DEMO_VARIABLE: &str = "MC_LAUNCHER_TEST_DEMO";

/// Names the folder that gets what a test deletes, in place of the recycle bin of whoever runs it.
#[cfg(debug_assertions)]
pub const RECYCLE_BIN_VARIABLE: &str = "MC_LAUNCHER_TEST_RECYCLE_BIN";

/// What the entries of the launcher are called there.
const CREDENTIALS: &str = "io.github.namhto.mc-launcher";

pub fn outside() -> Outside {
    let real = Outside {
        browser: Box::new(system::open_in_browser),
        credentials: credentials::of_the_system(CREDENTIALS),
        recycle: Box::new(system::put_into_the_recycle_bin),
        show_folder: Box::new(system::show_folder),
        maximise: std::sync::Arc::new(system::maximise),
        ..Outside::default()
    };
    #[cfg(debug_assertions)]
    let real = with_stand_ins(real, |name| std::env::var(name).ok());
    real
}

#[cfg(debug_assertions)]
fn with_stand_ins(mut outside: Outside, given: impl Fn(&str) -> Option<String>) -> Outside {
    if let Some(server) = given(SERVICES_VARIABLE) {
        outside.net.http_to_this_computer = true;
        outside.meta.versions = format!("{server}/versions");
        outside.meta.java = format!("{server}/java");
        outside.meta.fabric = format!("{server}/fabric");
        outside.content.modrinth = format!("{server}/modrinth");
        outside.content.hosts = vec!["127.0.0.1".to_owned()];
        outside.meta.assets = format!("{server}/assets");
        // The descriptions of the stand-in name files that it has itself.
        outside.meta.hosts = vec!["127.0.0.1".to_owned()];
        outside.sign_in.authorize = format!("{server}/authorize");
        outside.sign_in.token = format!("{server}/token");
        outside.sign_in.code = format!("{server}/devicecode");
        outside.sign_in.xbox = format!("{server}/xbox");
        outside.sign_in.xsts = format!("{server}/xsts");
        outside.sign_in.minecraft = format!("{server}/minecraft");
        outside.sign_in.licence = format!("{server}/licence");
        outside.sign_in.profile = format!("{server}/profile");
        outside.sign_in.textures = format!("{server}/texture");
    }
    if let Some(file) = given(BROWSER_VARIABLE) {
        let of_folders = file.clone();
        outside.show_folder =
            Box::new(move |folder| add(&of_folders, &folder.display().to_string()));
        outside.browser = Box::new(move |address| add(&file, address));
    }
    outside.demo = given(DEMO_VARIABLE).is_some();
    if let Some(name) = given(CREDENTIALS_VARIABLE) {
        outside.credentials = credentials::of_the_system(&name);
    }
    if let Some(bin) = given(RECYCLE_BIN_VARIABLE) {
        let bin = std::path::PathBuf::from(bin);
        outside.recycle = Box::new(move |folder| {
            let name = folder.file_name().unwrap_or_default();
            std::fs::rename(folder, bin.join(name))
        });
    }
    outside
}

#[cfg(debug_assertions)]
fn add(file: &str, line: &str) -> std::io::Result<()> {
    use std::io::Write;

    let mut file = std::fs::File::options()
        .append(true)
        .create(true)
        .open(file)?;
    writeln!(file, "{line}")
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    #[test]
    fn without_the_variables_everything_is_real() {
        let outside = with_stand_ins(Outside::default(), |_| None);

        assert!(!outside.net.http_to_this_computer);
        assert!(!outside.demo);
        assert!(
            outside
                .sign_in
                .token
                .starts_with("https://login.microsoftonline.com/")
        );
    }

    #[test]
    fn a_test_puts_a_server_and_a_file_in_place_of_the_services_and_the_browser() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("opened.txt");
        let outside = with_stand_ins(Outside::default(), |name| match name {
            SERVICES_VARIABLE => Some("http://127.0.0.1:5000".into()),
            BROWSER_VARIABLE => Some(file.display().to_string()),
            DEMO_VARIABLE => Some("1".into()),
            RECYCLE_BIN_VARIABLE => Some(folder.path().join("bin").display().to_string()),
            _ => None,
        });
        std::fs::create_dir_all(folder.path().join("bin")).unwrap();
        std::fs::create_dir(folder.path().join("survival")).unwrap();
        (outside.recycle)(&folder.path().join("survival")).unwrap();
        assert!(folder.path().join("bin/survival").is_dir());
        assert!(!folder.path().join("survival").exists());

        (outside.browser)("http://127.0.0.1:5000/a").unwrap();
        (outside.browser)("http://127.0.0.1:5000/b").unwrap();

        (outside.show_folder)(folder.path()).unwrap();
        assert!(outside.demo);

        assert_eq!(outside.meta.versions, "http://127.0.0.1:5000/versions");
        assert_eq!(outside.meta.fabric, "http://127.0.0.1:5000/fabric");
        assert_eq!(outside.content.modrinth, "http://127.0.0.1:5000/modrinth");
        assert_eq!(outside.content.hosts, ["127.0.0.1"]);
        assert_eq!(outside.meta.java, "http://127.0.0.1:5000/java");
        assert_eq!(outside.meta.assets, "http://127.0.0.1:5000/assets");
        assert_eq!(outside.meta.hosts, ["127.0.0.1"]);
        assert_eq!(outside.sign_in.authorize, "http://127.0.0.1:5000/authorize");
        assert_eq!(outside.sign_in.token, "http://127.0.0.1:5000/token");
        assert_eq!(outside.sign_in.code, "http://127.0.0.1:5000/devicecode");
        assert_eq!(outside.sign_in.xbox, "http://127.0.0.1:5000/xbox");
        assert_eq!(outside.sign_in.xsts, "http://127.0.0.1:5000/xsts");
        assert_eq!(outside.sign_in.minecraft, "http://127.0.0.1:5000/minecraft");
        assert_eq!(outside.sign_in.licence, "http://127.0.0.1:5000/licence");
        assert_eq!(outside.sign_in.profile, "http://127.0.0.1:5000/profile");
        assert_eq!(outside.sign_in.textures, "http://127.0.0.1:5000/texture");
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            format!(
                "http://127.0.0.1:5000/a\nhttp://127.0.0.1:5000/b\n{}\n",
                folder.path().display()
            )
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_test_has_entries_of_its_own_in_the_credential_store() {
        let name = format!("mc-launcher-test-outside-{}", std::process::id());
        let outside = with_stand_ins(super::outside(), |variable| {
            (variable == CREDENTIALS_VARIABLE).then(|| name.clone())
        });

        outside.credentials.set("test", "secret").unwrap();
        let there = credentials::of_the_system(&name).get("test");
        let real = super::outside().credentials.get("test");
        outside.credentials.delete("test").unwrap();

        assert_eq!(there.unwrap().as_deref(), Some("secret"));
        assert_eq!(real.unwrap(), None);
    }
}
