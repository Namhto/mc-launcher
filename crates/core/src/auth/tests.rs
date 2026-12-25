use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use mc_launcher_test_server::{Answer, Server};
use reqwest::Url;
use tempfile::TempDir;

use super::*;
use crate::store::DataFolder;
use crate::{Core, Outside, net};

const SOON: Duration = Duration::from_secs(20);

/// A core whose Microsoft is the test server and whose browser writes down what it is asked to open.
struct Trial {
    core: Core,
    server: Server,
    opened: Receiver<String>,
    events: Receiver<Event>,
    /// Every line of the log so far.
    log: Vec<String>,
    _folder: TempDir,
}

impl Trial {
    fn new() -> Self {
        Self::with(SOON, true)
    }

    fn with(patience: Duration, browser_works: bool) -> Self {
        let server = Server::start();
        let folder = tempfile::tempdir().unwrap();
        let (open, opened) = channel();
        let (send, events) = channel();
        let outside = Outside {
            net: net::Settings {
                http_to_this_computer: true,
                silence: Duration::from_secs(5),
                ..net::Settings::default()
            },
            sign_in: Services {
                authorize: server.url("/authorize"),
                token: server.url("/token"),
                code: server.url("/devicecode"),
                least_pause: Duration::from_millis(20),
                ask_less_by: Duration::from_millis(200),
                patience,
            },
            browser: Box::new(move |address| {
                if !browser_works {
                    return Err(std::io::Error::other("no program for it"));
                }
                open.send(address.to_owned()).unwrap();
                Ok(())
            }),
        };
        let core = Core::with_outside(
            DataFolder::open(folder.path()).unwrap(),
            outside,
            move |event| {
                let _ = send.send(event);
            },
        );
        Self {
            core,
            server,
            opened,
            events,
            log: Vec::new(),
            _folder: folder,
        }
    }

    /// Microsoft gives these tokens for a code.
    fn gives_tokens(&self) {
        self.server.serve(
            "/token",
            [Answer::status(200).body(
                r#"{"token_type":"bearer","expires_in":3600,"access_token":"secret-access","refresh_token":"secret-refresh"}"#,
            )],
        );
    }

    /// Microsoft gives a code that lasts this many seconds, and answers the questions about it so.
    fn gives_a_code(&self, seconds: u32, answers: impl IntoIterator<Item = Answer>) {
        let code = format!(
            r#"{{"device_code":"secret-device","user_code":"ABCD2345","verification_uri":"https://www.microsoft.com/link","expires_in":{seconds},"interval":0}}"#
        );
        self.server
            .serve("/devicecode", [Answer::status(200).body(code)]);
        self.server.serve("/token", answers);
    }

    /// The page that the launcher opened, taken apart.
    fn page(&self) -> Page {
        let address = Url::parse(&self.opened.recv_timeout(SOON).expect("a page opens")).unwrap();
        Page {
            path: address.path().to_owned(),
            values: address.query_pairs().into_owned().collect(),
            address: address.into(),
        }
    }

    /// The next change of the sign-in.
    fn next(&mut self) -> SignIn {
        loop {
            match self.events.recv_timeout(SOON).expect("an event comes") {
                Event::SignIn(state) => return state,
                Event::Log(line) => self.log.push(line.text),
                _ => {}
            }
        }
    }

    /// Whether Open the page again has no page to open.
    fn has_no_page(&self) -> bool {
        self.core.open_sign_in_page().unwrap();
        self.opened.try_recv().is_err()
    }

    /// The problem of a sign-in that ended without the player being signed in.
    fn problem(&mut self) -> Error {
        match self.next() {
            SignIn::SignedOut {
                problem: Some(problem),
            } => problem,
            other => panic!("the sign-in goes on: {other:?}"),
        }
    }
}

struct Page {
    address: String,
    path: String,
    values: HashMap<String, String>,
}

impl Page {
    fn state(&self) -> &str {
        &self.values["state"]
    }

