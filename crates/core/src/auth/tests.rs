use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Instant, SystemTime};

use mc_launcher_test_server::{Answer, Server};
use reqwest::Url;
use tempfile::TempDir;

use super::*;
use crate::credentials::{CredentialStore, InMemory};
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
    credentials: Arc<Credentials>,
    folder: TempDir,
}

/// A credential store that can stop working.
#[derive(Default)]
struct Credentials {
    entries: InMemory,
    broken: AtomicBool,
    /// A new entry gets there, and the store says that it did not.
    refuses_new: AtomicBool,
    has_a_mistake: AtomicBool,
    /// Counts what a task reports. While it is there, each change takes a second.
    slow: OnceLock<Arc<AtomicUsize>>,
    /// How much was reported during each change.
    reported: Mutex<Vec<usize>>,
}

impl Credentials {
    fn works(&self) -> std::io::Result<()> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("out of order"));
        }
        Ok(())
    }

    fn breaks(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    fn refuses_new_ones(&self) {
        self.refuses_new.store(true, Ordering::Relaxed);
    }

    fn panics(&self) {
        self.has_a_mistake.store(true, Ordering::Relaxed);
    }

    fn is_repaired(&self) {
        self.broken.store(false, Ordering::Relaxed);
    }

    fn may_panic(&self) {
        let has_a_mistake = self.has_a_mistake.load(Ordering::Relaxed);
        assert!(!has_a_mistake, "the store panics");
    }

    fn takes_its_time(&self) {
        if let Some(reports) = self.slow.get() {
            let before = reports.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(1));
            let during = reports.load(Ordering::Relaxed) - before;
            self.reported.lock().unwrap().push(during);
        }
    }
}

impl CredentialStore for Credentials {
    fn set(&self, account: &str, secret: &str) -> std::io::Result<()> {
        self.works()?;
        self.may_panic();
        self.takes_its_time();
        self.entries.set(account, secret)?;
        if self.refuses_new.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("not so new"));
        }
        Ok(())
    }

    fn get(&self, account: &str) -> std::io::Result<Option<String>> {
        self.works()?;
        self.entries.get(account)
    }

    fn delete(&self, account: &str) -> std::io::Result<()> {
        self.works()?;
        self.may_panic();
        self.takes_its_time();
        self.entries.delete(account)
    }
}

/// What the core of a trial reaches.
fn outside(
    server: &Server,
    credentials: &Arc<Credentials>,
    browser: impl Fn(&str) -> std::io::Result<()> + Send + Sync + 'static,
) -> Outside {
    Outside {
        // It has no list, so no instance is made for the first start.
        meta: crate::meta::Services {
            versions: server.url("/versions"),
            ..crate::meta::Services::default()
        },
        net: net::Settings {
            http_to_this_computer: true,
            silence: SOON,
            ..net::Settings::default()
        },
        sign_in: Services {
            authorize: server.url("/authorize"),
            token: server.url("/token"),
            code: server.url("/devicecode"),
            xbox: server.url("/xbox"),
            xsts: server.url("/xsts"),
            minecraft: server.url("/minecraft"),
            licence: server.url("/licence"),
            profile: server.url("/profile"),
            textures: server.url("/texture"),
            patience_for_skin: SOON,
            least_pause: Duration::from_millis(20),
            ask_less_by: Duration::from_millis(200),
            patience: SOON,
            patience_for_renewal: SOON,
        },
        browser: Box::new(browser),
        credentials: Arc::clone(credentials) as Arc<dyn CredentialStore>,
        ..Outside::default()
    }
}

impl Trial {
    fn new() -> Self {
        Self::with(SOON, true)
    }

    fn with(patience: Duration, browser_works: bool) -> Self {
        Self::with_silence(patience, browser_works, Duration::from_secs(5))
    }

    fn with_silence(patience: Duration, browser_works: bool, silence: Duration) -> Self {
        let server = Server::start();
        // Xbox Live and Minecraft say yes, unless a test has them say something else.
        let pass = |token: &str| {
            Answer::status(200).body(format!(
                r#"{{"NotAfter":"2027-01-01T00:00:00Z","Token":"{token}","DisplayClaims":{{"xui":[{{"uhs":"4711"}}]}}}}"#
            ))
        };
        server.serve("/xbox", [pass("secret-user")]);
        server.serve("/xsts", [pass("secret-xsts")]);
        server.serve(
            "/minecraft",
            [Answer::status(200).body(
                r#"{"username":"x","access_token":"secret-minecraft","token_type":"Bearer","expires_in":86400}"#,
            )],
        );
        server.serve(
            "/licence",
            [Answer::status(200).body(
                r#"{"items":[{"name":"product_minecraft","signature":"secret"},{"name":"game_minecraft","signature":"secret"}],"signature":"secret","keyId":"1"}"#,
            )],
        );
        server.serve("/profile", [profile(SKINS)]);
        server.serve("/texture/1a4af718", [Answer::status(200).body(skin())]);
        let folder = tempfile::tempdir().unwrap();
        let credentials = Arc::new(Credentials::default());
        let (open, opened) = channel();
        let (send, events) = channel();
        let browser = move |address: &str| {
            if !browser_works {
                return Err(std::io::Error::other("no program for it"));
            }
            open.send(address.to_owned()).unwrap();
            Ok(())
        };
        let mut outside = outside(&server, &credentials, browser);
        outside.net.silence = silence;
        outside.sign_in.patience = patience;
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
            credentials,
            folder,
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

    /// The sign-in goes on to its end, and this is the player.
    fn signs_in(&mut self) -> Player {
        loop {
            match self.next() {
                SignIn::SignedIn { player, .. } => return player,
                SignIn::SignedOut { problem, .. } => panic!("it ends: {problem:?}"),
                _ => {}
            }
        }
    }

    /// Whether Open the page again has no page to open.
    fn has_no_page(&self) -> bool {
        self.core.open_sign_in_page().unwrap();
        self.opened.try_recv().is_err()
    }

    /// Microsoft is done, and the rest of the way goes well.
    fn goes_on_to_the_end(&mut self) {
        assert_eq!(self.next(), SignIn::AskingXbox);
        assert_eq!(self.next(), SignIn::AskingMinecraft);
        assert_eq!(self.next(), SignIn::LoadingProfile);
        assert_eq!(self.next(), signed_in());
        let session = lock(&self.core.auth.now).session.clone().unwrap();
        let minecraft = session.minecraft.unwrap();
        assert_eq!(session.refresh, Secret::new("secret-refresh"));
        assert_eq!(minecraft.token, Secret::new("secret-minecraft"));
        assert_eq!(session.account.id, PLAYER_ID);
        assert_eq!(session.account.name, "PixelMarten");
        let day = Duration::from_secs(24 * 60 * 60);
        let left = minecraft.until.duration_since(SystemTime::now());
        let left = left.unwrap();
        assert!(left <= day && left > day - 3 * SOON, "{left:?}");
    }

    /// The problem of a sign-in that ended without the player being signed in.
    fn problem(&mut self) -> Error {
        match self.next() {
            SignIn::SignedOut {
                problem: Some(problem),
                ..
            } => problem,
            other => panic!("the sign-in goes on: {other:?}"),
        }
    }
}

const PLAYER_ID: &str = "986dec87b7ec47ff89ff033fdb95c4b5";
const SKINS: &str = r#"[
    {"id":"1","state":"INACTIVE","url":"http://textures.minecraft.net/texture/0000","variant":"SLIM"},
    {"id":"2","state":"ACTIVE","url":"http://textures.minecraft.net/texture/1a4af718","variant":"CLASSIC"}
]"#;

