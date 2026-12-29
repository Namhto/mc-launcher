//! One question to a service whose answer is read into memory, such as a step of the sign-in.
//!
//! It is asked once: the code of a sign-in works a single time, so a second try could only fail in a
//! more confusing way. The player tries again. What is sent and what comes back can hold secrets, so
//! neither is ever part of an error or of the log.
//!
//! What everybody may have is the exception, a list (`list`) or the size of a file (`size`): it is asked for
//! again when a try fails. So is what a service that everybody may ask knows (`look_up`).

use std::time::{Duration, SystemTime};

use reqwest::header::{ACCEPT, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HeaderValue, IF_NONE_MATCH};
use reqwest::{Client, RequestBuilder, Url};
use sha1::{Digest, Sha1};
use tokio::time::{Instant, sleep, timeout};

use super::address::Address;
use super::budget::Budget;
use super::host::Host;
use super::{Inner, address, chain, expected, retry, words};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;

const JSON: &str = "application/json";

/// The longest answer that is read, in bytes. The answers of the sign-in are a few thousand.
const LONGEST_ANSWER: usize = 256 * 1024;

/// The same for a list that everybody may have. Mojang's list of game versions has 280 KB.
const LONGEST_LIST: usize = 8 * 1024 * 1024;

/// How often such a list is asked for before the launcher gives up. The player waits for it.
const TRIES_FOR_A_LIST: u32 = 3;

/// What a service answered. It has no `Debug`, because the body can hold a token.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// How long the service wants to be left alone, when it says so.
    pub wait: Option<Duration>,
    /// The name the service gave to this state of its answer.
    pub etag: Option<String>,
    /// How long the service says that the whole answer is, also when it was asked for no more than that.
    pub(crate) length: Option<u64>,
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

/// The same for something with up to so many bytes.
pub(super) async fn up_to(net: &Inner, longest: usize, url: &str) -> Result<Reply> {
    ask_for(net, url, longest, |client, url| client.get(url)).await
}

/// What came of asking for something the launcher may have already.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// The service still has what the launcher has.
    Same,
    New {
        body: Vec<u8>,
        /// To ask with the next time.
        etag: Option<String>,
    },
}

/// Asks for a list that everybody may have, and only for a list with another name than `etag`. There is
/// nothing secret in it and asking twice does no harm, so a try that fails is repeated, until
/// `patience` is over.
pub(super) async fn list(
    net: &Inner,
    url: &str,
    etag: Option<&str>,
    patience: Duration,
) -> Result<Fetched> {
    // One that no header can hold comes from a damaged file, and the whole list is asked for.
    let etag = etag.and_then(|etag| HeaderValue::from_str(etag).ok());
    let request = |client: &Client, url| {
        let request = client.get(url).header(ACCEPT, JSON);
        match &etag {
            Some(etag) => request.header(IF_NONE_MATCH, etag),
            None => request,
        }
    };
    let reply = with_tries(net, url, patience, etag.is_some(), request).await?;
    Ok(match reply.status {
        304 => Fetched::Same,
        _ => Fetched::New {
            body: reply.body,
            etag: reply.etag,
        },
    })
}

/// Asks how many bytes a file has that everybody may have, without fetching it.
pub(super) async fn size(net: &Inner, url: &str, patience: Duration) -> Result<u64> {
    let head = |client: &Client, url| client.head(url);
    let reply = with_tries(net, url, patience, false, head).await?;
    reply.length.ok_or_else(|| {
        Error::new(
            ErrorCode::WrongContent,
            words::wrong_content(reply.service),
            format!("the answer does not say its length: {}", reply.asked),
        )
    })
}

/// Asks for a small file of which only the SHA-1 is known, and gives it only when it has that one.
pub(super) async fn described(
    net: &Inner,
    url: &str,
    sha1: &str,
    patience: Duration,
) -> Result<Vec<u8>> {
    let expected = expected::sha1(sha1)?;
    let Fetched::New { body, .. } = list(net, url, None, patience).await? else {
        unreachable!("nothing was sent that the file could be the same as");
    };
    let actual = Sha1::digest(&body);
    if actual[..] == expected {
        return Ok(body);
    }
    let address = Address::parse(url, net.settings.http_to_this_computer)?;
    Err(Error::new(
        ErrorCode::WrongContent,
        words::wrong_content(address.service),
        format!(
            "{} bytes that do not have the SHA-1 {sha1}: {}",
            body.len(),
            address.shown()
        ),
    ))
}

