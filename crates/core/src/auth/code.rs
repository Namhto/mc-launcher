//! The sign-in for a player whose browser does not find the way back: Microsoft gives a short code, the
//! player types it on Microsoft's page on any device, and the launcher asks until that is done
//! (RFC 8628).

use std::time::Duration;

use serde::Deserialize;

use super::doorway::word;
use super::secret::Secret;
use super::{Tokens, microsoft_problem, refused_there, tokens};
use crate::error::{Error, ErrorCode, Result};
use crate::net::{Reply, address};
use crate::text::say;

/// A code is worth nothing after this, whatever its answer says.
const LONGEST_LIFE: Duration = Duration::from_secs(60 * 60);

/// The pause between two questions when the answer names none, as the RFC has it.
const USUAL_PAUSE: u64 = 5;

/// What Microsoft gives for one sign-in.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Given {
    /// Belongs to the launcher: with it, whoever has it gets the tokens.
    pub device: Secret,
    /// What the player types.
    pub code: String,
    /// Where the player types it, as one reads it out: without `https://`.
    pub address: String,
    pub lasts: Duration,
    pub pause: Duration,
}

/// Reads the answer to the question for a code. Like every answer of Microsoft it is not part of an
/// error. The code and the address go to the screen, so they are only taken when they look like some.
pub(super) fn read(reply: &Reply) -> Result<Given> {
    #[derive(Deserialize)]
    struct Answer {
        device_code: String,
        user_code: String,
        verification_uri: String,
        expires_in: u64,
        interval: Option<u64>,
    }

    if reply.status != 200 {
        // The other way to sign in asks the same service, so whoever has to wait is told to.
        let busy = reply.trouble().filter(|_| reply.asks_to_wait());
        return Err(busy.unwrap_or_else(|| no_code(refusal(reply).detail)));
    }
    let answer: Answer = serde_json::from_slice(&reply.body)
        .map_err(|_| no_code("Microsoft says: an answer without a code"))?;
    let code_fits = (4..=20).contains(&answer.user_code.len())
        && answer
            .user_code
            .bytes()
            .all(|sign| sign.is_ascii_alphanumeric() || sign == b'-');
    let address = address::for_the_browser(&answer.verification_uri, false)
        .ok()
        .filter(|address| address.len() <= 100);
    match address {
        Some(address) if code_fits && !answer.device_code.is_empty() => Ok(Given {
            device: Secret::new(answer.device_code),
            code: answer.user_code,
            address: address
                .trim_start_matches("https://")
                .trim_end_matches('/')
                .to_owned(),
            lasts: Duration::from_secs(answer.expires_in).min(LONGEST_LIFE),
            pause: Duration::from_secs(answer.interval.unwrap_or(USUAL_PAUSE)),
        }),
        _ => Err(no_code("Microsoft says: a code or an address that is none")),
    }
}

/// How it stands with the code.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Standing {
    Used(Tokens),
    /// The player is not done yet.
    NotYet,
    /// Not yet, and Microsoft wants to be asked less often.
    AskLess,
    /// Microsoft is in trouble. That can pass.
    Unknown(Error),
}

/// Reads the answer to the question whether the code was used. An error ends the sign-in.
pub(super) fn standing(reply: &Reply) -> Result<Standing> {
    match (reply.status, reason(reply).as_deref()) {
        (200, _) => tokens(reply.status, &reply.body, None).map(Standing::Used),
        (429, _) | (_, Some("slow_down")) => Ok(Standing::AskLess),
        (500.., _) => Ok(Standing::Unknown(refusal(reply))),
        (_, Some("authorization_pending")) => Ok(Standing::NotYet),
        // The first is Microsoft's word, the second that of the RFC.
        (_, Some(no @ ("authorization_declined" | "access_denied"))) => Err(refused_there(no)),
        (_, Some("expired_token")) => Err(too_late()),
        _ => Err(refusal(reply)),
    }
}

/// The other way to sign in is still there.
fn no_code(detail: impl Into<String>) -> Error {
    Error::new(ErrorCode::SignIn, say("sign-in.no-code"), detail)
}

pub(super) fn too_late() -> Error {
    Error::new(
        ErrorCode::SignIn,
        say("sign-in.code-too-late"),
        "the code was not used in time",
    )
}

