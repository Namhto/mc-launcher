//! One question to a service whose answer is read into memory, such as a step of the sign-in.
//!
//! It is asked once: the code of a sign-in works a single time, so a second try could only fail in a
//! more confusing way. The player tries again. What is sent and what comes back can hold secrets, so
//! neither is ever part of an error or of the log.

use std::time::{Duration, SystemTime};

use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, RequestBuilder, Url};
use tokio::time::timeout;

use super::address::Address;
use super::{Inner, address, chain, retry, words};
use crate::error::{Error, ErrorCode, Result};

const JSON: &str = "application/json";

/// The longest answer that is read, in bytes. The answers of the sign-in are a few thousand.
const LONGEST_ANSWER: usize = 256 * 1024;

/// What a service answered. It has no `Debug`, because the body can hold a token.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// How long the service wants to be left alone, when it says so.
    pub wait: Option<Duration>,
    pub(crate) service: Option<&'static str>,
    /// The address that was asked, as it may be in the log.
    pub(crate) asked: String,
}

impl Reply {
    /// Whether the service has too much to do, and wants to be left alone for a while.
    pub fn asks_to_wait(&self) -> bool {
        self.status == 429 || self.wait.is_some()
    }

    /// The error for the player when the service is busy or has a problem of its own, whatever it was
    /// asked.
    pub fn trouble(&self) -> Option<Error> {
        let message = match (self.status, self.wait) {
            (429, wait) | (503, wait @ Some(_)) => words::busy_perhaps_for(wait, self.service),
            (500.., _) => words::server_problem(self.service),
            _ => return None,
        };
        let detail = format!(
            "status {}, wait {:?}: {}",
            self.status, self.wait, self.asked
        );
        Some(Error::new(ErrorCode::Network, message, detail))
    }
}

