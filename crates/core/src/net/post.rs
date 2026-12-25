//! One question to a service whose answer is read into memory, such as a step of the sign-in.
//!
//! It is asked once: the code of a sign-in works a single time, so a second try could only fail in a
//! more confusing way. The player tries again. What is sent and what comes back can hold secrets, so
//! neither is ever part of an error or of the log.

use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE};
use tokio::time::timeout;

use super::address::Address;
use super::{Inner, address, chain, words};
use crate::error::{Error, ErrorCode, Result};

/// The longest answer that is read, in bytes. The answers of the sign-in are a few thousand.
const LONGEST_ANSWER: usize = 256 * 1024;

/// What a service answered. It has no `Debug`, because the body can hold a token.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Sends the fields as a web form does.
pub(super) async fn form(net: &Inner, url: &str, fields: &[(&str, &str)]) -> Result<Reply> {
    let address = Address::parse(url, net.settings.http_to_this_computer)?;
    let failed = |reason: String| {
        Error::new(
            ErrorCode::Network,
            words::no_answer(address.service),
            format!("{}: {reason}", address.shown()),
        )
    };
    let host = net.host(&address.key);
    let _place = host.place().await;
    host.may_be_asked().await;

    let client = if address.local {
        &net.local_direct
    } else {
        &net.web_direct
    };
    let request = client
        .post(address.url.clone())
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(ACCEPT, "application/json")
        .body(encoded(fields));
    let silence = net.settings.silence;
    let mut response = match timeout(silence, request.send()).await {
        Err(_) => return Err(failed(no_answer_in(silence))),
        Ok(Err(error)) => return Err(failed(chain(error))),
        Ok(Ok(response)) => response,
    };

    let status = response.status().as_u16();
    let mut body = Vec::new();
    loop {
        match timeout(silence, response.chunk()).await {
            Err(_) => return Err(failed(no_answer_in(silence))),
            Ok(Err(error)) => return Err(failed(chain(error))),
            Ok(Ok(None)) => return Ok(Reply { status, body }),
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
        let (net, address) = (net(), server.url("/token"));
        let question = net.post_form(&address, &[("code", "secret-code")]);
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
            assert!(!error.to_string().contains("secret"), "{error}");
        }
        // Each question was asked once.
        assert_eq!(server.requests().len(), 3);
    }
}