/// Microsoft's name for why it gives nothing.
fn reason(reply: &Reply) -> Option<String> {
    #[derive(Deserialize)]
    struct Refused {
        error: String,
    }
    serde_json::from_slice(&reply.body)
        .ok()
        .map(|refused: Refused| word(&refused.error))
}

fn refusal(reply: &Reply) -> Error {
    let reason = reason(reply).unwrap_or_else(|| "nothing that can be read".to_owned());
    microsoft_problem(&format!("{reason}, status {}", reply.status))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u16, body: &str) -> Reply {
        Reply {
            status,
            body: body.as_bytes().to_vec(),
            wait: None,
            etag: None,
            service: None,
            asked: String::new(),
        }
    }

    fn given(code: &str, address: &str, rest: &str) -> Reply {
        reply(
            200,
            &format!(
                r#"{{"device_code":"secret-device","user_code":"{code}","verification_uri":"{address}"{rest}}}"#
            ),
        )
    }

    #[test]
    fn the_code_and_the_address_are_read_for_a_person() {
        let answer = given(
            "ABCD-2345",
            "https://www.microsoft.com/link/",
            r#","expires_in":900,"interval":7,"message":"x""#,
        );

        assert_eq!(
            read(&answer).unwrap(),
            Given {
                device: Secret::new("secret-device"),
                code: "ABCD-2345".into(),
                address: "www.microsoft.com/link".into(),
                lasts: Duration::from_secs(900),
                pause: Duration::from_secs(7),
            }
        );
    }

    #[test]
    fn a_pause_that_is_not_named_and_a_life_without_end_have_a_usual_value() {
        let read = read(&given(
            "ABCD",
            "https://a.example",
            r#","expires_in":99999999"#,
        ))
        .unwrap();

        assert_eq!(read.pause, Duration::from_secs(5));
        assert_eq!(read.lasts, Duration::from_secs(3600));
    }

    #[test]
    fn what_does_not_look_like_a_code_or_an_address_is_not_shown() {
        let good = "https://a.example/link";
        let long = format!("https://a.example/{}", "a".repeat(100));
        for (code, address) in [
            ("", good),
            ("ABC", good),
            ("ABCDEFGHIJKLMNOPQRSTU", good),
            ("call 0800", good),
            ("<b>AB</b>", good),
            ("ABCD", "http://a.example/link"),
            ("ABCD", "javascript:alert(1)"),
            ("ABCD", "nothing"),
            ("ABCD", long.as_str()),
        ] {
            let error = read(&given(code, address, r#","expires_in":900"#)).unwrap_err();

            assert_eq!(error.code, ErrorCode::SignIn, "{code} {address}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
        for body in [
            r#"{"device_code":"","user_code":"ABCD","verification_uri":"https://a.example","expires_in":900}"#,
            r#"{"user_code":"ABCD"}"#,
            "",
        ] {
            assert!(read(&reply(200, body)).is_err(), "{body}");
        }
        let refused = read(&reply(400, r#"{"error":"unauthorized_client"}"#)).unwrap_err();
        assert!(refused.detail.contains("unauthorized_client, status 400"));
    }

    #[test]
    fn each_answer_says_how_it_stands() {
        let refused =
            |status, word: &str| standing(&reply(status, &format!(r#"{{"error":"{word}"}}"#)));

        assert_eq!(refused(400, "authorization_pending"), Ok(Standing::NotYet));
        assert_eq!(refused(400, "slow_down"), Ok(Standing::AskLess));
        assert_eq!(refused(429, "x"), Ok(Standing::AskLess));
        assert!(matches!(
            standing(&reply(503, "<html>")),
            Ok(Standing::Unknown(_))
        ));
        for no in ["authorization_declined", "access_denied"] {
            assert_eq!(refused(400, no).unwrap_err().code, ErrorCode::Cancelled);
        }
        let late = refused(400, "expired_token").unwrap_err();
        assert!(late.message.contains("no longer works"), "{late}");
        for other in ["bad_verification_code", "invalid_grant"] {
            let error = refused(400, other).unwrap_err();
            assert_eq!(error.code, ErrorCode::SignIn);
            assert!(error.detail.contains(other), "{error}");
        }
        assert!(standing(&reply(200, "{}")).is_err());
        assert_eq!(
            standing(&reply(200, r#"{"access_token":"a","refresh_token":"b"}"#)),
            Ok(Standing::Used(Tokens {
                access: Secret::new("a"),
                refresh: Secret::new("b"),
            }))
        );
    }
}