/// A profile with these skins.
fn profile(skins: &str) -> Answer {
    Answer::status(200).body(format!(
        r#"{{"id":"{PLAYER_ID}","name":"PixelMarten","skins":{skins},"capes":[]}}"#
    ))
}

/// The picture of a skin that is grey all over.
fn skin() -> Vec<u8> {
    let mut picture = Vec::new();
    let mut writer = png::Encoder::new(&mut picture, 64, 64)
        .write_header()
        .unwrap();
    writer.write_image_data(&[0x77; 64 * 64]).unwrap();
    writer.finish().unwrap();
    picture
}

/// A skin whose palette ends in the middle of a colour. The reader of the picture panics at it.
fn broken_skin() -> Vec<u8> {
    let mut picture = Vec::new();
    let mut encoder = png::Encoder::new(&mut picture, 64, 64);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette([1; 5].as_slice());
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[1; 64 * 64]).unwrap();
    writer.finish().unwrap();
    picture
}

fn signed_in() -> SignIn {
    SignIn::SignedIn {
        player: Player {
            name: "PixelMarten".into(),
            face: Some(vec!["#777777".into(); 64]),
        },
        problem: None,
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

    assert_eq!(
        [
            &services.xbox,
            &services.xsts,
            &services.minecraft,
            &services.licence,
            &services.profile,
            &services.textures,
        ],
        [
            "https://user.auth.xboxlive.com/user/authenticate",
            "https://xsts.auth.xboxlive.com/xsts/authorize",
            "https://api.minecraftservices.com/authentication/login_with_xbox",
            "https://api.minecraftservices.com/entitlements/license",
            "https://api.minecraftservices.com/minecraft/profile",
            "https://textures.minecraft.net/texture",
        ]
    );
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
        SignIn::SignedOut {
            problem: None,
            failed: None
        }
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
    trial.goes_on_to_the_end();
    assert_eq!(trial.core.sign_in_state(), signed_in());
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
fn the_first_sign_in_brings_an_instance_of_the_latest_release() {
    let mut trial = Trial::new();
    trial.server.serve(
        "/versions",
        [Answer::status(200).body(
            r#"{"latest":{"release":"26.4.1"},"versions":[{"id":"26.4.1","type":"release","url":"https://piston-meta.mojang.com/26.4.1.json","sha1":"2e78","releaseTime":"2026-12-17T14:42:22+00:00"}]}"#,
        )],
    );

    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
    trial.signs_in();

    let is_made = |event| matches!(event, Event::FirstInstance);
    while !is_made(trial.events.recv_timeout(SOON).expect("it is made")) {}
    let found = trial.core.instances().unwrap();
    assert_eq!(found.all[0].name, "Minecraft 26.4.1");
}

#[test]
fn nothing_of_the_sign_in_is_in_the_log_or_in_a_file() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    let page = trial.page();
    page.comes_back_with_a_code();
    trial.signs_in();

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

    trial.signs_in();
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
    trial.goes_on_to_the_end();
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
    assert_eq!(lock(&trial.core.auth.now).session, None);
}

#[test]
fn a_second_press_does_not_open_a_second_page() {
    let mut trial = Trial::new();
    trial.gives_tokens();

    trial.core.start_sign_in().unwrap();
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
    trial.signs_in();
    trial.core.start_sign_in().unwrap();

    assert!(trial.opened.try_recv().is_err());
    assert_eq!(trial.core.sign_in_state(), signed_in());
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
    trial.signs_in();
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
    trial.signs_in();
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
    let given_up = trial.core.auth.attempt(trial.core.net().unwrap(), 0);

    // Its answer came at the very moment it was given up.
    given_up.goes_on("Microsoft", SignIn::AskingXbox);
    let session = Session {
        refresh: Secret::new("secret-refresh"),
        minecraft: Some(Minecraft {
            token: Secret::new("secret-minecraft"),
            until: SystemTime::now(),
        }),
        account: Account {
            id: PLAYER_ID.into(),
            name: "PixelMarten".into(),
            face: None,
            signed_out: false,
        },
        not_kept: None,
        not_renewed: None,
    };
    given_up.end(Ok(session));

    assert_eq!(trial.core.sign_in_state(), SignIn::InBrowser);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    assert_eq!(lock(&trial.core.auth.now).session, None);
    trial.gives_tokens();
    page.comes_back_with_a_code();
    trial.signs_in();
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
            "has a problem",
            "status 503",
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
    trial.goes_on_to_the_end();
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
    trial.signs_in();

    let (code, asked) = (
        trial.server.requests_for("/devicecode"),
        trial.server.requests_for("/token"),
    );
    assert!(asked[0].at - code[0].at >= Duration::from_secs(1));
}

#[test]
fn a_microsoft_that_asks_for_quiet_gets_it_and_the_code_stays_good() {
    // Shorter than the quiet, and long enough for a busy computer to answer.
    let mut trial = Trial::with_silence(SOON, true, Duration::from_millis(1500));
    trial.gives_a_code(
        900,
        [
            Answer::status(429).header("Retry-After", "2"),
            Answer::status(200).body(GIVEN),
        ],
    );

    trial.core.start_sign_in_with_code().unwrap();
    while trial.next() != with_code() {}
    trial.goes_on_to_the_end();

    let asked = trial.server.requests_for("/token");
    assert_eq!(asked.len(), 2);
    assert!(asked[1].at - asked[0].at >= Duration::from_secs(2));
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
        // The player's own no is no failure.
        let at = (code != ErrorCode::Cancelled).then_some(Step::Microsoft);
        match trial.core.sign_in_state() {
            SignIn::SignedOut { failed, .. } => assert_eq!(failed, at, "{answer}"),
            other => panic!("the sign-in goes on: {other:?}"),
        }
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
    for (answer, detail) in [
        (
            Answer::status(400).body(r#"{"error":"unauthorized_client"}"#),
            "unauthorized_client",
        ),
        // A problem that says nothing about waiting can be one of the codes alone.
        (Answer::status(500), "status 500"),
    ] {
        let mut trial = Trial::new();
        trial.server.serve("/devicecode", [answer]);

        trial.core.start_sign_in_with_code().unwrap();

        assert_eq!(trial.next(), SignIn::GettingCode);
        let problem = trial.problem();
        assert!(problem.detail.contains(detail), "{problem}");
        assert!(problem.message.contains("in your browser"), "{problem}");
    }
}

/// The browser would end at the same service, so the player is not sent there.
#[test]
fn a_microsoft_too_busy_to_give_a_code_asks_the_player_to_wait() {
    for (answer, words) in [
        (Answer::status(429), "is busy"),
        (
            Answer::status(503).header("Retry-After", "120"),
            "asks to wait 2 minutes",
        ),
    ] {
        let mut trial = Trial::new();
        trial.server.serve("/devicecode", [answer]);

        trial.core.start_sign_in_with_code().unwrap();

        assert_eq!(trial.next(), SignIn::GettingCode);
        let problem = trial.problem();
        assert!(problem.message.contains(words), "{problem}");
        assert!(!problem.message.contains("browser"), "{problem}");
    }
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
    trial.goes_on_to_the_end();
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

// Xbox Live and Minecraft

/// Begins a sign-in and does what the player has to do in the browser.
fn in_the_browser(trial: &Trial) {
    trial.gives_tokens();
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
}

#[test]
fn the_steps_after_microsoft_are_asked_with_what_the_one_before_gave() {
    let mut trial = Trial::new();
    in_the_browser(&trial);
    trial.signs_in();

    let question = |path: &str| -> serde_json::Value {
        let asked = trial.server.requests_for(path);
        assert_eq!(asked.len(), 1, "{path}");
        serde_json::from_slice(&asked[0].body).unwrap()
    };

    assert_eq!(
        question("/xbox"),
        serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": "d=secret-access",
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        })
    );
    assert_eq!(
        question("/xsts"),
        serde_json::json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": ["secret-user"] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        })
    );
    assert_eq!(
        question("/minecraft"),
        serde_json::json!({ "identityToken": "XBL3.0 x=4711;secret-xsts" })
    );
    for path in ["/licence", "/profile"] {
        let asked = trial.server.requests_for(path);
        assert_eq!(asked.len(), 1, "{path}");
        assert_eq!(asked[0].method, "GET");
        assert_eq!(
            asked[0].header("authorization"),
            Some("Bearer secret-minecraft")
        );
    }
    let licence = &trial.server.requests_for("/licence")[0].path;
    assert!(licence.starts_with("/licence?requestId="), "{licence}");
    // The picture is for everybody, so its server learns nothing of the player.
    let texture = &trial.server.requests_for("/texture/1a4af718")[0];
    assert_eq!(texture.header("authorization"), None);
    for done in ["Microsoft", "Xbox Live", "Minecraft", "the profile"] {
        let line = format!("Sign-in: {done} is done");
        assert!(trial.log.contains(&line), "{line}: {:?}", trial.log);
    }
    assert!(!trial.log.iter().any(|line| line.contains("secret")));
}

/// Signs in while the service at `path` gives this answer. The problem, and the step it is at.
fn fails(path: &str, answer: Answer) -> (Error, Option<Step>) {
    let mut trial = Trial::new();
    trial.server.serve(path, [answer]);
    in_the_browser(&trial);
    loop {
        if let SignIn::SignedOut { problem, failed } = trial.next() {
            let problem = problem.expect("the sign-in says why it ended");
            for text in [&problem.to_string(), &trial.log.join("\n")] {
                assert!(!text.contains("secret"), "{text}");
            }
            assert_eq!(lock(&trial.core.auth.now).session, None);
            return (problem, failed);
        }
    }
}

#[test]
fn each_reason_of_xbox_live_has_its_message() {
    for (number, message) in [
        (2_148_916_227_u64, "has banned this account"),
        (2_148_916_233, "has no Xbox profile yet"),
        (2_148_916_235, "not available in the country or region"),
        (2_148_916_236, "is an adult"),
        (2_148_916_237, "is an adult"),
        (2_148_916_238, "belongs to a child"),
        (2_148_916_262, "Xbox Live could not finish the sign-in"),
    ] {
        let answer = Answer::status(401).body(format!(
            r#"{{"Identity":"0","XErr":{number},"Message":"secret","Redirect":"https://start.ui.xboxlive.com/secret"}}"#
        ));

        let (problem, failed) = fails("/xsts", answer);

        // Of a number that nobody knows, the launcher cannot say that the account is the reason.
        let code = if number == 2_148_916_262 {
            ErrorCode::SignIn
        } else {
            ErrorCode::Account
        };
        assert_eq!(problem.code, code, "{number}");
        assert!(problem.message.contains(message), "{number}: {problem}");
        assert!(problem.detail.contains(&number.to_string()), "{problem}");
        assert_eq!(failed, Some(Step::Xbox));
    }
}

#[test]
fn an_answer_that_is_of_no_use_ends_the_sign_in_at_its_step() {
    let xbox = |token: &str, player: &str| {
        format!(r#"{{"Token":"{token}","DisplayClaims":{{"xui":[{{"uhs":"{player}"}}]}}}}"#)
    };
    let ask_xbox = "Xbox Live could not finish the sign-in";
    let ask_minecraft = "Minecraft could not finish the sign-in";
    for (path, status, body, message, step) in [
        ("/xbox", 400, String::new(), ask_xbox, Step::Xbox),
        ("/xbox", 401, "secret".into(), ask_xbox, Step::Xbox),
        ("/xbox", 200, "<secret>".into(), ask_xbox, Step::Xbox),
        ("/xsts", 200, xbox("", "1"), ask_xbox, Step::Xbox),
        ("/xsts", 200, xbox("secret", ""), ask_xbox, Step::Xbox),
        // It would end the name of the player where the token begins.
        ("/xsts", 200, xbox("secret", "1;2"), ask_xbox, Step::Xbox),
        (
            "/xsts",
            200,
            r#"{"Token":"secret","DisplayClaims":{"xui":[]}}"#.into(),
            ask_xbox,
            Step::Xbox,
        ),
        (
            "/minecraft",
            401,
            "secret".into(),
            ask_minecraft,
            Step::Licence,
        ),
        (
            "/minecraft",
            403,
            r#"{"errorMessage":"Forbidden secret"}"#.into(),
            ask_minecraft,
            Step::Licence,
        ),
        (
            "/minecraft",
            403,
            r#"{"path":"/x","errorMessage":"Invalid app registration, see https://aka.ms/AppRegInfo"}"#
                .into(),
            "Mojang has not approved MC Launcher",
            Step::Licence,
        ),
        (
            "/minecraft",
            200,
            r#"{"access_token":"","expires_in":86400}"#.into(),
            ask_minecraft,
            Step::Licence,
        ),
        (
            "/minecraft",
            200,
            format!(
                r#"{{"access_token":"secret","expires_in":{}}}"#,
                u64::MAX
            ),
            ask_minecraft,
            Step::Licence,
        ),
        // The token is refused, which says nothing about the licence.
        (
            "/licence",
            401,
            "secret".into(),
            "Sign in again. Your licence was not checked.",
            Step::Licence,
        ),
        (
            "/licence",
            200,
            r#"{"signature":"secret"}"#.into(),
            "Sign in again. Your licence was not checked.",
            Step::Licence,
        ),
        ("/profile", 401, "secret".into(), ask_minecraft, Step::Profile),
        ("/profile", 200, "secret".into(), ask_minecraft, Step::Profile),
        (
            "/profile",
            200,
            r#"{"id":"secret","name":"PixelMarten"}"#.into(),
            ask_minecraft,
            Step::Profile,
        ),
        (
            "/profile",
            200,
            format!(r#"{{"id":"{PLAYER_ID}","name":"a secret\nline"}}"#),
            ask_minecraft,
            Step::Profile,
        ),
        (
            "/profile",
            200,
            format!(r#"{{"id":"{PLAYER_ID}","name":""}}"#),
            ask_minecraft,
            Step::Profile,
        ),
    ] {
        let said = format!("{path} {status} {body}");

        let (problem, failed) = fails(path, Answer::status(status).body(body));

        assert_eq!(problem.code, ErrorCode::SignIn, "{said}");
        assert!(problem.message.contains(message), "{said}: {problem}");
        assert_eq!(failed, Some(step), "{said}");
    }
}

#[test]
fn one_of_the_two_names_of_the_game_is_a_licence() {
    for name in ["product_minecraft", "game_minecraft"] {
        let mut trial = Trial::new();
        let items = format!(r#"{{"items":[{{"x":1}},7,{{"name":"{name}"}}]}}"#);
        trial
            .server
            .serve("/licence", [Answer::status(200).body(items)]);
        in_the_browser(&trial);

        assert_eq!(trial.signs_in().name, "PixelMarten", "{name}");
    }
}

#[test]
fn an_account_without_the_game_is_told_so_and_gets_no_session() {
    for items in [
        "",
        r#"{"name":"product_minecraft_bedrock"},{"name":"game_minecraft_bedrock"}"#,
        r#"{"name":"product_dungeons"}"#,
    ] {
        let body = format!(r#"{{"items":[{items}],"signature":"secret"}}"#);

        let (problem, failed) = fails("/licence", Answer::status(200).body(body));

        assert_eq!(problem.code, ErrorCode::Account);
        assert_eq!(
            problem.message,
            "This Microsoft account does not own Minecraft: Java Edition, so it cannot play. Sign in with \
             the account that owns it, or get the game on minecraft.net."
        );
        assert_eq!(failed, Some(Step::Licence));
    }
}

#[test]
fn an_account_without_a_profile_is_told_where_to_create_it() {
    let answer = Answer::status(404).body(r#"{"path":"/minecraft/profile","error":"NOT_FOUND"}"#);

    let (problem, failed) = fails("/profile", answer);

    assert_eq!(problem.code, ErrorCode::Account);
    assert!(
        problem.message.contains("owns Minecraft: Java Edition")
            && problem.message.contains("Create it on minecraft.net"),
        "{problem}"
    );
    assert_eq!(failed, Some(Step::Profile));
}

#[test]
fn a_player_whose_skin_does_not_come_is_signed_in_all_the_same() {
    let named = |last: &str| {
        profile(&format!(
            r#"[{{"state":"ACTIVE","url":"http://textures.minecraft.net/texture/{last}"}}]"#
        ))
    };
    let usual = || profile(SKINS);
    let fine = || Answer::status(200).body(skin());
    let cases = [
        // Without a skin of their own there is nothing to say.
        (profile("[]"), fine(), None),
        (
            profile(r#"[{"state":"INACTIVE","url":"http://a/1a4af718"},{"state":"ACTIVE"}]"#),
            fine(),
            None,
        ),
        (named(""), fine(), Some("its name is none")),
        (named("1a4af718?x=y"), fine(), Some("its name is none")),
        (named(&"a".repeat(65)), fine(), Some("its name is none")),
        (usual(), Answer::status(404), Some("status 404")),
        (usual(), Answer::status(200).body("<html>"), Some("")),
        (
            usual(),
            Answer::status(200).body(broken_skin()),
            Some("cannot be read"),
        ),
        (usual(), fine().cut_after(9), Some("/texture/<skin>")),
    ];
    // A short wait only where the time is what the case is about: a busy computer takes longer than that.
    let too_slow = (
        usual(),
        fine().stall_after(9),
        Some("did not come in 500ms"),
    );
    let cases = cases
        .map(|case| (None, case))
        .into_iter()
        .chain([(Some(Duration::from_millis(500)), too_slow)]);
    for (patience, (profile, texture, reason)) in cases {
        let mut trial = Trial::new();
        if let Some(patience) = patience {
            Arc::get_mut(&mut trial.core.auth)
                .unwrap()
                .services
                .patience_for_skin = patience;
        }
        trial.server.serve("/profile", [profile]);
        trial.server.serve("/texture/1a4af718", [texture]);
        in_the_browser(&trial);

        let player = trial.signs_in();

        assert_eq!(player.name, "PixelMarten");
        assert_eq!(player.face, None);
        let said = trial
            .log
            .iter()
            .find_map(|line| line.strip_prefix("Sign-in: the skin is not shown: "));
        assert_eq!(said.is_some(), reason.is_some(), "{said:?}");
        assert!(
            said.unwrap_or_default()
                .contains(reason.unwrap_or_default()),
            "{said:?}"
        );
        // Whoever knows the name of the picture can look at it, and may know the player by it.
        assert!(
            !trial.log.join("\n").contains("1a4af718"),
            "{:?}",
            trial.log
        );
    }
}

#[test]
fn an_old_name_with_other_signs_is_a_name() {
    for name in ["Old Name", "Zoë", "_", &"é".repeat(40)] {
        let mut trial = Trial::new();
        let answer = Answer::status(200).body(format!(r#"{{"id":"{PLAYER_ID}","name":"{name}"}}"#));
        trial.server.serve("/profile", [answer]);
        in_the_browser(&trial);

        assert_eq!(trial.signs_in().name, name);
    }
}

#[test]
fn a_name_or_an_id_that_is_none_ends_the_sign_in() {
    let long = "é".repeat(41);
    let short = &PLAYER_ID[1..];
    for (id, name) in [
        (PLAYER_ID, long.as_str()),
        // Nothing to see, and a name that turns the direction of what is written.
        (PLAYER_ID, "  "),
        (PLAYER_ID, "\u{200b}"),
        (PLAYER_ID, "\u{202e}neT"),
        (short, "PixelMarten"),
    ] {
        let answer = format!(r#"{{"id":"{id}","name":"{name}"}}"#);
        let (problem, failed) = fails("/profile", Answer::status(200).body(answer));

        assert_eq!(problem.code, ErrorCode::SignIn, "{id} {name:?}");
        assert_eq!(failed, Some(Step::Profile), "{id} {name:?}");
    }
}

#[test]
fn a_mistake_in_the_launcher_ends_the_sign_in_and_the_next_one_works() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    // Nobody hears any more what is opened, and the browser of the tests panics.
    trial.opened = channel().1;
    trial.core.start_sign_in().unwrap();

    assert_eq!(trial.next(), SignIn::InBrowser);
    let problem = trial.problem();

    assert_eq!(problem.code, ErrorCode::Internal);
    assert_eq!(
        problem.message,
        "Something went wrong inside MC Launcher. Try again."
    );
    // The words of the panic can hold a piece of a token, so they are nowhere.
    assert_eq!(problem.detail, "work on a thread of its own panicked");
    assert!(!trial.log.iter().any(|line| line.contains("SendError")));
    trial.gives_a_code(900, [Answer::status(200).body(GIVEN)]);
    trial.core.start_sign_in_with_code().unwrap();
    assert_eq!(trial.signs_in().name, "PixelMarten");
}

#[test]
fn a_service_that_is_busy_or_broken_ends_the_sign_in_at_its_step() {
    for (path, step) in [
        ("/token", Step::Microsoft),
        ("/xbox", Step::Xbox),
        ("/xsts", Step::Xbox),
        ("/minecraft", Step::Licence),
        ("/licence", Step::Licence),
        ("/profile", Step::Profile),
    ] {
        for (status, trouble) in [(429, "is busy"), (500, "has a problem")] {
            let mut trial = Trial::new();
            trial.gives_tokens();
            trial.server.serve(path, [Answer::status(status)]);
            trial.core.start_sign_in().unwrap();
            trial.page().comes_back_with_a_code();

            let ended = loop {
                match trial.next() {
                    SignIn::SignedOut { problem, failed } => break (problem.unwrap(), failed),
                    SignIn::SignedIn { .. } => panic!("{path} {status} is no reason to stop"),
                    _ => {}
                }
            };

            assert_eq!(ended.0.code, ErrorCode::Network);
            assert!(ended.0.message.contains(trouble), "{path}: {}", ended.0);
            // Nobody is to read there that they do not own the game.
            assert_eq!(
                ended.0.message.ends_with("Your licence was not checked."),
                step == Step::Licence,
                "{path}: {}",
                ended.0
            );
            assert_eq!(ended.1, Some(step));
        }
    }
}

#[test]
fn cancel_while_xbox_live_is_asked_ends_the_sign_in() {
    let mut trial = Trial::new();
    trial
        .server
        .serve("/xbox", [Answer::status(200).stall_after(0).body("x")]);
    in_the_browser(&trial);
    while trial.next() != SignIn::AskingXbox {}
    // Neither way begins a second sign-in meanwhile.
    trial.core.start_sign_in().unwrap();
    trial.core.start_sign_in_with_code().unwrap();
    assert_eq!(trial.core.sign_in_state(), SignIn::AskingXbox);

    trial.core.cancel_sign_in();

    match trial.next() {
        SignIn::SignedOut { problem, failed } => {
            assert_eq!(problem.unwrap().code, ErrorCode::Cancelled);
            // The player stopped it, so no step failed.
            assert_eq!(failed, None);
        }
        other => panic!("the sign-in goes on: {other:?}"),
    }
}

/// What the player sees after the launcher was closed and started again.
fn after_a_restart(trial: Trial) -> (SignIn, Trial) {
    let mut trial = trial;
    let outside = Outside {
        credentials: Arc::clone(&trial.credentials) as Arc<dyn CredentialStore>,
        ..Outside::default()
    };
    // The folder is free once the core before is gone.
    let elsewhere = tempfile::tempdir().unwrap();
    let stand_in = Core::new(DataFolder::open(elsewhere.path()).unwrap(), |_| {});
    drop(std::mem::replace(&mut trial.core, stand_in));
    let data = DataFolder::open(trial.folder.path()).unwrap();
    trial.core = Core::with_outside(data, outside, |_| {});
    (trial.core.sign_in_state(), trial)
}

impl Trial {
    /// The launcher was closed and started again, with the same services.
    fn starts_again(mut self) -> Self {
        // The folder is free once the core before is gone.
        let elsewhere = tempfile::tempdir().unwrap();
        self.core = Core::new(DataFolder::open(elsewhere.path()).unwrap(), |_| {});
        let (send, events) = channel();
        let outside = outside(&self.server, &self.credentials, |_| Ok(()));
        let data = DataFolder::open(self.folder.path()).unwrap();
        self.core = Core::with_outside(data, outside, move |event| {
            let _ = send.send(event);
        });
        self.events = events;
        self
    }
}

/// A player who is signed in, from the first press on.
fn a_signed_in_player() -> Trial {
    let mut trial = Trial::new();
    trial.gives_tokens();
    in_the_browser(&trial);
    trial.signs_in();
    trial
}

const NOBODY: SignIn = SignIn::SignedOut {
    problem: None,
    failed: None,
};

impl Trial {
    fn kept_token(&self, id: &str) -> Option<String> {
        self.credentials.entries.get(id).unwrap()
    }

    fn accounts(&self) -> std::path::PathBuf {
        self.folder.path().join("accounts.json")
    }
}

#[test]
fn a_sign_in_survives_a_restart_with_its_token_in_the_credential_store_only() {
    let trial = a_signed_in_player();

    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh")
    );
    let file = std::fs::read_to_string(trial.accounts()).unwrap();
    assert!(
        file.contains(PLAYER_ID) && file.contains("PixelMarten"),
        "{file}"
    );
    let (state, trial) = after_a_restart(trial);
    assert_eq!(state, signed_in());
    // Whoever is signed in is not asked again.
    trial.core.start_sign_in().unwrap();
    assert_eq!(trial.core.sign_in_state(), signed_in());
}

/// Every file of the data folder goes through the filter that knows the shapes of tokens and their
/// names. It would take something out of a file that holds one.
#[test]
fn nothing_in_the_data_folder_has_the_shape_of_a_token() {
    // Drawn by lot in the shapes of the real ones: a JWT, and a refresh token of a personal account.
    let jwt = "eyJhbGciOiJSUzI1NiJ9.eyJ4dWlkIjoiMjUzNTQwNjIifQ.c2lnbmF0dXJlLW9mLW5vYm9keQ";
    let refresh =
        "M.C509_BAY.0.U.-CkX2vQ9sTz4LrWb7Yp3HnEa6UdGf8JmRc5KtVx1NoPi0AeSg2DhBqZuMw4yFjLl9";
    let filter = crate::filter::Filter::of_this_user();
    for token in [jwt, refresh] {
        assert!(!filter.clean(token).contains(token), "{token}");
    }
    let mut trial = Trial::new();
    trial.server.serve(
        "/token",
        [Answer::status(200).body(format!(
            r#"{{"expires_in":3600,"access_token":"{jwt}","refresh_token":"{refresh}"}}"#
        ))],
    );
    trial.server.serve(
        "/minecraft",
        [Answer::status(200).body(format!(r#"{{"access_token":"{jwt}","expires_in":86400}}"#))],
    );
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
    trial.signs_in();
    assert_eq!(trial.kept_token(PLAYER_ID).as_deref(), Some(refresh));

    let mut folders = vec![trial.folder.path().to_owned()];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            if path.is_dir() {
                folders.push(path);
            } else if name != "launcher.lock" {
                // Nobody else can read the locked one, and it is empty.
                let text = std::fs::read_to_string(&path).unwrap();
                assert_eq!(filter.clean(&text), text, "{name}");
                assert!(!text.contains(refresh) && !text.contains(jwt), "{name}");
                files.push(name);
            }
        }
    }
    assert!(files.contains(&"accounts.json".into()), "{files:?}");
    assert!(files.contains(&"launcher.log".into()), "{files:?}");
}

#[test]
fn sign_out_deletes_what_was_kept_also_after_a_restart() {
    let mut trial = a_signed_in_player();
    trial.core.sign_out().unwrap();

    assert_eq!(trial.next(), NOBODY);
    assert_eq!(trial.core.sign_in_state(), NOBODY);
    assert_eq!(lock(&trial.core.auth.now).session, None);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    let file = std::fs::read_to_string(trial.accounts()).unwrap();
    assert!(
        !file.contains(PLAYER_ID) && !file.contains("PixelMarten"),
        "{file}"
    );
    let (state, _trial) = after_a_restart(trial);
    assert_eq!(state, NOBODY);

    let (_, trial) = after_a_restart(a_signed_in_player());
    trial.core.sign_out().unwrap();
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    // Nobody is left to sign out.
    trial.core.sign_out().unwrap();
}

#[test]
fn a_token_that_cannot_be_deleted_leaves_the_player_signed_in() {
    let trial = a_signed_in_player();
    trial.credentials.breaks();

    let problem = trial.core.sign_out().unwrap_err();

    assert_eq!(problem.code, ErrorCode::Storage);
    assert_eq!(
        problem.message.to_string(),
        "Windows did not delete your sign-in, so you are still signed in. Try again."
    );
    assert_eq!(trial.core.sign_in_state(), signed_in());
    trial.credentials.is_repaired();
    trial.core.sign_out().unwrap();
    assert_eq!(trial.kept_token(PLAYER_ID), None);
}

#[test]
fn a_sign_in_that_cannot_be_kept_works_until_the_launcher_ends_and_says_so() {
    let ends_with = |trial: &mut Trial| loop {
        match trial.next() {
            SignIn::SignedIn { problem, .. } => {
                return problem.expect("there is a problem").message.to_string();
            }
            SignIn::SignedOut { problem, .. } => panic!("it ends: {problem:?}"),
            _ => {}
        }
    };

    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.credentials.breaks();
    in_the_browser(&trial);
    assert_eq!(
        ends_with(&mut trial),
        "Windows did not keep your sign-in. You are signed in until you close MC Launcher."
    );
    assert!(lock(&trial.core.auth.now).session.is_some());
    trial.credentials.is_repaired();
    assert_eq!(after_a_restart(trial).0, NOBODY);

    // The file cannot be written, so the token goes as well: nothing would point at it.
    let mut trial = Trial::new();
    trial.gives_tokens();
    std::fs::create_dir(trial.folder.path().join("accounts.json.tmp")).unwrap();
    in_the_browser(&trial);
    let message = ends_with(&mut trial);
    assert!(message.contains("accounts.json"), "{message}");
    assert!(
        message.ends_with("You are signed in until you close MC Launcher."),
        "{message}"
    );
    assert_eq!(trial.kept_token(PLAYER_ID), None);
}

#[test]
fn a_file_of_a_newer_launcher_is_left_alone() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    let newer = r#"{"schema": 99, "accounts": "elsewhere"}"#;
    std::fs::write(trial.accounts(), newer).unwrap();

    in_the_browser(&trial);
    trial.signs_in();

    assert_eq!(std::fs::read_to_string(trial.accounts()).unwrap(), newer);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
}

#[test]
fn without_its_token_an_account_is_not_signed_in() {
    let trial = a_signed_in_player();
    trial.credentials.entries.delete(PLAYER_ID).unwrap();

    assert_eq!(after_a_restart(trial).0, NOBODY);
}

#[test]
fn a_store_or_a_file_that_cannot_be_read_asks_the_player_to_sign_in_again() {
    let message = |state: SignIn| match state {
        SignIn::SignedOut {
            problem: Some(problem),
            failed: None,
        } => problem.message.to_string(),
        other => panic!("{other:?}"),
    };

    let trial = a_signed_in_player();
    trial.credentials.breaks();
    let (state, trial) = after_a_restart(trial);
    assert_eq!(
        message(state),
        "Windows did not give MC Launcher your sign-in. Sign in again."
    );
    // It was only out of order for a while.
    trial.credentials.is_repaired();
    let (state, trial) = after_a_restart(trial);
    assert_eq!(state, signed_in());

    std::fs::write(trial.accounts(), "{").unwrap();
    let (state, trial) = after_a_restart(trial);
    assert_eq!(
        message(state),
        "The file accounts.json is damaged. Sign in again."
    );

    // An ID is part of the name of an entry, so only one that is an ID gets there.
    let foreign = r#"{"schema":1,"accounts":[{"id":"another program","name":"x"}]}"#;
    std::fs::write(trial.accounts(), foreign).unwrap();
    trial
        .credentials
        .set("another program", "password")
        .unwrap();
    let (state, _trial) = after_a_restart(trial);
    assert_eq!(
        message(state),
        "The file accounts.json is damaged. Sign in again."
    );
}

#[test]
fn colours_that_are_none_leave_the_plain_silhouette() {
    let trial = a_signed_in_player();
    let file = std::fs::read_to_string(trial.accounts()).unwrap();
    let changed = file.replacen("#777777", "url(x)", 1);
    assert_ne!(changed, file);
    std::fs::write(trial.accounts(), changed).unwrap();

    match after_a_restart(trial).0 {
        SignIn::SignedIn {
            player,
            problem: None,
        } => assert_eq!(player.face, None),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_sign_in_takes_the_place_of_what_was_kept_before() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    let other = "0".repeat(32);
    let before = format!(r#"{{"schema":1,"accounts":[{{"id":"{other}","name":"Old"}}]}}"#);
    std::fs::write(trial.accounts(), before).unwrap();
    trial.credentials.set(&other, "old").unwrap();

    in_the_browser(&trial);
    trial.signs_in();

    assert_eq!(trial.kept_token(&other), None);
    assert!(trial.kept_token(PLAYER_ID).is_some());
    let file = std::fs::read_to_string(trial.accounts()).unwrap();
    assert!(!file.contains(&other), "{file}");

    trial.core.sign_out().unwrap();
    assert_eq!(trial.next(), NOBODY);
}

/// The file does not say any more who is signed in, but the ID in it still leads to the token.
#[test]
fn a_damaged_file_leaves_no_token_and_no_name_behind() {
    let other = "0".repeat(32);
    let damaged = [
        // Cut off, and with a name of another kind than it should have.
        format!(r#"{{"schema":1,"accounts":[{{"id":"{other}","name":"Ol"#),
        format!(r#"{{"schema":1,"accounts":[{{"id":"{other}","name":7}}]}}"#),
    ];
    for file in damaged {
        let mut trial = Trial::new();
        std::fs::write(trial.accounts(), file).unwrap();
        trial.credentials.set(&other, "old").unwrap();

        in_the_browser(&trial);
        trial.signs_in();

        assert_eq!(trial.kept_token(&other), None);
        assert!(trial.kept_token(PLAYER_ID).is_some());
        for file in std::fs::read_dir(trial.folder.path()).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            assert!(
                name == "accounts.json" || !name.starts_with("accounts"),
                "{name}"
            );
        }
        assert_eq!(after_a_restart(trial).0, signed_in());
    }
}

/// The player closes the launcher without signing out. They were told that they are signed in until then.
#[test]
fn a_sign_in_that_was_not_kept_brings_back_no_token_from_before() {
    for from_before in [PLAYER_ID.to_owned(), "0".repeat(32)] {
        let mut trial = Trial::new();
        let kept = format!(r#"{{"schema":1,"accounts":[{{"id":"{from_before}","name":"x"}}]}}"#);
        std::fs::write(trial.accounts(), kept).unwrap();
        trial.credentials.set(&from_before, "from before").unwrap();
        trial.credentials.breaks();
        in_the_browser(&trial);
        trial.signs_in();

        trial.credentials.is_repaired();
        let (state, trial) = after_a_restart(trial);

        assert_eq!(state, NOBODY, "{from_before}");
        assert_eq!(trial.kept_token(&from_before), None);
    }
}

/// The store works, but the file cannot be changed.
#[test]
fn without_a_file_to_write_no_token_from_before_stays() {
    for from_before in [PLAYER_ID.to_owned(), "0".repeat(32)] {
        let mut trial = Trial::new();
        let kept = format!(r#"{{"schema":1,"accounts":[{{"id":"{from_before}","name":"x"}}]}}"#);
        std::fs::write(trial.accounts(), kept).unwrap();
        trial.credentials.set(&from_before, "from before").unwrap();
        std::fs::create_dir(trial.folder.path().join("accounts.json.tmp")).unwrap();
        in_the_browser(&trial);
        trial.signs_in();

        assert_eq!(trial.kept_token(&from_before), None);
        assert_eq!(trial.kept_token(PLAYER_ID), None);
        assert_eq!(after_a_restart(trial).0, NOBODY);
    }
}

/// Whoever changed the file by hand does not get to have another entry deleted.
#[test]
fn a_mark_with_an_id_that_is_none_deletes_nothing() {
    let trial = Trial::new();
    let foreign =
        r#"{"schema":1,"accounts":[{"id":"another program","name":"","signedOut":true}]}"#;
    std::fs::write(trial.accounts(), foreign).unwrap();
    trial
        .credentials
        .set("another program", "password")
        .unwrap();

    let (state, trial) = after_a_restart(trial);

    assert_eq!(state, NOBODY);
    assert!(trial.kept_token("another program").is_some());
}

#[test]
fn a_token_that_cannot_be_written_leaves_nothing_to_find() {
    let mut trial = Trial::new();
    trial.credentials.refuses_new_ones();
    in_the_browser(&trial);
    trial.signs_in();

    // It got there in part all the same.
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    let file = std::fs::read_to_string(trial.accounts()).unwrap();
    assert!(!file.contains(PLAYER_ID), "{file}");
}

/// The store is out of order from the start of the launcher until the player has signed out. It has a
/// token from an earlier sign-in, or none.
#[test]
fn a_player_whose_sign_in_was_not_kept_can_sign_out_and_stays_so() {
    for from_before in [true, false] {
        let mut trial = Trial::new();
        if from_before {
            let kept = format!(
                r#"{{"schema":1,"accounts":[{{"id":"{PLAYER_ID}","name":"PixelMarten"}}]}}"#
            );
            std::fs::write(trial.accounts(), kept).unwrap();
            trial.credentials.set(PLAYER_ID, "from before").unwrap();
        }
        trial.credentials.breaks();
        in_the_browser(&trial);
        trial.signs_in();

        trial.core.sign_out().unwrap();

        assert_eq!(trial.core.sign_in_state(), NOBODY);
        let file = std::fs::read_to_string(trial.accounts()).unwrap();
        assert!(
            file.contains(PLAYER_ID) && !file.contains("PixelMarten"),
            "{file}"
        );
        // Still out of order at the next start, and no reason to bother anybody.
        let (state, trial) = after_a_restart(trial);
        assert_eq!(state, NOBODY);
        trial.credentials.is_repaired();
        let (state, trial) = after_a_restart(trial);
        assert_eq!(state, NOBODY);
        assert_eq!(trial.kept_token(PLAYER_ID), None);
        let file = std::fs::read_to_string(trial.accounts()).unwrap();
        assert!(!file.contains(PLAYER_ID), "{file}");
    }
}

/// The other player was signed in before, and the token of neither can be deleted for now.
#[test]
fn a_sign_out_does_not_bring_back_the_player_from_before() {
    for signs_out in [true, false] {
        let mut trial = Trial::new();
        let other = "0".repeat(32);
        let kept = format!(r#"{{"schema":1,"accounts":[{{"id":"{other}","name":"Older"}}]}}"#);
        std::fs::write(trial.accounts(), kept).unwrap();
        trial.credentials.set(&other, "from before").unwrap();
        trial.credentials.breaks();
        in_the_browser(&trial);
        trial.signs_in();
        if signs_out {
            trial.core.sign_out().unwrap();
        }

        trial.credentials.is_repaired();
        let (state, trial) = after_a_restart(trial);

        assert_eq!(state, NOBODY);
        assert_eq!(trial.kept_token(&other), None);
        let file = std::fs::read_to_string(trial.accounts()).unwrap();
        assert!(!file.contains(&other) && !file.contains("Older"), "{file}");
    }
}

#[test]
fn an_account_that_signed_out_can_sign_in_again_before_its_token_is_gone() {
    let mut trial = Trial::new();
    let marked =
        format!(r#"{{"schema":1,"accounts":[{{"id":"{PLAYER_ID}","name":"","signedOut":true}}]}}"#);
    std::fs::write(trial.accounts(), marked).unwrap();
    trial.credentials.set(PLAYER_ID, "from before").unwrap();

    in_the_browser(&trial);
    trial.signs_in();

    assert_eq!(after_a_restart(trial).0, signed_in());
}

#[test]
fn a_sign_out_that_can_neither_delete_nor_mark_leaves_the_player_signed_in() {
    let mut trial = Trial::new();
    trial.credentials.breaks();
    in_the_browser(&trial);
    trial.signs_in();
    std::fs::create_dir(trial.folder.path().join("accounts.json.tmp")).unwrap();

    let problem = trial.core.sign_out().unwrap_err();

    assert_eq!(problem.code, ErrorCode::Storage);
    assert!(matches!(
        trial.core.sign_in_state(),
        SignIn::SignedIn { .. }
    ));
}

#[test]
fn a_name_that_stays_in_the_file_does_not_stop_the_sign_out() {
    let trial = a_signed_in_player();
    std::fs::create_dir(trial.folder.path().join("accounts.json.tmp")).unwrap();

    trial.core.sign_out().unwrap();

    assert_eq!(trial.core.sign_in_state(), NOBODY);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    assert_eq!(after_a_restart(trial).0, NOBODY);
}

mod renewal;
