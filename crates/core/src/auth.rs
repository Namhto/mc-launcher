//! The sign-in: the player signs in on Microsoft's own page in their browser, and the launcher gets the
//! tokens that the next steps need: Xbox Live and Minecraft (`chain.rs`), then the licence, the name and
//! the skin (`profile.rs`).
//!
//! It is the authorization code flow with PKCE for a public client. The launcher opens a port on this
//! computer (`doorway.rs`), sends the browser to Microsoft, and waits there for the code. The code is
//! worth nothing without the verifier, which never leaves the launcher except to Microsoft.
//!
//! When the browser does not find the way back, the player types a short code on another device instead
//! (`code.rs`). Both ways end with the same tokens in the same place.
//!
//! After that the session is renewed without the player (`renewal.rs`).

mod chain;
mod code;
mod doorway;
mod kept;
mod renewal;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
#[cfg(any(test, debug_assertions))]
use std::time::SystemTime;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use crate::Outlet;
use crate::browser::Browser;
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::net::{Net, address};
use crate::profile::{self, Player};
use crate::secret::Secret;
use crate::text::{fill, say};
use chain::Minecraft;
use code::Standing;
use doorway::{Arrival, Doorway, word};
use kept::Account;
pub(crate) use kept::{FILE as ACCOUNTS, Kept};
pub(crate) use renewal::ForAGame;
use renewal::{Renewals, Stop};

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
    /// Where Minecraft's services say what the account owns.
    pub licence: String,
    /// Where they say who the player is.
    pub profile: String,
    /// Where the pictures of the skins are, each under its own name.
    pub textures: String,
    /// The shortest pause between two questions whether that code was used.
    pub least_pause: Duration,
    /// How much longer the pause gets each time Microsoft wants to be asked less often.
    pub ask_less_by: Duration,
    /// How long the player has in the browser, in whole minutes for the text that says so. It is long
    /// enough to set a new password on the way.
    pub patience: Duration,
    /// How long the sign-in waits for the picture of the skin, which it can do without.
    pub patience_for_skin: Duration,
    /// How long a renewal of the session may take as a whole. A game waits for it before it starts.
    pub patience_for_renewal: Duration,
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
            licence: "https://api.minecraftservices.com/entitlements/license".into(),
            profile: "https://api.minecraftservices.com/minecraft/profile".into(),
            textures: "https://textures.minecraft.net/texture".into(),
            least_pause: Duration::from_secs(1),
            ask_less_by: Duration::from_secs(5),
            patience: Duration::from_secs(15 * 60),
            patience_for_skin: Duration::from_secs(5),
            patience_for_renewal: Duration::from_secs(30),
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
    /// Xbox Live knows the player, and Minecraft's services are asked for the token and the licence.
    AskingMinecraft,
    /// The account owns the game, and the launcher asks for the name and the skin.
    LoadingProfile,
    /// The player is signed in, just now or from before. Nobody gets here without a licence and a
    /// profile. `problem` says why the session was not renewed, or why the sign-in will not last longer
    /// than the launcher runs.
    SignedIn {
        player: Player,
        problem: Option<Error>,
    },
}

impl SignIn {
    /// The step that is going on.
    fn step(&self) -> Option<Step> {
        match self {
            Self::SignedOut { .. } | Self::SignedIn { .. } => None,
            Self::InBrowser | Self::Finishing | Self::GettingCode | Self::WithCode { .. } => {
                Some(Step::Microsoft)
            }
            Self::AskingXbox => Some(Step::Xbox),
            Self::AskingMinecraft => Some(Step::Licence),
            Self::LoadingProfile => Some(Step::Profile),
        }
    }
}

/// The steps of a sign-in as the screen lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Microsoft,
    Xbox,
    Licence,
    Profile,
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

/// What the launcher has while a player is signed in. It is in memory only; `kept.rs` keeps the account
/// and the first token.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Session {
    /// Microsoft's, for a new session without the player.
    refresh: Secret,
    /// Nothing yet for a player who is signed in from before.
    minecraft: Option<Minecraft>,
    account: Account,
    /// Why the sign-in ends with the launcher.
    not_kept: Option<Error>,
    /// Why the last renewal did not come about.
    not_renewed: Option<Error>,
}

