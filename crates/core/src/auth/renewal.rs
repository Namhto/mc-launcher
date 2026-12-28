//! A new session without the player: Microsoft's refresh token gives new tokens, and the way through Xbox
//! Live and Minecraft is the same as in a sign-in. Nobody is asked, and no screen changes when it works.
//!
//! It runs at the start of the launcher, before a game starts and when the player asks for it. When it does
//! not come about, the player stays signed in and can play in single-player, and the next launch tries it
//! again. Only when Microsoft wants to see the player again, or the account does not own the game any more,
//! the sign-in is over.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use tokio::runtime::Runtime;
use tokio::sync::Mutex;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use super::kept::Account;
use super::{
    Attempt, Auth, MICROSOFT_CLIENT_ID, Now, SCOPE, Session, SignIn, Tokens, apart, broken, lock,
    reason, signs_out, tokens,
};
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::net::Net;
use crate::secret::Secret;
use crate::text::say;

/// How long the token has to be good for when a game starts. The game cannot get a new one, and needs it
/// for each server that the player joins, so it should last for an evening. A new one lasts 24 hours.
const LONG_ENOUGH: Duration = Duration::from_secs(6 * 60 * 60);

/// What Microsoft says when only the player can go on: after a new password, when they took their consent
/// back, or when nobody used the token for 90 days.
/// <https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow>, read on
/// 26 Dec 2026.
const ONLY_THE_PLAYER: [&str; 3] = ["invalid_grant", "interaction_required", "consent_required"];

/// Why there is no new session.
#[derive(Debug)]
pub(super) enum Stop {
    /// The player has to sign in again.
    Over(Error),
    /// It can work another time.
    NotNow(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::NotNow(error)
    }
}

impl From<Stop> for Error {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Over(error) | Stop::NotNow(error) => error,
        }
    }
}

/// Keeps two renewals from running side by side.
#[derive(Default)]
pub(super) struct Renewals {
    one: Mutex<()>,
    /// How many have ended, whether they worked or not.
    ended: AtomicU64,
}

/// What a game is started with.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ForAGame {
    pub id: String,
    pub name: String,
    /// Nothing without a session that is still good. Single-player works without it.
    pub token: Option<Secret>,
    /// Says to the player that the session was not renewed.
    pub notice: Option<Error>,
}

impl ForAGame {
    /// What the state has for a game, whether the session was renewed or not.
    pub(super) async fn of(now: Arc<std::sync::Mutex<Now>>) -> Result<Self> {
        apart(move || Self::read(&lock(&now))).await?
    }

    fn read(now: &Now) -> Result<Self> {
        let Some(session) = &now.session else {
            return Err(match &now.state {
                // Nobody signed out, so the reason is news. How a sign-in ended that the player has
                // tried is none.
                SignIn::SignedOut {
                    problem: Some(problem),
                    ..
                } if matches!(
                    problem.code,
                    ErrorCode::SignInOver
                        | ErrorCode::Storage
                        | ErrorCode::DamagedFile
                        | ErrorCode::NewerFile
                ) =>
                {
                    problem.clone()
                }
                _ => Error::new(
                    ErrorCode::SignIn,
                    say("sign-in.needed"),
                    "nobody is signed in",
                ),
            });
        };
        Ok(Self {
            id: session.account.id.clone(),
            name: session.account.name.clone(),
            token: session
                .minecraft
                .as_ref()
                .filter(|minecraft| minecraft.until > SystemTime::now())
                .map(|minecraft| minecraft.token.clone()),
            notice: session.not_renewed.clone(),
        })
    }
}

impl Auth {
    /// Whether somebody is signed in.
    pub fn has_a_player(&self) -> bool {
        lock(&self.now).session.is_some()
    }

    /// Renews the session in the background when that is due.
    pub fn renew(&self, net: &Net, runtime: &Runtime) {
        runtime.spawn(self.renewal(net, Need::WhenDue));
    }

