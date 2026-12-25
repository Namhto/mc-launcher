//! Microsoft sign-in, first part: the player signs in on Microsoft's own page in their browser, and the
//! launcher gets the tokens that the next steps need (Xbox Live and Minecraft, story E3-3).
//!
//! It is the authorization code flow with PKCE for a public client. The launcher opens a port on this
//! computer (`doorway.rs`), sends the browser to Microsoft, and waits there for the code. The code is
//! worth nothing without the verifier, which never leaves the launcher except to Microsoft.
//!
//! When the browser does not find the way back, the player types a short code on another device instead
//! (`code.rs`). Both ways end with the same tokens in the same place.

mod chain;
mod code;
mod doorway;
mod secret;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tokio::runtime::Runtime;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::Outlet;
use crate::browser::Browser;
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::net::{Net, address};
use crate::text::{fill, say};
use chain::Minecraft;
use code::Standing;
use doorway::{Arrival, Doorway, word};
use secret::Secret;

/// The Application (client) ID that identifies the launcher to Microsoft. It is set in
/// `.cargo/config.toml` and is not a secret. The launcher is a public client: there is no client
/// secret anywhere.
pub const MICROSOFT_CLIENT_ID: &str = env!(
    "MC_LAUNCHER_MICROSOFT_CLIENT_ID",
    "MC_LAUNCHER_MICROSOFT_CLIENT_ID is set in .cargo/config.toml: run cargo inside the repository"
);
const _: () = assert!(
    is_a_client_id(MICROSOFT_CLIENT_ID),
    "MC_LAUNCHER_MICROSOFT_CLIENT_ID is not a client ID: 8-4-4-4-12 hexadecimal digits"
);

/// What the launcher may do with the sign-in: ask Xbox Live, and renew it without the player.
const SCOPE: &str = "XboxLive.signin offline_access";

/// How often in a row Microsoft may give no answer about a code before the sign-in ends. One lost
/// connection does not cost the player the code, and the limit stands in for the longer and longer
/// pauses that the RFC proposes after an answer that did not come.
const MOST_UNKNOWN: usize = 5;

const fn is_a_client_id(id: &str) -> bool {
    let id = id.as_bytes();
    let mut at = 0;
    while at < id.len() {
        let fits = match at {
            8 | 13 | 18 | 23 => id[at] == b'-',
            _ => id[at].is_ascii_hexdigit(),
        };
        if !fits {
            return false;
        }
        at += 1;
    }
    id.len() == 36
}

/// The addresses of the sign-in, and how long it waits for the player.
#[derive(Debug, Clone)]
pub struct Services {
    /// The page the browser opens.
    pub authorize: String,
    /// Where the code is exchanged for the tokens.
    pub token: String,
    /// Where a code for another device comes from.
    pub code: String,
    /// Where Xbox Live takes Microsoft's token.
    pub xbox: String,
    /// Where Xbox Live's token becomes one for Minecraft.
    pub xsts: String,
    /// Where Minecraft's services take that one.
    pub minecraft: String,
    /// The shortest pause between two questions whether that code was used.
    pub least_pause: Duration,
    /// How much longer the pause gets each time Microsoft wants to be asked less often.
    pub ask_less_by: Duration,
    /// How long the player has in the browser, in whole minutes for the text that says so. It is long
    /// enough to set a new password on the way.
    pub patience: Duration,
}

impl Default for Services {
    /// Microsoft's, for personal accounts: the only ones that own Minecraft.
    fn default() -> Self {
        const TENANT: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
        Self {
            authorize: format!("{TENANT}/authorize"),
            token: format!("{TENANT}/token"),
            code: format!("{TENANT}/devicecode"),
            xbox: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            minecraft: "https://api.minecraftservices.com/authentication/login_with_xbox".into(),
            least_pause: Duration::from_secs(1),
            ask_less_by: Duration::from_secs(5),
            patience: Duration::from_secs(15 * 60),
        }
    }
}

/// How far the sign-in is, for the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SignIn {
    /// Nobody is signed in, and no sign-in is going on. `problem` says how the last one ended, and
    /// `failed` at which step, unless the player stopped it.
    SignedOut {
        problem: Option<Error>,
        failed: Option<Step>,
    },
    /// Microsoft's page is open in the browser.
    InBrowser,
    /// The player is done in the browser, and the launcher asks Microsoft for the rest.
    Finishing,
    /// Microsoft is asked for a code that the player can type on another device.
    GettingCode,
    /// The player types the code at the address, on whatever device they like.
    WithCode { code: String, address: String },
    /// Microsoft knows the player, and Xbox Live is asked.
    AskingXbox,
    /// Xbox Live knows the player, and Minecraft's services are asked.
    AskingMinecraft,
    /// The launcher has what starts the game.
    SignedIn,
}