/// Asks until there is an answer that is of use, a few times at most and no longer than `patience`. With
/// `same_will_do` that nothing has changed is such an answer.
async fn with_tries(
    net: &Inner,
    url: &str,
    patience: Duration,
    same_will_do: bool,
    request: impl Fn(&Client, Url) -> RequestBuilder,
) -> Result<Reply> {
    match timeout(patience, tried(net, url, same_will_do, request)).await {
        Ok(reply) => reply,
        Err(_) => {
            let address = Address::parse(url, net.settings.http_to_this_computer)?;
            Err(unanswered(&address, no_answer_in(patience)))
        }
    }
}

async fn tried(
    net: &Inner,
    url: &str,
    same_will_do: bool,
    request: impl Fn(&Client, Url) -> RequestBuilder,
) -> Result<Reply> {
    let mut tries = 1;
    loop {
        let asked = ask_for(net, url, LONGEST_LIST, &request).await;
        let (error, again) = match asked {
            Ok(reply) if reply.status == 200 => return Ok(reply),
            Ok(reply) if reply.status == 304 && same_will_do => return Ok(reply),
            Ok(reply) => {
                let again = reply.status >= 500 && !reply.asks_to_wait();
                (refused(&reply), again)
            }
            Err(error) => {
                let again = error.code == ErrorCode::Network;
                (error, again)
            }
        };
        if !again || tries == TRIES_FOR_A_LIST {
            return Err(error);
        }
        let (first, longest) = (net.settings.first_pause, net.settings.longest_pause);
        let pause = retry::pause(tries, first, longest, fastrand::f64());
        (net.notes)(
            LogLevel::Warning,
            format!(
                "try {tries} failed, the next one in {pause:?}: {}",
                error.detail
            ),
        );
        sleep(pause).await;
        tries += 1;
    }
}

/// The error for a status that is of no use.
fn refused(reply: &Reply) -> Error {
    reply.trouble().unwrap_or_else(|| {
        Error::new(
            ErrorCode::Unavailable,
            words::unavailable(reply.service),
            format!("status {}: {}", reply.status, reply.asked),
        )
    })
}

/// The same for a question that is about no file.
fn not_answered(reply: &Reply) -> Error {
    reply.trouble().unwrap_or_else(|| Error {
        message: words::not_answered(reply.service),
        ..refused(reply)
    })
}

/// Asks what a service that everybody may ask knows, with `question` as JSON when it does not fit into the
/// address. It is nothing when the service answers that there is no such thing. Asking twice does no harm,
/// so a try that fails is repeated, also after a 429, once the service takes questions again. `patience`
/// is for the answers and for the quiet that the service wants; the wait for its turn comes on top.
pub(super) async fn look_up(
    net: &Inner,
    url: &str,
    question: Option<&serde_json::Value>,
    budget: &Budget,
    patience: Duration,
) -> Result<Option<Vec<u8>>> {
    let address = Address::parse(url, net.settings.http_to_this_computer)?;
    let host = net.host(&address.key);
    let mut left = patience;
    let mut tries = 1;
    loop {
        let place = host.place().await;
        // Whoever asked before may have been told to wait. Nothing goes out then, and nothing is counted.
        let quiet = host.quiet_left();
        if quiet >= left {
            return Err(left_alone(&address, quiet));
        }
        if !quiet.is_zero() {
            // Another answer can make it longer meanwhile, so it is looked at again.
            drop(place);
            sleep(quiet).await;
            left -= quiet;
            continue;
        }
        // Right before the question goes out, so that it goes out when it is counted.
        budget.take().await;
        if !host.quiet_left().is_zero() {
            continue;
        }
        let began = Instant::now();
        let asked = send(
            net,
            &address,
            &host,
            LONGEST_LIST,
            |client, url| match question {
                None => client.get(url).header(ACCEPT, JSON),
                Some(question) => client
                    .post(url)
                    .header(CONTENT_TYPE, JSON)
                    .header(ACCEPT, JSON)
                    .body(question.to_string()),
            },
        );
        let Ok(asked) = timeout(left, asked).await else {
            return Err(unanswered(&address, no_answer_in(patience)));
        };
        drop(place);
        left = left.saturating_sub(began.elapsed());

        let (error, again, wait) = match asked {
            Ok(reply) if reply.status == 200 => return Ok(Some(reply.body)),
            Ok(reply) if reply.status == 404 => return Ok(None),
            Ok(reply) => {
                let again = reply.status >= 500 || reply.asks_to_wait();
                (not_answered(&reply), again, reply.wait)
            }
            Err(error) => {
                let again = error.code == ErrorCode::Network;
                (error, again, None)
            }
        };
        let (first, longest) = (net.settings.first_pause, net.settings.longest_pause);
        let pause = retry::pause(tries, first, longest, fastrand::f64());
        let pause = pause.max(wait.unwrap_or_default());
        // A player who waits for the answer is told about a long wait, and does not sit through it.
        if !again || tries == TRIES_FOR_A_LIST || pause >= left {
            return Err(error);
        }
        let detail = &error.detail;
        let line = format!("try {tries} failed, the next one in {pause:?}: {detail}");
        (net.notes)(LogLevel::Warning, line);
        sleep(pause).await;
        left -= pause;
        tries += 1;
    }
}