    /// The player and the token for a game that is about to start. The session is renewed first when that
    /// is due. An error means that the player has to sign in.
    pub async fn for_a_game(&self, net: &Net) -> Result<ForAGame> {
        self.renewal(net, Need::WhenDue).await;
        ForAGame::of(Arc::clone(&self.now)).await
    }

    /// Asks anew who the player is and what they own, also while the session is good for long. An error says
    /// why that did not come about.
    pub async fn refresh(&self, net: &Net) -> Result<()> {
        self.renewal(net, Need::Now).await;
        match ForAGame::of(Arc::clone(&self.now)).await?.notice {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// The ID of the player as servers write it, with its dashes.
    pub fn player_id(&self) -> Option<String> {
        let now = lock(&self.now);
        let id = &now.session.as_ref()?.account.id;
        Some([&id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..]].join("-"))
    }

    fn renewal(&self, net: &Net, need: Need) -> impl Future<Output = ()> + Send + 'static {
        // Its number comes when it is its turn.
        let attempt = self.attempt(net, 0);
        let renewals = Arc::clone(&self.renewals);
        let ended = renewals.ended.load(Ordering::Acquire);
        async move {
            let _alone = renewals.one.lock().await;
            // Whoever had to wait takes what came of it, also when it did not work: a game waits for
            // one renewal and not for two.
            if renewals.ended.load(Ordering::Acquire) == ended && attempt.renews(need).await {
                renewals.ended.fetch_add(1, Ordering::Release);
            }
        }
    }
}

/// When a session is renewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// Unless it is good for long enough.
    WhenDue,
    Now,
}

/// A renewal that is to be done.
struct Due {
    number: u64,
    stop: CancellationToken,
    account: Account,
    refresh: Secret,
}

impl Due {
    /// What to renew, unless nobody is signed in or the session is good for long enough.
    fn of(now: &std::sync::Mutex<Now>, need: Need) -> Option<Self> {
        let now = lock(now);
        let session = now.session.as_ref()?;
        let good = session
            .minecraft
            .as_ref()
            .is_some_and(|minecraft| minecraft.until > SystemTime::now() + LONG_ENOUGH)
            // The player asked for it and it did not work: the next launch tries it again.
            && session.not_renewed.is_none();
        (need == Need::Now || !good).then(|| Self {
            number: now.number,
            stop: now.stop.clone(),
            account: session.account.clone(),
            refresh: session.refresh.clone(),
        })
    }
}

impl Attempt {
    /// Whether there was one to do.
    async fn renews(mut self, need: Need) -> bool {
        let now = Arc::clone(&self.now);
        let Ok(Some(due)) = apart(move || Due::of(&now, need)).await else {
            return false;
        };
        self.number = due.number;
        self.silent = true;
        let mine = Arc::new(self);
        // A task of its own, as in a sign-in: a mistake in the program costs the renewal only.
        let attempt = Arc::clone(&mine);
        let working = AbortOnDropHandle::new(tokio::spawn(async move {
            let tokens = attempt.by_refresh(&due.refresh).await?;
            let refresh = tokens.refresh.clone();
            attempt.apart(move |mine| mine.keeps(&refresh)).await?;
            attempt.goes_on("Microsoft", SignIn::AskingXbox);
            attempt.session(tokens, Some(&due.account)).await
        }));
        let patience = mine.services.patience_for_renewal;
        let ended = tokio::select! {
            biased;
            () = due.stop.cancelled() => return true,
            ended = timeout(patience, working) => ended,
        };
        let ended = match ended {
            Ok(Ok(ended)) => ended,
            Ok(Err(_)) => Err(broken().into()),
            Err(_) => Err(Stop::NotNow(Error::new(
                ErrorCode::Network,
                say("network.no-answer.unnamed"),
                format!("the renewal was not done in {patience:?}"),
            ))),
        };
        if let Err(error) = mine.apart(|mine| mine.is_renewed(ended)).await {
            mine.is_renewed(Err(Stop::NotNow(error)));
        }
        true
    }