impl Session {
    fn state(&self) -> SignIn {
        SignIn::SignedIn {
            player: self.account.player(),
            problem: match (&self.not_renewed, &self.not_kept) {
                (Some(error), Some(_)) => {
                    Some(error.clone().with_state(say("sign-in.until-closed")))
                }
                (error, not_kept) => error.as_ref().or(not_kept.as_ref()).cloned(),
            },
        }
    }
}

struct Now {
    state: SignIn,
    /// Counts the sign-ins, so that one that was given up cannot change what came after it.
    number: u64,
    /// Ends the sign-in that is going on.
    stop: CancellationToken,
    /// The address of Microsoft's page for this sign-in, to open it again.
    page: Option<String>,
    /// Of the player who is signed in.
    session: Option<Session>,
}

#[cfg(any(test, debug_assertions))]
impl Auth {
    /// Makes up a player for the demo of the game, which asks for no account. Nothing of it is kept.
    #[cfg(debug_assertions)]
    pub(crate) fn plays_a_demo(&self) {
        const NOBODY: &str = "00000000000000000000000000000000";
        const A_YEAR: Duration = Duration::from_secs(365 * 24 * 60 * 60);

        // With a session that is good for long enough nobody asks Microsoft for another one.
        self.takes_in(NOBODY, "Player", "no-token-in-a-demo", A_YEAR);
    }

    /// Signs a player in without asking anybody, with a session that is good for so long.
    pub(crate) fn takes_in(&self, id: &str, name: &str, token: &str, good_for: Duration) {
        let session = Session {
            refresh: Secret::new("a refresh token".to_owned()),
            minecraft: Some(Minecraft {
                token: Secret::new(token.to_owned()),
                until: SystemTime::now() + good_for,
            }),
            account: Account {
                id: id.to_owned(),
                name: name.to_owned(),
                face: None,
                signed_out: false,
            },
            not_kept: None,
            not_renewed: None,
        };
        let mut now = lock(&self.now);
        now.state = session.state();
        now.session = Some(session);
    }
}

/// The sign-in of the player.
pub(crate) struct Auth {
    services: Services,
    browser: Arc<Browser>,
    kept: Arc<Kept>,
    out: Arc<Outlet>,
    now: Arc<Mutex<Now>>,
    renewals: Arc<Renewals>,
}

impl Auth {
    /// Whoever was signed in when the launcher ended is so again.
    pub fn new(services: Services, browser: Arc<Browser>, kept: Kept, out: Arc<Outlet>) -> Self {
        let (session, problem) = match kept.account() {
            Ok(found) => (found, None),
            Err(error) => {
                out.log(LogLevel::Error, format!("Sign-in: {error}"));
                (None, Some(error))
            }
        };
        let session = session.map(|(account, refresh)| Session {
            refresh,
            minecraft: None,
            account,
            not_kept: None,
            not_renewed: None,
        });
        let state = match &session {
            Some(session) => session.state(),
            None => SignIn::SignedOut {
                problem,
                failed: None,
            },
        };
        Self {
            kept: Arc::new(kept),
            services,
            browser,
            out,
            now: Arc::new(Mutex::new(Now {
                state,
                number: 0,
                stop: CancellationToken::new(),
                page: None,
                session,
            })),
            renewals: Arc::default(),
        }
    }

    pub fn state(&self) -> SignIn {
        lock(&self.now).state.clone()
    }