    /// Microsoft sends the browser back with this query.
    fn comes_back(&self, query: &str) -> String {
        let back = Url::parse(&self.values["redirect_uri"]).unwrap();
        assert_eq!(back.host_str(), Some("localhost"));
        let mut stream = TcpStream::connect(("127.0.0.1", back.port().unwrap())).unwrap();
        write!(stream, "GET /?{query} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Whether the port that the browser would come back to is closed, now or in a moment.
    fn port_closes(&self) -> bool {
        let back = Url::parse(&self.values["redirect_uri"]).unwrap();
        // Well before the wait for the player would end by itself.
        let until = Instant::now() + SOON / 4;
        while TcpStream::connect(("127.0.0.1", back.port().unwrap())).is_ok() {
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn comes_back_with_a_code(&self) {
        self.comes_back(&format!("code=secret-code&state={}", self.state()));
    }
}

fn form(body: &[u8]) -> HashMap<String, String> {
    let body = std::str::from_utf8(body).unwrap();
    let address = Url::parse(&format!("http://form/?{body}")).unwrap();
    address.query_pairs().into_owned().collect()
}

#[test]
fn a_client_id_has_the_shape_microsoft_gives_it() {
    assert!(is_a_client_id("c7d3b511-fe41-4ace-bee2-c699a4b39873"));
    for wrong in [
        "",
        "c7d3b511-fe41-4ace-bee2-c699a4b3987",
        "c7d3b511-fe41-4ace-bee2-c699a4b398733",
        "c7d3b511xfe41-4ace-bee2-c699a4b39873",
        "g7d3b511-fe41-4ace-bee2-c699a4b39873",
    ] {
        assert!(!is_a_client_id(wrong), "{wrong}");
    }
}

#[test]
fn the_page_is_microsofts_own_for_personal_accounts() {
    let services = Services::default();

    for address in [&services.authorize, &services.token, &services.code] {
        assert!(
            address.starts_with("https://login.microsoftonline.com/consumers/oauth2/v2.0/"),
            "{address}"
        );
    }
    assert!(services.code.ends_with("/v2.0/devicecode"));
    // Microsoft is not asked without a pause, and the RFC names the second number.
    assert_eq!(services.least_pause, Duration::from_secs(1));
    assert_eq!(services.ask_less_by, Duration::from_secs(5));
    // Long enough to set a new password on the way.
    assert_eq!(services.patience, Duration::from_secs(15 * 60));
    let problem = too_late(services.patience);
    assert!(
        problem.message.contains("not finished in 15 minutes"),
        "{problem}"
    );
}

#[test]
fn a_player_signs_in_in_the_browser_and_the_launcher_gets_the_tokens() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    assert_eq!(
        trial.core.sign_in_state(),
        SignIn::SignedOut { problem: None }
    );

    trial.core.start_sign_in().unwrap();
    assert_eq!(trial.next(), SignIn::InBrowser);
    let page = trial.page();
    assert_eq!(page.path, "/authorize");
    assert_eq!(page.values["client_id"], MICROSOFT_CLIENT_ID);
    assert_eq!(page.values["response_type"], "code");
    assert_eq!(page.values["scope"], "XboxLive.signin offline_access");
    assert_eq!(page.values["code_challenge_method"], "S256");
    assert_eq!(page.values["response_mode"], "query");
    assert_eq!(page.values["prompt"], "select_account");
    page.comes_back_with_a_code();

    assert_eq!(trial.next(), SignIn::Finishing);
    assert_eq!(trial.next(), SignIn::SignedIn);
    assert_eq!(trial.core.sign_in_state(), SignIn::SignedIn);
    assert_eq!(
        lock(&trial.core.auth.now).tokens,
        Some(Tokens {
            access: Secret::new("secret-access"),
            refresh: Secret::new("secret-refresh"),
        })
    );
    let asked = &trial.server.requests_for("/token")[0];
    let sent = form(&asked.body);
    assert_eq!(asked.method, "POST");
    assert_eq!(sent["client_id"], MICROSOFT_CLIENT_ID);
    assert_eq!(sent["grant_type"], "authorization_code");
    assert_eq!(sent["code"], "secret-code");
    assert_eq!(sent["redirect_uri"], page.values["redirect_uri"]);
    // The verifier fits the challenge, and only the challenge was in the browser.
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(&sent["code_verifier"])),
        page.values["code_challenge"]
    );
    assert!(!page.address.contains(&sent["code_verifier"]));
}

#[test]
fn nothing_of_the_sign_in_is_in_the_log_or_in_a_file() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    let page = trial.page();
    page.comes_back_with_a_code();
    while trial.next() != SignIn::SignedIn {}

