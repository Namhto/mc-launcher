//! What the launcher says about itself, and the pages about it that the player can open.

use serde::{Deserialize, Serialize};
use specta::Type;

/// What the launcher says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    /// The day of the release, as "2026-12-20". Nothing for a build that is none.
    pub released: Option<&'static str>,
}

/// Whoever builds a release sets it.
const RELEASED: Option<&str> = option_env!("MC_LAUNCHER_RELEASED");
const _: () = assert!(
    match RELEASED {
        Some(day) => is_a_day(day),
        None => true,
    },
    "MC_LAUNCHER_RELEASED is not a day such as 2026-12-20"
);

const fn is_a_day(day: &str) -> bool {
    let day = day.as_bytes();
    let mut at = 0;
    while at < day.len() {
        let fits = match at {
            4 | 7 => day[at] == b'-',
            _ => day[at].is_ascii_digit(),
        };
        if !fits {
            return false;
        }
        at += 1;
    }
    // The page would not know what to write for a 13th month.
    day.len() == 10
        && two_digits(day, 5) >= 1
        && two_digits(day, 5) <= 12
        && two_digits(day, 8) >= 1
        && two_digits(day, 8) <= 31
}

/// The number of two digits that begins there.
const fn two_digits(day: &[u8], at: usize) -> u8 {
    (day[at] - b'0') * 10 + day[at + 1] - b'0'
}

pub fn app_info() -> AppInfo {
    AppInfo {
        name: "MC Launcher",
        version: env!("CARGO_PKG_VERSION"),
        released: RELEASED,
    }
}

/// A page about the launcher. The window names it, and the address is known here only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Page {
    Website,
    /// Where a problem is reported.
    Issues,
    /// What the launcher does with the data of the player.
    Privacy,
}

impl Page {
    pub(crate) fn address(self) -> &'static str {
        match self {
            Self::Website => "https://github.com/Namhto/mc-launcher",
            Self::Issues => "https://github.com/Namhto/mc-launcher/issues",
            Self::Privacy => "https://github.com/Namhto/mc-launcher#sign-in-game-files-and-privacy",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_on_privacy_is_a_part_of_the_readme() {
        let readme = include_str!("../../../README.md");
        let part = Page::Privacy.address().split('#').nth(1).unwrap();

        let titles = readme.lines().filter_map(|line| line.strip_prefix("## "));
        let mut parts = titles.map(|title| title.to_lowercase().replace(',', "").replace(' ', "-"));
        assert!(parts.any(|title| title == part), "{part}");
    }

    #[test]
    fn the_player_reads_the_address_that_opens() {
        let texts = include_str!("../../../text/en/ui.json");
        let address = Page::Website.address().strip_prefix("https://").unwrap();

        let shown = format!("\"about.website.address\": \"{address}\"");
        assert!(texts.contains(&shown), "{shown}");
    }

    #[test]
    fn a_day_of_a_release_is_written_as_one() {
        assert!(is_a_day("2026-12-20"));
        for other in [
            "",
            "20 Dec 2026",
            "2026-12-2",
            "2026-12-200",
            "2026/12/20",
            "2026-13-01",
            "2026-00-01",
            "2026-12-32",
            "2026-12-00",
        ] {
            assert!(!is_a_day(other), "{other}");
        }
    }
}