    /// Begins a sign-in in the background. While one is going on, or when the player is signed in, this
    /// does nothing. Only a code may take the place of a browser that does not come back. The answer ends
    /// with the sign-in.
    pub fn start(&self, way: Way, net: &Net, runtime: &Runtime) -> Option<JoinHandle<()>> {
        let (number, stop) = {
            let mut now = lock(&self.now);
            let may_begin = match now.state {
                SignIn::SignedOut { .. } => true,
                SignIn::InBrowser => way == Way::Code,
                _ => false,
            };
            if !may_begin {
                return None;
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
        let attempt = Arc::new(self.attempt(net, number));
        Some(runtime.spawn(async move {
            // A task of its own, so that a mistake in the program ends the sign-in, and the screen does
            // not wait for ever. It ends with the handle.
            let mine = Arc::clone(&attempt);
            let working = AbortOnDropHandle::new(tokio::spawn(async move { mine.run(way).await }));
            tokio::select! {
                biased;
                () = stop.cancelled() => {}
                ended = working => {
                    let ended = ended.unwrap_or_else(|_| Err(broken()));
                    if let Err(error) = attempt.apart(|mine| mine.end(ended)).await {
                        attempt.end(Err(error));
                    }
                }
            }
        }))
    }

    fn attempt(&self, net: &Net, number: u64) -> Attempt {
        Attempt {
            services: self.services.clone(),
            browser: Arc::clone(&self.browser),
            net: net.clone(),
            kept: Arc::clone(&self.kept),
            out: Arc::clone(&self.out),
            now: Arc::clone(&self.now),
            number,
            silent: false,
        }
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
        if matches!(
            now.state,
            SignIn::SignedOut { .. } | SignIn::SignedIn { .. }
        ) {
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

    /// Signs the player out. The token goes first: when it cannot be deleted, they stay signed in and can
    /// try again. A player whose sign-in was not kept is signed out all the same, and the next start
    /// deletes what may be left of it, also from an earlier sign-in.
    pub fn sign_out(&self) -> Result<()> {
        let mut now = lock(&self.now);
        let Some(session) = &now.session else {
            return Ok(());
        };
        let id = &session.account.id;
        let not_kept = session.not_kept.is_some();
        let left = match self.kept.forget_token(id) {
            Ok(()) => self.kept.forget_name(id).err(),
            Err(error) if not_kept && self.kept.mark_signed_out(id).is_ok() => Some(error),
            Err(error) => return Err(error),
        };
        signs_out(&self.out, &mut now, None, left);
        Ok(())
    }
}

/// Nobody is signed in any more. `left` says what is still in the store or in the file.
fn signs_out(out: &Outlet, now: &mut Now, problem: Option<Error>, left: Option<Error>) {
    if let Some(error) = left {
        // Neither a name without a token nor an account with the mark signs anybody in.
        out.log(LogLevel::Warning, format!("Sign-out: {error}"));
    }
    // A renewal that is going on ends, and cannot change what comes next.
    now.stop.cancel();
    now.number += 1;
    now.session = None;
    out.log(LogLevel::Info, "Signed out".into());
    let failed = None;
    out.show(now, SignIn::SignedOut { problem, failed });
}

/// Does work that waits for the credential store or for a file, or for the state, which is held while
/// somebody else does such work. It gets a thread of its own, because the tasks share the few that the
/// sign-in runs on.
async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| broken())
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

/// One sign-in, up to the player's name and skin.
struct Attempt {
    services: Services,
    browser: Arc<Browser>,
    net: Net,
    kept: Arc<Kept>,
    out: Arc<Outlet>,
    now: Arc<Mutex<Now>>,
    number: u64,
    /// Whether the player sees nothing of it.
    silent: bool,
}

impl Attempt {
    async fn run(&self, way: Way) -> Result<Session> {
        let tokens = match way {
            Way::Browser => self.by_browser().await?,
            Way::Code => self.by_code().await?,
        };
        self.goes_on("Microsoft", SignIn::AskingXbox);
        Ok(self.session(tokens, None).await?)
    }

    /// From Microsoft's tokens to the player. In a renewal it has to be the one from before.
    async fn session(
        &self,
        tokens: Tokens,
        before: Option<&Account>,
    ) -> std::result::Result<Session, Stop> {
        let pass = chain::xbox(&self.net, &self.services, &tokens.access).await?;
        self.goes_on("Xbox Live", SignIn::AskingMinecraft);
        let minecraft = self.licensed(&pass).await?;
        self.goes_on("Minecraft", SignIn::LoadingProfile);
        let profile = profile::load(&self.net, &self.services.profile, &minecraft.token).await?;
        if before.is_some_and(|before| before.id != profile.id) {
            return Err(Stop::NotNow(Error::new(
                ErrorCode::SignIn,
                say("sign-in.minecraft-problem"),
                "the profile is that of another player",
            )));
        }
        let Services {
            textures,
            patience_for_skin,
            ..
        } = &self.services;
        let face = profile::face(&self.net, textures, &profile, *patience_for_skin)
            .await
            .unwrap_or_else(|reason| {
                // The game shows the skin all the same, so this is no reason to stop.
                let text = format!("Sign-in: the skin is not shown: {reason}");
                self.out.log(LogLevel::Warning, text);
                before.and_then(|before| before.face.clone())
            });
        Ok(Session {
            refresh: tokens.refresh,
            minecraft: Some(minecraft),
            account: Account {
                id: profile.id,
                name: profile.name,
                face,
                signed_out: false,
            },
            not_kept: None,
            not_renewed: None,
        })
    }

    /// The token that starts the game, for an account that owns it.
    async fn licensed(&self, pass: &chain::Pass) -> std::result::Result<Minecraft, Stop> {
        let asked = async {
            let minecraft = chain::minecraft(&self.net, &self.services, pass).await?;
            let owned =
                profile::owns_the_game(&self.net, &self.services.licence, &minecraft.token).await?;
            Ok((minecraft, owned))
        };
        // The screen calls this step "Minecraft licence". Whoever owns the game is not to think that
        // the launcher found otherwise, when it could not even ask.
        let (minecraft, owned) = asked.await.map_err(|error: Error| match self.silent {
            true => error,
            false => error.with_state(say("sign-in.licence-not-checked")),
        })?;
        if owned {
            Ok(minecraft)
        } else {
            // In a renewal the player learns that this sign-in is over.
            let code = if self.silent {
                ErrorCode::SignInOver
            } else {
                ErrorCode::Account
            };
            Err(Stop::Over(Error::new(
                code,
                say("sign-in.no-licence"),
                "the account does not own the game",
            )))
        }
    }

    fn goes_on(&self, done: &str, next: SignIn) {
        self.out
            .log(LogLevel::Info, format!("Sign-in: {done} is done"));
        if !self.silent {
            self.now_mine(|now| self.out.show(now, next));
        }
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
        tokens(reply.status, &reply.body, None)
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

    /// Does work of this sign-in as [`apart`] does.
    async fn apart<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Self) -> T + Send + 'static,
    ) -> Result<T> {
        let mine = Arc::clone(self);
        apart(move || work(&mine)).await
    }

    /// Changes the state, unless this sign-in was given up meanwhile.
    fn now_mine(&self, change: impl FnOnce(&mut Now)) {
        let mut now = lock(&self.now);
        if now.number == self.number {
            change(&mut now);
        }
    }

    /// How the sign-in ended. A player who is signed in is kept, so this runs `apart`.
    fn end(&self, ended: Result<Session>) {
        self.now_mine(|now| {
            now.page = None;
            match ended {
                Ok(mut session) => {
                    self.out
                        .log(LogLevel::Info, "Sign-in: the profile is done".into());
                    // While the state is held, so that a sign-in that was given up leaves nothing.
                    let kept = self.kept.keep(&session.account, &session.refresh);
                    session.not_kept = kept.err().map(|error| {
                        let error = error.with_state(say("sign-in.until-closed"));
                        self.out.log(LogLevel::Error, format!("Sign-in: {error}"));
                        error
                    });
                    let state = session.state();
                    now.session = Some(session);
                    self.out.show(now, state);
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

/// The words of a panic can hold a piece of what the program was reading, which may be a token. So they
/// are not part of the error.
fn broken() -> Error {
    Error::new(
        ErrorCode::Internal,
        say("task.broken"),
        "the sign-in panicked",
    )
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

/// The name that Microsoft has for the reason of a refusal.
fn reason(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Refused {
        error: String,
    }

    let refused: Refused = serde_json::from_slice(body).ok()?;
    Some(word(&refused.error))
}

/// The error for an answer that is a refusal, whatever the reason.
fn refusal(status: u16, body: &[u8]) -> Error {
    let reason = reason(body).unwrap_or_else(|| "nothing that can be read".to_owned());
    microsoft_problem(&format!("{reason}, status {status}"))
}

/// Reads the answer of the token service. Nothing of it is ever part of an error, except the name that
/// Microsoft has for the reason. Without a new refresh token the one from before goes on.
fn tokens(status: u16, body: &[u8], before: Option<&Secret>) -> Result<Tokens> {
    #[derive(Deserialize)]
    struct Given {
        access_token: String,
        refresh_token: Option<String>,
    }

    if status != 200 {
        return Err(refusal(status, body));
    }
    // The error of the JSON reader can hold a piece of the text, so it is left out.
    let unusable = || microsoft_problem("an answer without the tokens");
    let given: Given = serde_json::from_slice(body).map_err(|_| unusable())?;
    let refresh = match given.refresh_token {
        Some(token) => Some(Secret::new(token)).filter(|token| !token.expose().is_empty()),
        None => before.cloned(),
    };
    match refresh {
        Some(refresh) if !given.access_token.is_empty() => Ok(Tokens {
            access: Secret::new(given.access_token),
            refresh,
        }),
        _ => Err(unusable()),
    }
}

#[cfg(test)]
mod tests;
