//! Keeps the window on the launcher's own page. The page may call the core, so no link, no dropped
//! file and no script may bring another page into its place. A page that asks for a new window gets
//! none: that is what Tauri does when nobody says otherwise.
//!
//! This is a second line of defence. The web view may already have sent the request when the answer is
//! refused here, and an address that Tauri cannot read is let through without asking. So an address
//! from outside never becomes a link or a location of the page.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, Url};

/// Refuses every page that is not the launcher's own.
pub fn guard<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation")
        .on_navigation(|webview, url| {
            let config = webview.config();
            // While developing, the page comes from the address of Vite.
            let served = config.build.dev_url.as_ref().filter(|_| tauri::is_dev());
            is_own(url, served)
        })
        .build()
}

/// Whether an address is one of the launcher's own page. `served` is where the page comes from when
/// it is not inside the executable.
fn is_own(url: &Url, served: Option<&Url>) -> bool {
    match served {
        Some(served) => url.origin() == served.origin(),
        // How Tauri names the page inside the executable.
        None if cfg!(windows) => url.origin().ascii_serialization() == "http://tauri.localhost",
        None => url.scheme() == "tauri" && url.host_str() == Some("localhost"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(url: &str, served: Option<&str>) -> bool {
        let read = |url: &str| url.parse::<Url>().expect("the address is valid");
        is_own(&read(url), served.map(read).as_ref())
    }

    const PAGE: &str = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };

    #[test]
    fn the_launcher_stays_on_its_own_page() {
        assert!(own(&format!("{PAGE}/"), None));
        assert!(own(&format!("{PAGE}/index.html#/presets"), None));

        for other in [
            "https://example.com/",
            "http://localhost:1420/",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost:81/",
            "http://tauri.localhost@example.com/",
            "file:///C:/Users/player/page.html",
            "data:text/html,hello",
            "about:blank",
        ] {
            assert!(!own(other, None), "{other}");
        }
    }

    #[test]
    fn while_developing_the_page_comes_from_vite() {
        let vite = Some("http://localhost:1420/");

        assert!(own("http://localhost:1420/#/presets", vite));
        assert!(!own("http://localhost:1421/", vite));
        assert!(!own(PAGE, vite));
    }
}