impl SignIn {
    /// The step that is going on.
    fn step(&self) -> Option<Step> {
        match self {
            Self::SignedOut { .. } | Self::SignedIn => None,
            Self::InBrowser | Self::Finishing | Self::GettingCode | Self::WithCode { .. } => {
                Some(Step::Microsoft)
            }
            Self::AskingXbox => Some(Step::Xbox),
            Self::AskingMinecraft => Some(Step::Licence),
        }
    }
}

/// The steps of a sign-in as the screen lists them. The last one, profile and skin, comes with E3-4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Microsoft,
    Xbox,
    Licence,
}

/// How the player signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Browser,
    /// With a code on another device.
    Code,
}

/// What Microsoft gives for the code.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tokens {
    /// For Xbox Live, valid for about an hour.
    access: Secret,
    /// For new access tokens without the player.
    refresh: Secret,
}

/// What the launcher has while a player is signed in. It is in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Session {
    /// Microsoft's, for a new session without the player.
    #[allow(dead_code, reason = "story E3-5 keeps it in the credential store")]
    refresh: Secret,
    #[allow(dead_code, reason = "stories E3-4 and E6-1 use it")]
    minecraft: Minecraft,
}

struct Now {
    state: SignIn,
    /// Counts the sign-ins, so that one that was given up cannot change what came after it.
    number: u64,
    /// Ends the sign-in that is going on.
    stop: CancellationToken,
    /// The address of Microsoft's page for this sign-in, to open it again.
    page: Option<String>,
    #[allow(dead_code, reason = "stories E3-4 to E3-6 go on with it")]
    session: Option<Session>,
}

/// The sign-in of the player.
pub(crate) struct Auth {
    services: Services,
    browser: Arc<Browser>,
    out: Arc<Outlet>,
    now: Arc<Mutex<Now>>,
}

impl Auth {
    pub fn new(services: Services, browser: Arc<Browser>, out: Arc<Outlet>) -> Self {
        Self {
            services,
            browser,
            out,
            now: Arc::new(Mutex::new(Now {
                state: SignIn::SignedOut {
                    problem: None,
                    failed: None,
                },
                number: 0,
                stop: CancellationToken::new(),
                page: None,
                session: None,
            })),
        }
    }

    pub fn state(&self) -> SignIn {
        lock(&self.now).state.clone()
    }

    /// Begins a sign-in in the background. While one is going on, or when the player is signed in, this
    /// does nothing. Only a code may take the place of a browser that does not come back.
    pub fn start(&self, way: Way, net: &Net, runtime: &Runtime) {
        let (number, stop) = {
            let mut now = lock(&self.now);
            let may_begin = match now.state {
                SignIn::SignedOut { .. } => true,
                SignIn::InBrowser => way == Way::Code,
                _ => false,
            };
            if !may_begin {
                return;
            }
            now.stop.cancel();
            now.page = None;
            now.number += 1;
            now.stop = CancellationToken::new();
            let first = match way {
                Way::Browser => SignIn::InBrowser,
                Way::Code => SignIn::GettingCode,
            };
            self.out.show(&mut now, first);
            (now.number, now.stop.clone())
        };
        let attempt = Attempt {
            services: self.services.clone(),
            browser: Arc::clone(&self.browser),
            net: net.clone(),
            out: Arc::clone(&self.out),
            now: Arc::clone(&self.now),
            number,
        };
        runtime.spawn(async move {
            tokio::select! {
                biased;
                () = stop.cancelled() => {}
                ended = attempt.run(way) => attempt.end(ended),
            }
        });
    }

    /// Opens Microsoft's page once more, for a player who closed it. The sign-in stays the same.
    pub fn open_page_again(&self) -> Result<()> {
        let page = lock(&self.now).page.clone();
        // Without a page the browser is only just being opened, or the sign-in has gone on.
        page.map_or(Ok(()), |page| self.browser.open(&page))
    }