fn unanswered(address: &Address, reason: String) -> Error {
    Error::new(
        ErrorCode::Network,
        words::no_answer(address.service),
        // The address comes last: the log would take a word after `/token:` for a secret.
        format!("{reason}: {}", address.shown()),
    )
}

async fn ask(
    net: &Inner,
    url: &str,
    request: impl FnOnce(&Client, Url) -> RequestBuilder,
) -> Result<Reply> {
    ask_for(net, url, LONGEST_ANSWER, request).await
}

/// `longest` is the most that is read of the answer, in bytes.
async fn ask_for(
    net: &Inner,
    url: &str,
    longest: usize,
    request: impl FnOnce(&Client, Url) -> RequestBuilder,
) -> Result<Reply> {
    let address = Address::parse(url, net.settings.http_to_this_computer)?;
    let host = net.host(&address.key);
    let _place = host.place().await;
    // A player who presses a button is told about a long wait, and does not sit through it.
    let quiet = host.quiet_left();
    if quiet > net.settings.silence {
        return Err(left_alone(&address, quiet));
    }
    host.may_be_asked().await;
    send(net, &address, &host, longest, request).await
}

/// The error when a service that asked for quiet is not asked, because that is too long to wait for.
fn left_alone(address: &Address, quiet: Duration) -> Error {
    Error::new(
        ErrorCode::Network,
        words::busy_perhaps_for(Some(quiet), address.service),
        format!("not asked for {quiet:?} more: {}", address.shown()),
    )
}

