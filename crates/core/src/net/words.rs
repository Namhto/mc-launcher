//! What a player reads when a download ends badly. The service is named as the player knows it, such
//! as Modrinth, and never the server. A server the launcher knows no name for has a sentence of its own
//! each time.

use std::time::Duration;

use crate::text::{Text, fill, say};

pub(super) fn busy(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("download.busy", &[("service", service)]),
        None => say("download.busy.unnamed"),
    }
}

/// A service that is asked no second time is busy, and may have said for how long.
pub(super) fn busy_perhaps_for(wait: Option<Duration>, service: Option<&str>) -> Text {
    match wait {
        Some(wait) if wait > Duration::from_secs(60) => busy_for(wait, service),
        _ => busy(service),
    }
}

/// The server asks to wait longer than the launcher does by itself. The time is rounded up, and is in
/// minutes up to an hour and a half. The texts have no form for one minute: a wait that short is never
/// said, see `longest_wait`.
pub(super) fn busy_for(wait: Duration, service: Option<&str>) -> Text {
    let minutes = wait.as_secs().div_ceil(60);
    let hours = minutes.div_ceil(60);
    match (minutes, hours, service) {
        (..=90, _, Some(service)) => fill(
            "download.busy-minutes",
            &[("service", service), ("minutes", &minutes.to_string())],
        ),
        (..=90, _, None) => fill(
            "download.busy-minutes.unnamed",
            &[("minutes", &minutes.to_string())],
        ),
        (_, ..=48, Some(service)) => fill(
            "download.busy-hours",
            &[("service", service), ("hours", &hours.to_string())],
        ),
        (_, ..=48, None) => fill(
            "download.busy-hours.unnamed",
            &[("hours", &hours.to_string())],
        ),
        (.., Some(service)) => fill("download.busy-long", &[("service", service)]),
        (.., None) => say("download.busy-long.unnamed"),
    }
}

pub(super) fn server_problem(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("download.server-problem", &[("service", service)]),
        None => say("download.server-problem.unnamed"),
    }
}

pub(super) fn no_connection(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("download.no-connection", &[("service", service)]),
        None => say("download.no-connection.unnamed"),
    }
}

/// A question that is no download got no answer.
pub(super) fn no_answer(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("network.no-answer", &[("service", service)]),
        None => say("network.no-answer.unnamed"),
    }
}

pub(super) fn unavailable(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("download.unavailable", &[("service", service)]),
        None => say("download.unavailable.unnamed"),
    }
}

/// A service did not take a question that is no download.
pub(super) fn not_answered(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("network.not-answered", &[("service", service)]),
        None => say("network.not-answered.unnamed"),
    }
}

pub(super) fn wrong_content(service: Option<&str>) -> Text {
    match service {
        Some(service) => fill("download.wrong-content", &[("service", service)]),
        None => say("download.wrong-content.unnamed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODRINTH: Option<&str> = Some("Modrinth");

    #[test]
    fn each_trouble_has_its_sentence_with_the_name_of_the_service_and_without() {
        for (text, named, unnamed) in [
            (
                busy as fn(Option<&str>) -> Text,
                "Modrinth is busy. Try again later.",
                "The download server is busy. Try again later.",
            ),
            (
                server_problem,
                "Modrinth has a problem. Try again later.",
                "The download server has a problem. Try again later.",
            ),
            (
                no_connection,
                "MC Launcher could not get a file from Modrinth. Check your internet connection and \
                 try again.",
                "MC Launcher could not get a file from the download server. Check your internet \
                 connection and try again.",
            ),
            (
                no_answer,
                "MC Launcher got no answer from Modrinth. Check your internet connection and try \
                 again.",
                "MC Launcher got no answer from the server. Check your internet connection and try \
                 again.",
            ),
            (
                unavailable,
                "A file that MC Launcher needs is not available from Modrinth.",
                "A file that MC Launcher needs is not available from the download server.",
            ),
            (
                wrong_content,
                "A file from Modrinth is not the one MC Launcher expected, so it was not kept. Try \
                 again later.",
                "A file from the download server is not the one MC Launcher expected, so it was not \
                 kept. Try again later.",
            ),
        ] {
            assert_eq!(text(MODRINTH), named);
            assert_eq!(text(None), unnamed);
        }
    }

    #[test]
    fn a_wait_is_said_in_minutes_then_in_hours_and_then_not_in_numbers() {
        for (seconds, time) in [
            (301, "6 minutes"),
            (3600, "60 minutes"),
            (5400, "90 minutes"),
            (5401, "2 hours"),
            (86_400, "24 hours"),
            (172_800, "48 hours"),
            (172_801, "a long time"),
            (u64::MAX, "a long time"),
        ] {
            let wait = Duration::from_secs(seconds);
            let sentence =
                |who: &str| format!("{who} is busy and asks to wait {time}. Try again later.");

            assert_eq!(*busy_for(wait, MODRINTH), sentence("Modrinth"));
            assert_eq!(*busy_for(wait, None), sentence("The download server"));
        }
    }
}