    /// Gives up the sign-in that is going on.
    pub fn cancel(&self) {
        let mut now = lock(&self.now);
        if matches!(now.state, SignIn::SignedOut { .. } | SignIn::SignedIn) {
            return;
        }
        now.stop.cancel();
        now.number += 1;
        now.page = None;
        self.out.log(LogLevel::Info, "Sign-in: cancelled".into());
        let problem = Some(Error::new(
            ErrorCode::Cancelled,
            say("sign-in.cancelled"),
            "cancelled by the player",
        ));
        let failed = None;
        self.out
            .show(&mut now, SignIn::SignedOut { problem, failed });
    }
}

fn lock(now: &Mutex<Now>) -> MutexGuard<'_, Now> {
    now.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Outlet {
    /// Sets the state and tells the UI, while the state is held, so that the events leave in the order
    /// of the changes.
    fn show(&self, now: &mut Now, state: SignIn) {
        now.state = state.clone();
        self.send(Event::SignIn(state));
    }
}

/// One sign-in, up to the tokens.
struct Attempt {
    services: Services,
    browser: Arc<Browser>,
    net: Net,
    out: Arc<Outlet>,
    now: Arc<Mutex<Now>>,
    number: u64,
}

impl Attempt {
    async fn run(&self, way: Way) -> Result<Session> {
        let tokens = match way {
            Way::Browser => self.by_browser().await?,
            Way::Code => self.by_code().await?,
        };
        self.goes_on("Microsoft", SignIn::AskingXbox);
        let pass = chain::xbox(&self.net, &self.services, &tokens.access).await?;
        self.goes_on("Xbox Live", SignIn::AskingMinecraft);
        let minecraft = chain::minecraft(&self.net, &self.services, &pass).await?;
        Ok(Session {
            refresh: tokens.refresh,
            minecraft,
        })
    }

    fn goes_on(&self, done: &str, next: SignIn) {
        self.out
            .log(LogLevel::Info, format!("Sign-in: {done} is done"));
        self.now_mine(|now| self.out.show(now, next));
    }

    async fn by_browser(&self) -> Result<Tokens> {
        let doorway = Doorway::open().await.map_err(|error| {
            Error::new(
                ErrorCode::Internal,
                say("sign-in.no-port"),
                format!("no port for the answer of the browser: {error}"),
            )
        })?;
        let back = doorway.address();
        let (state, verifier) = (Secret::by_lot(), Secret::by_lot());
        let page = self.page(&back, &state, &verifier);

        let (browser, opened) = (Arc::clone(&self.browser), page.clone());
        tokio::task::spawn_blocking(move || browser.open(&opened))
            .await
            .expect("opening the browser does not panic")?;
        self.now_mine(|now| now.page = Some(page));
        self.out
            .log(LogLevel::Info, "Sign-in: the browser was opened".into());

        let patience = self.services.patience;
        let arrival = timeout(patience, doorway.arrival(&state))
            .await
            .map_err(|_| too_late(patience))?;
        let code = match arrival {
            Arrival::Code(code) => code,
            Arrival::Refused(reason) if reason == "access_denied" => {
                return Err(refused_there(&reason));
            }
            Arrival::Refused(reason) => return Err(microsoft_problem(&reason)),
        };
        self.now_mine(|now| {
            now.page = None;
            self.out.show(now, SignIn::Finishing);
        });
        self.exchange(&code, &verifier, &back).await
    }