/// Sends a question whose turn has come, and reads the answer.
async fn send(
    net: &Inner,
    address: &Address,
    host: &Host,
    longest: usize,
    request: impl FnOnce(&Client, Url) -> RequestBuilder,
) -> Result<Reply> {
    let failed = |reason: String| unanswered(address, reason);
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
    let etag = response.headers().get(ETAG);
    let etag = etag.and_then(|etag| Some(etag.to_str().ok()?.to_owned()));
    let length = response.headers().get(CONTENT_LENGTH);
    let length = length.and_then(|length| length.to_str().ok()?.parse().ok());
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
                    etag,
                    length,
                    service: address.service,
                    asked: address.shown(),
                });
            }
            Ok(Ok(Some(chunk))) if body.len() + chunk.len() > longest => {
                return Err(failed(format!(
                    "status {status}, and the answer is longer than {longest} bytes"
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

    /// It waits long enough for a busy computer to answer.
    fn net() -> Net {
        with_silence(Duration::from_secs(5))
    }

    fn with_silence(silence: Duration) -> Net {
        let settings = Settings {
            silence,
            http_to_this_computer: true,
            ..Settings::default()
        };
        Net::new(PathBuf::from("unused"), settings, |_, _| {}).unwrap()
    }

    fn budget() -> Budget {
        Budget::new(100, Duration::from_secs(60))
    }

    #[tokio::test]
    async fn a_lookup_says_what_there_is_and_that_there_is_none() {
        let server = Server::start();
        server.serve("/a", [Answer::status(200).body("[1]")]);
        let (net, budget, patience) = (net(), budget(), Duration::from_secs(5));
        let question = serde_json::json!({ "a": 1 });

        let [a, b] = ["/a", "/b"].map(|path| server.url(path));
        let there = net.look_up(&a, None, &budget, patience);
        assert_eq!(there.await.unwrap().as_deref(), Some(&b"[1]"[..]));
        let posted = net.look_up(&a, Some(&question), &budget, patience);
        assert!(posted.await.unwrap().is_some());
        let none = net.look_up(&b, None, &budget, patience);
        assert_eq!(none.await.unwrap(), None);

        let asked = server.requests();
        let methods: Vec<_> = asked.iter().map(|asked| &*asked.method).collect();
        assert_eq!(methods, ["GET", "POST", "GET"]);
        assert_eq!(asked[1].body, br#"{"a":1}"#);
        assert_eq!(asked[1].header("content-type"), Some(JSON));
    }

    #[tokio::test]
    async fn a_lookup_waits_as_long_as_a_busy_service_says_and_asks_again() {
        let server = Server::start();
        let busy = Answer::status(429).header("X-Ratelimit-Reset", "1");
        server.serve("/a", [busy, Answer::status(200).body("1")]);

        let there = net()
            .look_up(&server.url("/a"), None, &budget(), Duration::from_secs(10))
            .await;

        assert!(there.unwrap().is_some());
        let asked = server.requests();
        assert!(asked[1].at - asked[0].at >= Duration::from_secs(1));
    }

    #[tokio::test]
    async fn a_lookup_does_not_sit_through_a_long_wait() {
        let server = Server::start();
        let busy = Answer::status(429).header("Retry-After", "120");
        server.serve("/a", [busy]);
        let (net, budget, patience) = (net(), budget(), Duration::from_secs(3));
        let address = server.url("/a");

        for _ in 0..2 {
            let error = net.look_up(&address, None, &budget, patience).await;
            let error = error.unwrap_err();
            assert_eq!(error.code, ErrorCode::Network);
            assert!(error.message.contains("2 minutes"), "{}", error.message);
        }
        assert_eq!(server.requests().len(), 1, "it is left alone meanwhile");
    }

    #[tokio::test]
    async fn a_lookup_says_at_once_that_a_service_wants_more_quiet_than_there_is_patience() {
        let server = Server::start();
        // Less than the silence that a server is allowed, and more than the patience.
        let busy = Answer::status(429).header("X-Ratelimit-Reset", "4");
        server.serve("/a", [busy]);
        // With places for two, a third that is counted would wait for an hour.
        let budget = Budget::new(2, Duration::from_secs(60 * 60));
        let (net, address, patience) = (net(), server.url("/a"), Duration::from_secs(2));
        let began = Instant::now();

        for _ in 0..4 {
            let error = net.look_up(&address, None, &budget, patience).await;
            let error = error.unwrap_err();
            assert!(error.message.contains("is busy"), "{}", error.message);
        }

        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(server.requests().len(), 1);
    }

    #[tokio::test]
    async fn a_lookup_looks_again_when_the_quiet_grew_while_it_waited() {
        let server = Server::start();
        let wants = |seconds| Answer::status(429).header("Retry-After", seconds);
        server.serve("/a", [wants("1")]);
        server.serve("/late", [wants("20").after(Duration::from_millis(500))]);
        let (net, budget) = (net(), budget());
        let [a, late] = ["/a", "/late"].map(|path| server.url(path));

        let late = net.look_up(&late, None, &budget, Duration::from_secs(5));
        let waiting = async {
            let short = Duration::from_millis(900);
            assert!(net.look_up(&a, None, &budget, short).await.is_err());
            let began = Instant::now();
            let patience = Duration::from_secs(3);
            let error = net.look_up(&a, None, &budget, patience).await;
            (error.unwrap_err(), began.elapsed())
        };
        let (_, (error, took)) = tokio::join!(late, waiting);

        assert!(error.message.contains("is busy"), "{}", error.message);
        assert!(took < Duration::from_secs(3), "{took:?}");
    }

    #[tokio::test]
    async fn every_try_of_a_lookup_counts_and_a_refusal_is_not_repeated() {
        let server = Server::start();
        server.serve("/broken", [Answer::status(500)]);
        server.serve("/refused", [Answer::status(400)]);
        let settings = Settings {
            first_pause: Duration::from_millis(1),
            http_to_this_computer: true,
            ..Settings::default()
        };
        let net = Net::new(PathBuf::from("unused"), settings, |_, _| {}).unwrap();
        let period = Duration::from_millis(300);
        let budget = Budget::new(2, period);
        let patience = Duration::from_secs(5);

        let [refused, broken] = ["/refused", "/broken"].map(|path| server.url(path));
        let refused = net.look_up(&refused, None, &budget, patience);
        let refused = refused.await.unwrap_err();
        assert_eq!(refused.code, ErrorCode::Unavailable);
        assert_eq!(refused.message, words::not_answered(None));
        let broken = net.look_up(&broken, None, &budget, patience);
        assert_eq!(broken.await.unwrap_err().code, ErrorCode::Network);

        let asked = server.requests();
        assert_eq!(asked.len(), 4, "one refusal, and three tries");
        assert!(asked[2].at - asked[0].at >= period * 9 / 10);
        assert!(asked[3].at - asked[1].at >= period * 9 / 10);
    }

    #[tokio::test]
    async fn a_lookup_ends_when_the_patience_is_over() {
        let server = Server::start();
        server.serve("/a", [Answer::status(200).after(Duration::from_secs(3))]);

        let error = net()
            .look_up(
                &server.url("/a"),
                None,
                &budget(),
                Duration::from_millis(50),
            )
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::Network);
        assert!(
            error.detail.contains("no answer in 50ms"),
            "{}",
            error.detail
        );
    }

    async fn refused_by(net: &Net, address: &str) -> Error {
        let question = net.post_form(address, &[("code", "secret-code")]);
        // Longer than the silence that ends it where one does, so that a wait without an end fails here.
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
        let net = net();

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
                etag: None,
                length: None,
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

        let impatient = with_silence(Duration::from_millis(300));
        for (net, reason) in [
            (&impatient, "no answer"),
            (&impatient, "no answer"),
            (&net(), "longer than"),
        ] {
            let error = refused_by(net, &server.url("/token")).await;

            assert_eq!(error.code, ErrorCode::Network);
            assert!(error.detail.contains(reason), "{error}");
            assert!(error.detail.ends_with("/token"), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
        // Each question was asked once.
        assert_eq!(server.requests().len(), 3);
    }

    /// It repeats quickly, and leaves what it notes in the list.
    fn quick_net() -> (Net, std::sync::mpsc::Receiver<String>) {
        let (sender, notes) = std::sync::mpsc::channel();
        let settings = Settings {
            first_pause: Duration::from_millis(1),
            http_to_this_computer: true,
            ..Settings::default()
        };
        let net = Net::new(PathBuf::from("unused"), settings, move |_, text| {
            let _ = sender.send(text);
        });
        (net.unwrap(), notes)
    }

    const LONG: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn a_list_is_sent_again_only_when_it_has_changed() {
        let server = Server::start();
        // Mojang's have no quotes around them, which the rules ask for.
        server.serve(
            "/list",
            [
                Answer::status(200).header("ETag", "0x8D").body("one"),
                Answer::status(304).header("ETag", "0x8D"),
                Answer::status(200).body(vec![b'x'; LONGEST_ANSWER + 1]),
            ],
        );
        let ((net, _notes), address) = (quick_net(), server.url("/list"));

        let first = net.get_list(&address, None, LONG).await.unwrap();
        let etag = Some("0x8D".to_owned());
        let body = b"one".to_vec();
        assert_eq!(first, Fetched::New { body, etag });
        let second = net.get_list(&address, Some("0x8D"), LONG).await.unwrap();
        assert_eq!(second, Fetched::Same);
        // No header can hold this one.
        let third = net.get_list(&address, Some("a\nb"), LONG).await.unwrap();
        assert!(matches!(third, Fetched::New { body, etag: None } if body.len() > LONGEST_ANSWER));

        let requests = server.requests();
        let sent: Vec<_> = requests
            .iter()
            .map(|asked| asked.header("if-none-match"))
            .collect();
        assert_eq!(sent, [None, Some("0x8D"), None]);
        // Mojang leaves the ETag out of an answer that is compressed.
        assert_eq!(requests[0].header("accept-encoding"), None);
    }

    #[tokio::test]
    async fn a_list_is_asked_for_three_times_when_the_service_has_a_problem() {
        let server = Server::start();
        let broken = || Answer::status(502);
        server.serve("/back", [broken(), broken(), Answer::status(200)]);
        server.serve("/broken", [broken(), broken(), broken(), broken()]);
        let (net, notes) = quick_net();

        assert!(net.get_list(&server.url("/back"), None, LONG).await.is_ok());
        assert_eq!(notes.try_iter().count(), 2);

        let error = net.get_list(&server.url("/broken"), None, LONG).await;
        let error = error.unwrap_err();
        assert_eq!(error.code, ErrorCode::Network);
        assert_eq!(server.requests_for("/broken").len(), 3);
        let note = notes.try_iter().next().unwrap();
        assert!(note.starts_with("try 1 failed, the next one in "), "{note}");
    }

    #[tokio::test]
    async fn a_list_is_not_asked_for_again_where_that_is_of_no_use() {
        for (answer, code) in [
            (Answer::status(404), ErrorCode::Unavailable),
            // It was not asked whether anything has changed.
            (Answer::status(304), ErrorCode::Unavailable),
            (Answer::redirect("/elsewhere"), ErrorCode::Unavailable),
            (
                Answer::status(429).header("Retry-After", "120"),
                ErrorCode::Network,
            ),
            (
                Answer::status(503).header("Retry-After", "120"),
                ErrorCode::Network,
            ),
        ] {
            let server = Server::start();
            server.serve("/list", [answer]);
            let (net, _notes) = quick_net();

            let error = net.get_list(&server.url("/list"), None, LONG).await;

            assert_eq!(error.unwrap_err().code, code);
            assert_eq!(server.requests().len(), 1);
        }
    }

    #[tokio::test]
    async fn the_patience_for_a_list_holds_for_all_tries_together() {
        let server = Server::start();
        server.serve("/list", [Answer::status(200).after(LONG)]);
        let (net, _notes) = quick_net();

        let error = net
            .get_list(&server.url("/list"), None, Duration::from_millis(200))
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::Network);
        assert!(error.detail.starts_with("no answer in 200ms"), "{error}");
    }

    #[tokio::test]
    async fn the_size_of_a_file_is_asked_for_again_after_a_try_that_failed() {
        let server = Server::start();
        let file = || Answer::status(200).body("hello\n");
        server.serve("/file", [Answer::status(502), file()]);
        server.serve("/silent", [file().without_length()]);
        let (net, _notes) = quick_net();

        let size = net.size_of(&server.url("/file"), LONG).await;
        assert_eq!(size.unwrap(), 6);
        let asked = server.requests();
        assert!(asked.iter().all(|request| request.method == "HEAD"));
        assert_eq!(asked.len(), 2);

        let error = net.size_of(&server.url("/silent"), LONG).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::WrongContent);
    }

    #[tokio::test]
    async fn a_file_that_is_described_by_its_hash_is_that_file_or_an_error() {
        const HELLO_SHA1: &str = "f572d396fae9206628714fb2ce00f72e94f2258f";
        let server = Server::start();
        let broken = || Answer::status(502);
        server.serve("/hello", [broken(), Answer::status(200).body("hello\n")]);
        server.serve("/other", [Answer::status(200).body("hallo\n")]);
        server.serve("/gone", [Answer::status(404)]);
        let (net, _notes) = quick_net();
        let described = async |path: &str, sha1: &str| {
            let address = server.url(path);
            net.get_described(&address, sha1, LONG).await
        };

        // In capitals too, and after a try that failed.
        let hello = described("/hello", &HELLO_SHA1.to_uppercase()).await;
        assert_eq!(hello.unwrap(), b"hello\n");
        assert_eq!(server.requests_for("/hello").len(), 2);

        let error = described("/other", HELLO_SHA1).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::WrongContent);
        assert_eq!(
            &*error.message,
            "A file from the download server is not the one MC Launcher expected, so it was not \
             kept. Try again later."
        );
        assert!(
            error.detail.starts_with(&format!(
                "6 bytes that do not have the SHA-1 {HELLO_SHA1}: http://127.0.0.1:"
            )),
            "{error}"
        );
        // Another try would bring the same file.
        assert_eq!(server.requests_for("/other").len(), 1);

        let gone = described("/gone", HELLO_SHA1).await.unwrap_err();
        assert_eq!(gone.code, ErrorCode::Unavailable);

        // Nothing is asked for a hash that cannot be one.
        let no_hash = described("/never", "f572").await.unwrap_err();
        assert_eq!(no_hash.code, ErrorCode::InvalidInput);
        assert!(server.requests_for("/never").is_empty());
    }
}