    let folder = trial.core.data().root();
    let file = std::fs::read_to_string(folder.join("logs/launcher.log")).unwrap();
    assert!(file.contains("Sign-in: "), "{file}");
    let state = page.state().to_owned();
    for secret in ["secret-", &state, &page.values["code_challenge"]] {
        assert!(!file.contains(secret), "{file}");
        assert!(
            !trial.log.iter().any(|line| line.contains(secret)),
            "{:?}",
            trial.log
        );
    }
}

#[test]
fn a_forged_answer_is_passed_over_and_the_wait_goes_on() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    let page = trial.page();

    let answer = page.comes_back("code=forged&state=wrong");
    assert!(answer.starts_with("HTTP/1.1 404 "), "{answer}");
    page.comes_back_with_a_code();

    while trial.next() != SignIn::SignedIn {}
    assert_eq!(
        form(&trial.server.requests_for("/token")[0].body)["code"],
        "secret-code"
    );
}

#[test]
fn cancel_ends_the_wait_at_once_and_a_new_sign_in_works() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    let given_up = trial.page();
    assert_eq!(trial.next(), SignIn::InBrowser);

    trial.core.cancel_sign_in();
    let problem = trial.problem();
    assert_eq!(problem.code, ErrorCode::Cancelled);
    assert!(problem.message.contains("cancelled"), "{problem}");
    assert!(given_up.port_closes());
    assert!(trial.has_no_page());
    // Nobody is there to be cancelled any more.
    trial.core.cancel_sign_in();

    trial.core.start_sign_in().unwrap();
    assert_eq!(trial.next(), SignIn::InBrowser);
    let page = trial.page();
    assert_ne!(page.state(), given_up.state());
    page.comes_back_with_a_code();
    assert_eq!(trial.next(), SignIn::Finishing);
    assert_eq!(trial.next(), SignIn::SignedIn);
}

#[test]
fn cancel_while_microsoft_is_asked_counts_and_its_late_answer_does_not() {
    let mut trial = Trial::new();
    let late = Duration::from_millis(300);
    trial.server.serve(
        "/token",
        [Answer::status(200)
            .body(r#"{"access_token":"secret-access","refresh_token":"secret-refresh"}"#)
            .after(late)],
    );
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
    while trial.next() != SignIn::Finishing {}
    assert!(trial.has_no_page());

    trial.core.cancel_sign_in();

    assert_eq!(trial.problem().code, ErrorCode::Cancelled);
    std::thread::sleep(late * 2);
    assert!(
        !trial
            .events
            .try_iter()
            .any(|event| matches!(event, Event::SignIn(_)))
    );
    assert_eq!(lock(&trial.core.auth.now).tokens, None);
}

#[test]
fn a_second_press_does_not_open_a_second_page() {
    let mut trial = Trial::new();
    trial.gives_tokens();

    trial.core.start_sign_in().unwrap();
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
    while trial.next() != SignIn::SignedIn {}
    trial.core.start_sign_in().unwrap();

    assert!(trial.opened.try_recv().is_err());
    assert_eq!(trial.core.sign_in_state(), SignIn::SignedIn);
}

#[test]
fn a_press_while_the_page_is_open_does_not_open_a_second_one() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    let page = trial.page();

    trial.core.start_sign_in().unwrap();

    // The first page still counts, and it is the only one.
    page.comes_back_with_a_code();
    while trial.next() != SignIn::SignedIn {}
    assert!(trial.opened.try_recv().is_err());
}

#[test]
fn the_page_can_be_opened_again_and_is_the_same() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    // Nothing to open yet.
    trial.core.open_sign_in_page().unwrap();
    assert!(trial.opened.try_recv().is_err());

    trial.core.start_sign_in().unwrap();
    let first = trial.page();
    // The address is kept a moment after the browser got it.
    let again = loop {
        trial.core.open_sign_in_page().unwrap();
        if let Ok(address) = trial.opened.recv_timeout(Duration::from_millis(20)) {
            break address;
        }
    };

    assert_eq!(again, first.address);
    first.comes_back_with_a_code();
    while trial.next() != SignIn::SignedIn {}
}

