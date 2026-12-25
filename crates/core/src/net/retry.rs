//! How long the launcher waits before it asks a server again.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::{HeaderMap, RETRY_AFTER};

/// A count of seconds this large is a moment, written in seconds since 1970, and not a wait.
const A_MOMENT: u64 = 1_000_000_000;

/// The pause before the next try, after this many tries in a row have failed. It doubles with each
/// failure up to the longest pause. `chance`, between 0 and 1, picks a point in the upper half of
/// that time, so that downloads that failed together do not all come back at the same moment.
pub(super) fn pause(failures: u32, first: Duration, longest: Duration, chance: f64) -> Duration {
    let doubled = 2u32.saturating_pow(failures.saturating_sub(1));
    let full = first.saturating_mul(doubled).min(longest);
    full.div_f64(2.0) + full.div_f64(2.0).mul_f64(chance.clamp(0.0, 1.0))
}

/// How long a server asks the launcher to wait. `Retry-After` gives seconds or a date. When the
/// answer says that the launcher asked too often (`limited`), a server that sends no `Retry-After`
/// may say it in `X-Ratelimit-Reset`: Modrinth gives the seconds until it takes requests again
/// there, GitHub the moment.
pub(super) fn asked(headers: &HeaderMap, now: SystemTime, limited: bool) -> Option<Duration> {
    let text = |name: &str| headers.get(name)?.to_str().ok().map(str::trim);
    let until = |moment: SystemTime| moment.duration_since(now).unwrap_or(Duration::ZERO);
    // A number of seconds too large to be a moment at all is a wait without an end.
    let until_second = |second: u64| {
        UNIX_EPOCH
            .checked_add(Duration::from_secs(second))
            .map_or(Duration::MAX, until)
    };

    if let Some(after) = text(RETRY_AFTER.as_str()) {
        if let Ok(seconds) = after.parse() {
            return Some(Duration::from_secs(seconds));
        }
        if let Ok(date) = httpdate::parse_http_date(after) {
            return Some(until(date));
        }
    }
    if limited && let Some(Ok(reset)) = text("x-ratelimit-reset").map(str::parse::<u64>) {
        return Some(if reset >= A_MOMENT {
            until_second(reset)
        } else {
            Duration::from_secs(reset)
        });
    }
    None
}

/// A time to wait as a message for the player says it: rounded up, and in minutes up to an hour and a
/// half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Said {
    Minutes(u64),
    Hours(u64),
    /// More than two days.
    Long,
}