    /// The address of Microsoft's page for this sign-in.
    fn page(&self, back: &str, state: &Secret, verifier: &Secret) -> String {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.expose()));
        address::with_query(
            &self.services.authorize,
            &[
                ("client_id", MICROSOFT_CLIENT_ID),
                ("response_type", "code"),
                ("response_mode", "query"),
                ("redirect_uri", back),
                ("scope", SCOPE),
                ("state", state.expose()),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                // A browser that is signed in already still asks which account it should be.
                ("prompt", "select_account"),
            ],
        )
        .into()
    }

    async fn exchange(&self, code: &Secret, verifier: &Secret, back: &str) -> Result<Tokens> {
        let reply = self
            .net
            .post_form(
                &self.services.token,
                &[
                    ("client_id", MICROSOFT_CLIENT_ID),
                    ("grant_type", "authorization_code"),
                    ("code", code.expose()),
                    ("redirect_uri", back),
                    ("code_verifier", verifier.expose()),
                    ("scope", SCOPE),
                ],
            )
            .await?;
        if let Some(trouble) = reply.trouble() {
            return Err(trouble);
        }
        tokens(reply.status, &reply.body)
    }

    async fn by_code(&self) -> Result<Tokens> {
        let fields = [("client_id", MICROSOFT_CLIENT_ID), ("scope", SCOPE)];
        let reply = self.net.post_form(&self.services.code, &fields).await?;
        let given = code::read(&reply)?;
        self.now_mine(|now| {
            let (code, address) = (given.code.clone(), given.address.clone());
            self.out.show(now, SignIn::WithCode { code, address });
        });
        self.out
            .log(LogLevel::Info, "Sign-in: a code was shown".into());
        timeout(given.lasts, self.until_used(&given))
            .await
            .unwrap_or_else(|_| Err(code::too_late()))
    }

    /// Asks Microsoft until the code was used or refused.
    async fn until_used(&self, given: &code::Given) -> Result<Tokens> {
        let mut pause = given.pause.max(self.services.least_pause);
        let mut unknown = 0;
        loop {
            sleep(pause).await;
            let asked = self
                .net
                .post_form(
                    &self.services.token,
                    &[
                        ("client_id", MICROSOFT_CLIENT_ID),
                        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                        ("device_code", given.device.expose()),
                    ],
                )
                .await;
            let (standing, wait) = match asked {
                Ok(reply) => (code::standing(&reply)?, reply.wait),
                Err(error) => (Standing::Unknown(error), None),
            };
            // The code goes on being good meanwhile.
            sleep(wait.unwrap_or_default()).await;
            match standing {
                Standing::Used(tokens) => return Ok(tokens),
                Standing::NotYet => unknown = 0,
                Standing::AskLess => {
                    unknown = 0;
                    pause += self.services.ask_less_by;
                }
                Standing::Unknown(error) => {
                    unknown += 1;
                    if unknown == MOST_UNKNOWN {
                        return Err(error);
                    }
                }
            }
        }
    }

    /// Changes the state, unless this sign-in was given up meanwhile.
    fn now_mine(&self, change: impl FnOnce(&mut Now)) {
        let mut now = lock(&self.now);
        if now.number == self.number {
            change(&mut now);
        }
    }

    fn end(&self, ended: Result<Session>) {
        self.now_mine(|now| {
            now.page = None;
            match ended {
                Ok(session) => {
                    now.session = Some(session);
                    self.out
                        .log(LogLevel::Info, "Sign-in: Minecraft is done".into());
                    self.out.show(now, SignIn::SignedIn);
                }
                Err(error) => {
                    let (level, failed) = match error.code {
                        ErrorCode::Cancelled => (LogLevel::Info, None),
                        _ => (LogLevel::Error, now.state.step()),
                    };
                    self.out.log(level, format!("Sign-in: {error}"));
                    let problem = Some(error);
                    self.out.show(now, SignIn::SignedOut { problem, failed });
                }
            }
        });
    }
}

fn too_late(patience: Duration) -> Error {
    let minutes = (patience.as_secs() / 60).to_string();
    Error::new(
        ErrorCode::SignIn,
        fill("sign-in.too-late", &[("minutes", &minutes)]),
        format!("the browser did not come back in {patience:?}"),
    )
}

/// The player said no on Microsoft's page, which is no fault.
fn refused_there(reason: &str) -> Error {
    Error::new(
        ErrorCode::Cancelled,
        say("sign-in.refused"),
        format!("Microsoft says {reason}"),
    )
}

fn microsoft_problem(detail: &str) -> Error {
    Error::new(
        ErrorCode::SignIn,
        say("sign-in.microsoft-problem"),
        format!("Microsoft says: {detail}"),
    )
}

/// Reads the answer of the token service. Nothing of it is ever part of an error, except the name that
/// Microsoft has for the reason.
fn tokens(status: u16, body: &[u8]) -> Result<Tokens> {
    #[derive(Deserialize)]
    struct Given {
        access_token: String,
        refresh_token: String,
    }
    #[derive(Deserialize)]
    struct Refused {
        error: String,
    }

    if status != 200 {
        let reason = serde_json::from_slice(body)
            .map(|refused: Refused| word(&refused.error))
            .unwrap_or_else(|_| "nothing that can be read".to_owned());
        return Err(microsoft_problem(&format!("{reason}, status {status}")));
    }
    // The error of the JSON reader can hold a piece of the text, so it is left out.
    match serde_json::from_slice(body) {
        Ok(Given {
            access_token,
            refresh_token,
        }) if !access_token.is_empty() && !refresh_token.is_empty() => Ok(Tokens {
            access: Secret::new(access_token),
            refresh: Secret::new(refresh_token),
        }),
        _ => Err(microsoft_problem("an answer without the tokens")),
    }
}

#[cfg(test)]
mod tests;