#[test]
fn a_tab_that_was_closed_ends_with_the_time() {
    let mut trial = Trial::with(Duration::from_millis(200), true);

    trial.core.start_sign_in().unwrap();
    let page = trial.page();
    assert_eq!(trial.next(), SignIn::InBrowser);
    let problem = trial.problem();

    assert_eq!(problem.code, ErrorCode::SignIn);
    assert!(problem.message.contains("stopped waiting"), "{problem}");
    assert!(page.port_closes());
    assert!(trial.has_no_page());
}

#[test]
fn a_sign_in_that_was_given_up_cannot_change_the_one_after_it() {
    let mut trial = Trial::new();
    trial.core.start_sign_in().unwrap();
    let page = trial.page();
    assert_eq!(trial.next(), SignIn::InBrowser);
    let auth = &trial.core.auth;
    let given_up = Attempt {
        services: auth.services.clone(),
        browser: Arc::clone(&auth.browser),
        net: trial.core.net().unwrap().clone(),
        out: Arc::clone(&auth.out),
        now: Arc::clone(&auth.now),
        number: 0,
    };

    // Its answer came at the very moment it was given up.
    given_up.end(Ok(Tokens {
        access: Secret::new("secret-access"),
        refresh: Secret::new("secret-refresh"),
    }));

    assert_eq!(trial.core.sign_in_state(), SignIn::InBrowser);
    assert_eq!(lock(&trial.core.auth.now).tokens, None);
    trial.gives_tokens();
    page.comes_back_with_a_code();
    while trial.next() != SignIn::SignedIn {}
}

#[test]
fn a_refusal_on_microsofts_page_is_said() {
    for (reason, code, message) in [
        // The player's own no is no fault, and the UI tells the two apart by the code.
        (
            "access_denied",
            ErrorCode::Cancelled,
            "cancelled on Microsoft's page",
        ),
        (
            "server_error",
            ErrorCode::SignIn,
            "Microsoft could not finish",
        ),
    ] {
        let mut trial = Trial::new();
        trial.core.start_sign_in().unwrap();
        let page = trial.page();
        assert_eq!(trial.next(), SignIn::InBrowser);

        page.comes_back(&format!("error={reason}&state={}", page.state()));

        let problem = trial.problem();
        assert_eq!(problem.code, code);
        assert!(problem.message.contains(message), "{problem}");
        assert!(problem.detail.contains(reason), "{problem}");
    }
}

#[test]
fn a_browser_that_does_not_open_ends_the_sign_in() {
    let mut trial = Trial::with(SOON, false);

    trial.core.start_sign_in().unwrap();

    assert_eq!(trial.next(), SignIn::InBrowser);
    let problem = trial.problem();
    assert!(problem.message.contains("your browser"), "{problem}");
}