impl From<Duration> for Said {
    fn from(wait: Duration) -> Self {
        let minutes = wait.as_secs().div_ceil(60);
        let hours = minutes.div_ceil(60);
        match (minutes, hours) {
            (..=90, _) => Self::Minutes(minutes),
            (_, ..=48) => Self::Hours(hours),
            _ => Self::Long,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;
    const S: fn(u64) -> Duration = Duration::from_secs;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()))
            .collect::<HeaderMap>()
    }

    /// 1 Jan 2027, 00:00:00 UTC.
    fn new_year() -> SystemTime {
        UNIX_EPOCH + S(1_798_761_600)
    }

    #[test]
    fn the_pause_doubles_with_each_failure_up_to_the_longest() {
        let pauses: Vec<_> = (1..=7)
            .map(|failures| pause(failures, MS(500), S(8), 1.0))
            .collect();

        assert_eq!(pauses, [MS(500), S(1), S(2), S(4), S(8), S(8), S(8)]);
    }

    #[test]
    fn chance_moves_the_pause_within_its_upper_half() {
        assert_eq!(pause(3, MS(500), S(8), 0.0), S(1));
        assert_eq!(pause(3, MS(500), S(8), 0.5), MS(1500));
        assert_eq!(pause(3, MS(500), S(8), 1.0), S(2));
        assert_eq!(pause(3, MS(500), S(8), 7.0), S(2));
    }

    #[test]
    fn a_very_large_number_of_failures_is_still_the_longest_pause() {
        assert_eq!(pause(u32::MAX, MS(500), S(8), 1.0), S(8));
        assert_eq!(pause(0, MS(500), S(8), 1.0), MS(500));
    }

    #[test]
    fn retry_after_in_seconds_is_how_long_the_server_asks_to_wait() {
        let headers = headers(&[("retry-after", " 120 ")]);

        assert_eq!(asked(&headers, new_year(), false), Some(S(120)));
    }

    #[test]
    fn retry_after_as_a_date_is_the_time_until_then() {
        let headers = headers(&[("retry-after", "Fri, 01 Jan 2027 00:01:30 GMT")]);

        assert_eq!(asked(&headers, new_year(), false), Some(S(90)));
    }

    #[test]
    fn a_date_that_has_passed_means_no_wait() {
        let headers = headers(&[("retry-after", "Thu, 31 Dec 2026 23:59:00 GMT")]);

        assert_eq!(asked(&headers, new_year(), false), Some(Duration::ZERO));
    }

    #[test]
    fn modrinth_says_the_seconds_until_it_takes_requests_again() {
        let headers = headers(&[("x-ratelimit-reset", "42")]);

        assert_eq!(asked(&headers, new_year(), true), Some(S(42)));
    }

    #[test]
    fn github_says_the_moment_it_takes_requests_again() {
        let headers = headers(&[("x-ratelimit-reset", "1798761660")]);

        assert_eq!(asked(&headers, new_year(), true), Some(S(60)));
    }

    #[test]
    fn a_moment_too_far_away_is_a_wait_of_ages_and_no_crash() {
        // The first is a moment in milliseconds, which some servers send. Whether the clock of the
        // system can hold such a moment differs: Windows cannot, and the wait has no end then.
        for reset in ["1798761660000", "18446744073709551615"] {
            let headers = headers(&[("x-ratelimit-reset", reset)]);

            let wait = asked(&headers, new_year(), true).unwrap();

            assert!(wait > S(1_000_000_000_000), "{reset}: {wait:?}");
        }
    }

    #[test]
    fn the_largest_number_of_seconds_is_read_without_a_problem() {
        let headers = headers(&[("retry-after", "18446744073709551615")]);

        assert_eq!(asked(&headers, new_year(), true), Some(S(u64::MAX)));
    }

    #[test]
    fn a_date_far_away_is_a_long_wait() {
        let headers = headers(&[("retry-after", "Fri, 31 Dec 9999 23:59:59 GMT")]);

        assert!(asked(&headers, new_year(), false).unwrap() > S(200_000_000_000));
    }

    #[test]
    fn a_wait_is_said_in_minutes_then_in_hours_and_then_not_in_numbers() {
        let said: Vec<_> = [0, 1, 60, 61, 300, 5400, 5401, 86_400, 172_800, 172_801]
            .into_iter()
            .map(|seconds| Said::from(S(seconds)))
            .collect();

        assert_eq!(
            said,
            [
                Said::Minutes(0),
                Said::Minutes(1),
                Said::Minutes(1),
                Said::Minutes(2),
                Said::Minutes(5),
                Said::Minutes(90),
                Said::Hours(2),
                Said::Hours(24),
                Said::Hours(48),
                Said::Long,
            ]
        );
        assert_eq!(Said::from(S(u64::MAX)), Said::Long);
        assert_eq!(Said::from(Duration::MAX), Said::Long);
    }

    #[test]
    fn the_reset_time_counts_only_when_the_launcher_asked_too_often() {
        let headers = headers(&[("x-ratelimit-reset", "42")]);

        assert_eq!(asked(&headers, new_year(), false), None);
    }

    #[test]
    fn retry_after_comes_before_the_reset_time() {
        let headers = headers(&[("x-ratelimit-reset", "42"), ("retry-after", "7")]);

        assert_eq!(asked(&headers, new_year(), true), Some(S(7)));
    }

    #[test]
    fn a_server_that_says_nothing_readable_asks_for_nothing() {
        assert_eq!(asked(&HeaderMap::new(), new_year(), true), None);
        for nonsense in ["soon", "-5", "1.5", ""] {
            let headers = headers(&[("retry-after", nonsense), ("x-ratelimit-reset", nonsense)]);

            assert_eq!(asked(&headers, new_year(), true), None, "{nonsense:?}");
        }
    }
}
