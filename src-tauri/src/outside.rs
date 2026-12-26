//! What the core reaches outside of itself: the real services and the browser of the player. In a test
//! build two variables put a stand-in in their place. A release build has no code that reads them, so
//! nobody can send a player's sign-in elsewhere with them.

use mc_launcher_core::Outside;

use crate::system;

/// Names the server that stands in for the services of the sign-in, such as `http://127.0.0.1:5000`.
#[cfg(debug_assertions)]
pub const SERVICES_VARIABLE: &str = "MC_LAUNCHER_TEST_SERVICES";

/// Names the file that gets each address in place of the browser, one per line. No page is opened then.
#[cfg(debug_assertions)]
pub const BROWSER_VARIABLE: &str = "MC_LAUNCHER_TEST_BROWSER";

pub fn outside() -> Outside {
    let real = Outside {
        browser: Box::new(system::open_in_browser),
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
        outside.browser = Box::new(move |address| {
            use std::io::Write;

            let mut file = std::fs::File::options()
                .append(true)
                .create(true)
                .open(&file)?;
            writeln!(file, "{address}")
        });
    }
    outside
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    #[test]
    fn without_the_variables_everything_is_real() {
        let outside = with_stand_ins(Outside::default(), |_| None);

        assert!(!outside.net.http_to_this_computer);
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
            _ => None,
        });

        (outside.browser)("http://127.0.0.1:5000/a").unwrap();
        (outside.browser)("http://127.0.0.1:5000/b").unwrap();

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
            "http://127.0.0.1:5000/a\nhttp://127.0.0.1:5000/b\n"
        );
    }
}