#[test]
fn an_exchange_that_fails_is_said_without_what_was_sent_or_answered() {
    for (answer, message, detail) in [
        (
            Answer::status(400)
                .body(r#"{"error":"invalid_grant","error_description":"AADSTS70000 secret-text"}"#),
            "Microsoft could not finish",
            "invalid_grant, status 400",
        ),
        (
            Answer::status(503).body("<html>secret-text"),
            "Microsoft could not finish",
            "nothing that can be read, status 503",
        ),
        (
            Answer::status(200).body(r#"{"access_token":"secret-text","refresh_token":5}"#),
            "Microsoft could not finish",
            "an answer without the tokens",
        ),
        (
            Answer::status(200).body(r#"{"access_token":"","refresh_token":"secret-text"}"#),
            "Microsoft could not finish",
            "an answer without the tokens",
        ),
        (
            Answer::status(200).body(r#"{"access_token":"secret-text","refresh_token":""}"#),
            "Microsoft could not finish",
            "an answer without the tokens",
        ),
        (
            Answer::status(200).body("secret-text").cut_after(3),
            "got no answer",
            "/token",
        ),
    ] {
        let mut trial = Trial::new();
        trial.server.serve("/token", [answer]);
        trial.core.start_sign_in().unwrap();
        trial.page().comes_back_with_a_code();
        assert_eq!(trial.next(), SignIn::InBrowser);
        assert_eq!(trial.next(), SignIn::Finishing);

        let problem = trial.problem();

        assert!(problem.message.contains(message), "{problem}");
        assert!(problem.detail.contains(detail), "{problem}");
        assert!(!problem.to_string().contains("secret"), "{problem}");
        assert_eq!(trial.server.requests_for("/token").len(), 1);
    }
}

// With a code on another device

const GIVEN: &str = r#"{"access_token":"secret-access","refresh_token":"secret-refresh"}"#;

fn says(word: &str) -> Answer {
    Answer::status(400).body(format!(
        r#"{{"error":"{word}","error_description":"secret-text"}}"#
    ))
}

fn with_code() -> SignIn {
    SignIn::WithCode {
        code: "ABCD2345".into(),
        address: "www.microsoft.com/link".into(),
    }
}

#[test]
fn a_player_signs_in_with_a_code_and_the_tokens_are_in_the_same_place() {
    let mut trial = Trial::new();
    trial.gives_a_code(
        900,
        [
            says("authorization_pending"),
            says("slow_down"),
            Answer::status(503).body("busy"),
            Answer::status(200).body(GIVEN),
        ],
    );

    trial.core.start_sign_in_with_code().unwrap();

    assert_eq!(trial.next(), SignIn::GettingCode);
    assert_eq!(trial.next(), with_code());
    assert_eq!(trial.next(), SignIn::SignedIn);
    assert_eq!(
        lock(&trial.core.auth.now).tokens,
        Some(Tokens {
            access: Secret::new("secret-access"),
            refresh: Secret::new("secret-refresh"),
        })
    );
    let asked = form(&trial.server.requests_for("/devicecode")[0].body);
    assert_eq!(asked["client_id"], MICROSOFT_CLIENT_ID);
    assert_eq!(asked["scope"], "XboxLive.signin offline_access");
    let questions = trial.server.requests_for("/token");
    assert_eq!(questions.len(), 4);
    let sent = form(&questions[0].body);
    assert_eq!(sent["client_id"], MICROSOFT_CLIENT_ID);
    assert_eq!(sent["device_code"], "secret-device");
    assert_eq!(
        sent["grant_type"],
        "urn:ietf:params:oauth:grant-type:device_code"
    );
    // Never without a pause, although Microsoft names none, and less often after the second answer.
    assert!(questions[1].at - questions[0].at >= Duration::from_millis(20));
    for pair in questions[1..].windows(2) {
        assert!(pair[1].at - pair[0].at >= Duration::from_millis(200));
    }
    // No page was opened, and nothing of it is in the log.
    assert!(trial.opened.try_recv().is_err());
    for secret in ["secret", "ABCD2345"] {
        assert!(!trial.log.iter().any(|line| line.contains(secret)));
    }
}

#[test]
fn the_pause_between_two_questions_is_the_one_that_microsoft_names() {
    let mut trial = Trial::new();
    trial.gives_a_code(900, [Answer::status(200).body(GIVEN)]);
    trial.server.serve(
        "/devicecode",
        [Answer::status(200).body(
            r#"{"device_code":"d","user_code":"ABCD2345","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":1}"#,
        )],
    );

    trial.core.start_sign_in_with_code().unwrap();
    while trial.next() != SignIn::SignedIn {}

    let (code, asked) = (
        trial.server.requests_for("/devicecode"),
        trial.server.requests_for("/token"),
    );
    assert!(asked[0].at - code[0].at >= Duration::from_secs(1));
}

#[test]
fn a_code_that_is_refused_or_too_old_ends_the_sign_in() {
    for (seconds, answer, code, message) in [
        (
            900,
            "authorization_declined",
            ErrorCode::Cancelled,
            "cancelled on Microsoft's page",
        ),
        (900, "expired_token", ErrorCode::SignIn, "no longer works"),
        // Nobody uses it, and its time is over.
        (
            1,
            "authorization_pending",
            ErrorCode::SignIn,
            "no longer works",
        ),
        (
            900,
            "invalid_client",
            ErrorCode::SignIn,
            "Microsoft could not finish",
        ),
    ] {
        let mut trial = Trial::new();
        trial.gives_a_code(seconds, [says(answer)]);
        trial.core.start_sign_in_with_code().unwrap();
        assert_eq!(trial.next(), SignIn::GettingCode);
        assert_eq!(trial.next(), with_code());
        let shown = Instant::now();

        let problem = trial.problem();

        assert!(shown.elapsed() < Duration::from_secs(5), "{answer}");
        assert_eq!(problem.code, code, "{answer}");
        assert!(problem.message.contains(message), "{problem}");
        assert!(!problem.to_string().contains("secret"), "{problem}");
    }
}

#[test]
fn a_microsoft_that_stays_away_ends_the_sign_in_with_a_code() {
    let mut trial = Trial::new();
    let away = || Answer::status(200).body("x").cut_after(0);
    // An answer in between begins the count again.
    trial.gives_a_code(
        900,
        [
            away(),
            away(),
            away(),
            away(),
            says("authorization_pending"),
            away(),
            away(),
            away(),
            away(),
            says("slow_down"),
            away(),
        ],
    );
    trial.core.start_sign_in_with_code().unwrap();
    assert_eq!(trial.next(), SignIn::GettingCode);
    assert_eq!(trial.next(), with_code());

    assert_eq!(trial.problem().code, ErrorCode::Network);

    assert_eq!(trial.server.requests_for("/token").len(), 10 + MOST_UNKNOWN);
}

#[test]
fn without_a_code_the_sign_in_ends() {
    let mut trial = Trial::new();
    trial.server.serve(
        "/devicecode",
        [Answer::status(400).body(r#"{"error":"unauthorized_client"}"#)],
    );

    trial.core.start_sign_in_with_code().unwrap();

    assert_eq!(trial.next(), SignIn::GettingCode);
    let problem = trial.problem();
    assert!(problem.detail.contains("unauthorized_client"), "{problem}");
    assert!(problem.message.contains("in your browser"), "{problem}");
}

#[test]
fn a_code_takes_the_place_of_a_browser_that_does_not_come_back() {
    let mut trial = Trial::new();
    trial.gives_a_code(900, [says("authorization_pending")]);
    trial.core.start_sign_in().unwrap();
    let page = trial.page();
    assert_eq!(trial.next(), SignIn::InBrowser);
    // The page can be opened again a moment after it was opened.
    while trial.has_no_page() {}

    trial.core.start_sign_in_with_code().unwrap();

    assert_eq!(trial.next(), SignIn::GettingCode);
    assert!(page.port_closes());
    assert!(trial.has_no_page());
    // The browser does not take the place of a code, and a second press gets no second code.
    let press_both = |trial: &Trial| {
        trial.core.start_sign_in().unwrap();
        trial.core.start_sign_in_with_code().unwrap();
    };
    press_both(&trial);
    assert_eq!(trial.next(), with_code());
    press_both(&trial);
    trial
        .server
        .serve("/token", [Answer::status(200).body(GIVEN)]);
    assert_eq!(trial.next(), SignIn::SignedIn);
    assert_eq!(trial.server.requests_for("/devicecode").len(), 1);
}

#[test]
fn cancel_ends_the_question_for_a_code() {
    let mut trial = Trial::new();
    trial.server.serve(
        "/devicecode",
        [Answer::status(200).body("x").stall_after(0)],
    );
    trial.core.start_sign_in_with_code().unwrap();
    assert_eq!(trial.next(), SignIn::GettingCode);

    trial.core.cancel_sign_in();

    assert_eq!(trial.problem().code, ErrorCode::Cancelled);
}

#[test]
fn cancel_ends_the_questions_about_a_code() {
    let mut trial = Trial::new();
    trial.gives_a_code(900, [says("authorization_pending")]);
    trial.core.start_sign_in_with_code().unwrap();
    while trial.next() != with_code() {}

    trial.core.cancel_sign_in();

    assert_eq!(trial.problem().code, ErrorCode::Cancelled);
    // One question may be on its way.
    std::thread::sleep(Duration::from_millis(100));
    let asked = trial.server.requests_for("/token").len();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(trial.server.requests_for("/token").len(), asked);
}