    /// New tokens of Microsoft for the one that was kept.
    async fn by_refresh(&self, refresh: &Secret) -> std::result::Result<Tokens, Stop> {
        let reply = self
            .net
            .post_form(
                &self.services.token,
                &[
                    ("client_id", MICROSOFT_CLIENT_ID),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh.expose()),
                    ("scope", SCOPE),
                ],
            )
            .await?;
        if let Some(trouble) = reply.trouble() {
            return Err(trouble.into());
        }
        if let Some(reason) = reason(&reply.body)
            && reply.status != 200
            && ONLY_THE_PLAYER.contains(&reason.as_str())
        {
            return Err(Stop::Over(Error::new(
                ErrorCode::SignInOver,
                say("sign-in.over"),
                format!("Microsoft says: {reason}, status {}", reply.status),
            )));
        }
        // Microsoft need not send a new refresh token. The old one stays good then.
        Ok(tokens(reply.status, &reply.body, Some(refresh))?)
    }

    /// Keeps Microsoft's new token at once, whatever becomes of the next steps: it lasts longer than the
    /// one before. A sign-in that Windows did not keep goes on ending with the launcher. It runs `apart`.
    fn keeps(&self, refresh: &Secret) {
        self.now_mine(|now| {
            let Some(session) = &mut now.session else {
                return;
            };
            if session.refresh == *refresh {
                return;
            }
            session.refresh = refresh.clone();
            if session.not_kept.is_none()
                && let Err(error) = self.kept.replace_token(&session.account.id, refresh)
            {
                // The one before is good for a while longer.
                self.out.log(LogLevel::Warning, format!("Sign-in: {error}"));
            }
        });
    }

    /// What came of the renewal. The store and the file learn it as well, so this runs `apart`.
    fn is_renewed(&self, ended: std::result::Result<Session, Stop>) {
        self.now_mine(|now| {
            let Some(before) = now.session.as_mut() else {
                return;
            };
            match ended {
                Ok(session) => {
                    self.out
                        .log(LogLevel::Info, "Sign-in: the session was renewed".into());
                    if before.not_kept.is_none()
                        && before.account != session.account
                        && let Err(error) = self.kept.change_account(&session.account)
                    {
                        // Only the name or the face of the next start is an old one.
                        self.out.log(LogLevel::Warning, format!("Sign-in: {error}"));
                    }
                    *before = Session {
                        not_kept: before.not_kept.take(),
                        ..session
                    };
                }
                Err(Stop::NotNow(error)) => {
                    self.out
                        .log(LogLevel::Warning, format!("Sign-in, not renewed: {error}"));
                    before.not_renewed = Some(not_renewed(error));
                }
                Err(Stop::Over(error)) => {
                    self.out
                        .log(LogLevel::Error, format!("Sign-in, not renewed: {error}"));
                    let id = before.account.id.clone();
                    let left = match self.kept.forget_token(&id) {
                        Ok(()) => self.kept.forget_name(&id).err(),
                        // The next start tries it again, and signs nobody in.
                        Err(error) => self.kept.mark_signed_out(&id).err().or(Some(error)),
                    };
                    signs_out(&self.out, now, Some(error), left);
                    return;
                }
            }
            let state = before.state();
            if now.state != state {
                self.out.show(now, state);
            }
        });
    }
}

/// What the player reads. What stands in the way of their account is told as well, because only they can
/// put it right. Of any other reason the advice would lead nowhere: they are signed in, and the launcher
/// tries again by itself.
fn not_renewed(error: Error) -> Error {
    let notice = say("sign-in.not-renewed");
    if error.code == ErrorCode::Account {
        error.with_state(notice)
    } else {
        Error::new(ErrorCode::NotRenewed, notice, error.detail)
    }
}