/// Sends the fields as a web form does.
pub(super) async fn form(net: &Inner, url: &str, fields: &[(&str, &str)]) -> Result<Reply> {
    let form = encoded(fields);
    ask(net, url, |client, url| {
        client
            .post(url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(ACCEPT, JSON)
            .body(form)
    })
    .await
}

pub(super) async fn json(net: &Inner, url: &str, question: &serde_json::Value) -> Result<Reply> {
    ask(net, url, |client, url| {
        client
            .post(url)
            .header(CONTENT_TYPE, JSON)
            .header(ACCEPT, JSON)
            .body(question.to_string())
    })
    .await
}

/// Asks what a service knows about the player whom the token stands for.
pub(super) async fn about_player(net: &Inner, url: &str, token: &str) -> Result<Reply> {
    ask(net, url, |client, url| {
        client.get(url).header(ACCEPT, JSON).bearer_auth(token)
    })
    .await
}

/// Asks for something small that everybody may have.
pub(super) async fn small(net: &Inner, url: &str) -> Result<Reply> {
    ask(net, url, |client, url| client.get(url)).await
}

async fn ask(
    net: &Inner,
    url: &str,
    request: impl FnOnce(&Client, Url) -> RequestBuilder,
) -> Result<Reply> {
    let address = Address::parse(url, net.settings.http_to_this_computer)?;
    let failed = |reason: String| {
        Error::new(
            ErrorCode::Network,
            words::no_answer(address.service),
            // The address comes last: the log would take a word after `/token:` for a secret.
            format!("{reason}: {}", address.shown()),
        )
    };
    let host = net.host(&address.key);
    let _place = host.place().await;
    // A player who presses a button is told about a long wait, and does not sit through it.
    let quiet = host.quiet_left();
    if quiet > net.settings.silence {
        return Err(Error::new(
            ErrorCode::Network,
            words::busy_perhaps_for(Some(quiet), address.service),
            format!("not asked for {quiet:?} more: {}", address.shown()),
        ));
    }
    host.may_be_asked().await;

    let client = if address.local {
        &net.local_direct
    } else {
        &net.web_direct
    };
    let request = request(client, address.url.clone());
    let silence = net.settings.silence;
    let mut response = match timeout(silence, request.send()).await {
        Err(_) => return Err(failed(no_answer_in(silence))),
        Ok(Err(error)) => return Err(failed(chain(error))),
        Ok(Ok(response)) => response,
    };

    let status = response.status().as_u16();
    let wait = match status {
        429 | 503 => retry::asked(response.headers(), SystemTime::now(), status == 429),
        _ => None,
    };
    if let Some(wait) = wait {
        host.quiet_for(wait.min(net.settings.longest_wait));
    }
    let mut body = Vec::new();
    loop {
        match timeout(silence, response.chunk()).await {
            Err(_) => return Err(failed(no_answer_in(silence))),
            Ok(Err(error)) => return Err(failed(chain(error))),
            Ok(Ok(None)) => {
                return Ok(Reply {
                    status,
                    body,
                    wait,
                    service: address.service,
                    asked: address.shown(),
                });
            }
            Ok(Ok(Some(chunk))) if body.len() + chunk.len() > LONGEST_ANSWER => {
                return Err(failed(format!(
                    "status {status}, and the answer is longer than {LONGEST_ANSWER} bytes"
                )));
            }
            Ok(Ok(Some(chunk))) => body.extend_from_slice(&chunk),
        }
    }
}

fn no_answer_in(silence: Duration) -> String {
    format!("no answer in {silence:?}")
}

/// The fields as the text of a form: `a=1&b=x%20y`.
fn encoded(fields: &[(&str, &str)]) -> String {
    address::with_query("https://form.invalid", fields)
        .query()
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use mc_launcher_test_server::{Answer, Server};

    use super::super::{Net, Settings};
    use super::*;

    fn net() -> Net {
        let settings = Settings {
            silence: Duration::from_millis(300),
            http_to_this_computer: true,
            ..Settings::default()
        };
        Net::new(PathBuf::from("unused"), settings, |_, _| {}).unwrap()
    }

    /// The error of a question that has no answer.
    async fn refused(server: &Server) -> Error {
        refused_by(&net(), &server.url("/token")).await
    }

    async fn refused_by(net: &Net, address: &str) -> Error {
        let question = net.post_form(address, &[("code", "secret-code")]);
        // Longer than the silence that ends it, so that a wait without an end fails here.
        let asked = timeout(Duration::from_secs(4), question)
            .await
            .expect("the question comes to an end");
        match asked {
            Ok(reply) => panic!("there is an answer with status {}", reply.status),
            Err(error) => error,
        }
    }

    #[tokio::test]
    async fn the_fields_arrive_as_a_form_and_the_answer_comes_back_whatever_its_status() {
        let server = Server::start();
        server.serve(
            "/token",
            [Answer::status(400).body(r#"{"error":"invalid_grant"}"#)],
        );

        let reply = net()
            .post_form(&server.url("/token"), &[("a", "1"), ("b", "x y&z=é")])
            .await
            .unwrap();

        assert_eq!(reply.status, 400);
        assert_eq!(reply.body, br#"{"error":"invalid_grant"}"#);
        let asked = &server.requests()[0];
        assert_eq!(asked.method, "POST");
        assert_eq!(
            asked.header("content-type"),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(asked.body, b"a=1&b=x+y%26z%3D%C3%A9");
    }

    #[tokio::test]
    async fn json_arrives_as_it_is() {
        let server = Server::start();
        server.serve("/xbox", [Answer::status(200).body("{}")]);

        net()
            .post_json(&server.url("/xbox"), &serde_json::json!({ "a": ["é"] }))
            .await
            .unwrap();

        let asked = &server.requests()[0];
        assert_eq!(asked.header("content-type"), Some("application/json"));
        assert_eq!(asked.header("accept"), Some("application/json"));
        assert_eq!(asked.body, r#"{"a":["é"]}"#.as_bytes());
    }

    #[tokio::test]
    async fn a_question_about_the_player_has_the_token_and_the_other_has_none() {
        let server = Server::start();
        server.serve("/profile", [Answer::status(404).body("{}")]);
        server.serve("/skin", [Answer::status(200).body("x")]);
        let net = net();

        let profile = net
            .get_about_player(&server.url("/profile"), "secret-token")
            .await
            .unwrap();
        let skin = net.get_small(&server.url("/skin")).await.unwrap();

        assert_eq!((profile.status, skin.status), (404, 200));
        assert_eq!(skin.body, b"x");
        let [profile, skin] = &server.requests()[..] else {
            panic!("each is asked once")
        };
        assert_eq!((&*profile.method, &*skin.method), ("GET", "GET"));
        assert_eq!(profile.header("authorization"), Some("Bearer secret-token"));
        assert_eq!(profile.header("accept"), Some("application/json"));
        assert_eq!(skin.header("authorization"), None);
    }

    #[tokio::test]
    async fn a_token_is_sent_to_nobody_else_and_is_in_no_error() {
        let server = Server::start();
        server.serve("/profile", [Answer::redirect("/elsewhere")]);
        let net = net();

        let reply = net
            .get_about_player(&server.url("/profile"), "secret-token")
            .await
            .unwrap();
        assert_eq!(reply.status, 302);
        assert_eq!(server.requests().len(), 1);

        // No header can hold this one.
        let address = server.url("/profile");
        let Err(error) = net.get_about_player(&address, "secret\ntoken").await else {
            panic!("it was sent")
        };
        assert!(!error.to_string().contains("secret"), "{error}");
    }

    #[tokio::test]
    async fn a_service_that_asks_for_a_long_quiet_gets_it_and_the_player_is_told() {
        for status in [429, 503] {
            let server = Server::start();
            server.serve(
                "/token",
                [Answer::status(status).header("Retry-After", "120")],
            );
            let (net, address) = (net(), server.url("/token"));

            let reply = net.post_form(&address, &[]).await.unwrap();

            assert_eq!(reply.wait, Some(Duration::from_secs(120)));
            let busy = "The download server is busy and asks to wait 2 minutes. Try again later.";
            let trouble = reply.trouble().unwrap();
            assert_eq!(trouble.code, ErrorCode::Network);
            assert_eq!(*trouble.message, *busy);
            // The log can say who it was.
            assert!(trouble.detail.ends_with("/token"), "{trouble:?}");
            // The next question is not sent, and nobody waits for two minutes.
            let refused = refused_by(&net, &address).await;
            assert_eq!(*refused.message, *busy);
            assert!(refused.detail.starts_with("not asked for "), "{refused:?}");
            assert_eq!(server.requests().len(), 1);
        }
    }

    #[tokio::test]
    async fn a_quiet_without_an_end_is_kept_for_the_longest_wait() {
        let server = Server::start();
        server.serve(
            "/token",
            [Answer::status(429).header("Retry-After", &u64::MAX.to_string())],
        );
        let (net, address) = (net(), server.url("/token"));

        let reply = net.post_form(&address, &[]).await.unwrap();

        let trouble = reply.trouble().unwrap();
        assert!(trouble.message.contains("a long time"), "{trouble}");
        let error = refused_by(&net, &address).await;
        assert!(error.message.contains("wait 5 minutes"), "{error}");
    }

    #[tokio::test]
    async fn the_time_of_a_limit_counts_when_the_limit_was_reached() {
        for (status, wait) in [(429, Some(120)), (503, None), (200, None)] {
            let server = Server::start();
            server.serve(
                "/token",
                [Answer::status(status).header("X-Ratelimit-Reset", "120")],
            );

            let reply = net().post_form(&server.url("/token"), &[]).await.unwrap();

            assert_eq!(reply.wait, wait.map(Duration::from_secs), "{status}");
        }
    }

    #[tokio::test]
    async fn a_short_quiet_is_waited_out() {
        let server = Server::start();
        server.serve(
            "/token",
            [
                Answer::status(429).header("Retry-After", "1"),
                Answer::status(200),
            ],
        );
        let settings = Settings {
            silence: Duration::from_secs(5),
            http_to_this_computer: true,
            ..Settings::default()
        };
        let net = Net::new(PathBuf::from("unused"), settings, |_, _| {}).unwrap();

        for status in [429, 200] {
            let reply = net.post_form(&server.url("/token"), &[]).await.unwrap();
            assert_eq!(reply.status, status);
        }

        let asked = server.requests();
        assert!(asked[1].at - asked[0].at >= Duration::from_millis(900));
    }

    #[test]
    fn only_a_busy_or_broken_service_is_trouble() {
        let said = |status, wait: Option<u64>| {
            let reply = Reply {
                status,
                body: Vec::new(),
                wait: wait.map(Duration::from_secs),
                service: Some("Xbox Live"),
                asked: String::new(),
            };
            reply.trouble().map(|error| error.message.to_string())
        };

        assert_eq!(said(200, None), None);
        assert_eq!(said(401, None), None);
        let busy = Some("Xbox Live is busy. Try again later.".to_owned());
        assert_eq!(said(429, None), busy);
        // The texts have no form for one minute.
        assert_eq!(said(429, Some(60)), busy);
        assert_eq!(
            said(429, Some(61)).unwrap(),
            "Xbox Live is busy and asks to wait 2 minutes. Try again later."
        );
        for status in [500, 503] {
            assert_eq!(
                said(status, None).unwrap(),
                "Xbox Live has a problem. Try again later."
            );
        }
    }

    #[tokio::test]
    async fn a_form_is_sent_to_nobody_else() {
        let server = Server::start();
        server.serve("/token", [Answer::redirect("/elsewhere")]);

        let reply = net()
            .post_form(&server.url("/token"), &[("code", "secret-code")])
            .await
            .unwrap();

        assert!((300..400).contains(&reply.status), "{}", reply.status);
        assert_eq!(server.requests().len(), 1);
    }

    #[tokio::test]
    async fn no_answer_is_an_error_that_holds_nothing_of_the_form() {
        let server = Server::start();
        server.serve(
            "/token",
            [
                Answer::status(200).after(Duration::from_secs(5)),
                Answer::status(200).body("secret-answer").stall_after(6),
                Answer::status(200).body(vec![b'x'; LONGEST_ANSWER + 1]),
            ],
        );

        for reason in ["no answer", "no answer", "longer than"] {
            let error = refused(&server).await;

            assert_eq!(error.code, ErrorCode::Network);
            assert!(error.detail.contains(reason), "{error}");
            assert!(error.detail.ends_with("/token"), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
        // Each question was asked once.
        assert_eq!(server.requests().len(), 3);
    }
}
