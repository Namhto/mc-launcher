//! From Microsoft's token to the one the game takes: Xbox Live gives a token of its own, its token
//! service XSTS turns that into one for Minecraft, and Minecraft's services take that one.
//!
//! What is sent and what comes back holds tokens, so none of it is ever part of an error. Of an answer
//! that says no, an error has the status and Xbox's number for the reason.

use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::json;

use super::Services;
use crate::error::{Error, ErrorCode, Result};
use crate::net::{Net, Reply};
use crate::secret::Secret;
use crate::text::{Text, say};

/// What Xbox Live gives: a token, and the short name of the player that goes with it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Pass {
    token: Secret,
    player: Secret,
}

/// What starts the game. It is in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Minecraft {
    pub token: Secret,
    /// When the token is worth nothing any more. By the clock, which goes on while the computer
    /// sleeps.
    pub until: SystemTime,
}

/// The two questions to Xbox Live.
pub(super) async fn xbox(net: &Net, services: &Services, microsoft: &Secret) -> Result<Pass> {
    let question = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", microsoft.expose()),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });
    let user = pass(&net.post_json(&services.xbox, &question).await?)?;
    let question = json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [user.token.expose()] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT",
    });
    pass(&net.post_json(&services.xsts, &question).await?)
}

fn pass(reply: &Reply) -> Result<Pass> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Answer {
        token: String,
        display_claims: Claims,
    }
    #[derive(Deserialize)]
    struct Claims {
        xui: Vec<Player>,
    }
    #[derive(Deserialize)]
    struct Player {
        uhs: String,
    }

    if reply.status != 200 {
        return Err(refused_by_xbox(reply));
    }
    let unusable = || problem(say("sign-in.xbox-problem"), "an answer without a token");
    let answer: Answer = serde_json::from_slice(&reply.body).map_err(|_| unusable())?;
    let player = answer.display_claims.xui.into_iter().next();
    match player {
        // It goes in front of the token, with a sign between them that it may not hold itself.
        Some(Player { uhs })
            if !answer.token.is_empty()
                && !uhs.is_empty()
                && uhs.bytes().all(|sign| sign.is_ascii_alphanumeric()) =>
        {
            Ok(Pass {
                token: Secret::new(answer.token),
                player: Secret::new(uhs),
            })
        }
        _ => Err(unusable()),
    }
}

/// Xbox Live names the reason with a number. The list is that of the Minecraft Wiki, read on
/// 25 Dec 2026.
fn refused_by_xbox(reply: &Reply) -> Error {
    #[derive(Deserialize)]
    struct Refused {
        #[serde(rename = "XErr")]
        number: u64,
    }

    if let Some(trouble) = reply.trouble() {
        return trouble;
    }
    let number = serde_json::from_slice(&reply.body)
        .ok()
        .map(|refused: Refused| refused.number);
    let of_the_account = match number {
        Some(2_148_916_227) => Some(say("sign-in.xbox-banned")),
        Some(2_148_916_233) => Some(say("sign-in.xbox-no-profile")),
        Some(2_148_916_235) => Some(say("sign-in.xbox-region")),
        Some(2_148_916_236 | 2_148_916_237) => Some(say("sign-in.xbox-adult")),
        Some(2_148_916_238) => Some(say("sign-in.xbox-child")),
        _ => None,
    };
    let number = number.map_or_else(|| "no reason".to_owned(), |number| number.to_string());
    let detail = format!("status {}, {number}", reply.status);
    match of_the_account {
        Some(message) => Error::new(ErrorCode::Account, message, detail),
        None => problem(say("sign-in.xbox-problem"), &detail),
    }
}

/// The question to Minecraft's services.
pub(super) async fn minecraft(net: &Net, services: &Services, pass: &Pass) -> Result<Minecraft> {
    let ticket = format!("XBL3.0 x={};{}", pass.player.expose(), pass.token.expose());
    let asked = SystemTime::now();
    let question = json!({ "identityToken": ticket });
    minecraft_token(&net.post_json(&services.minecraft, &question).await?, asked)
}

/// Reads the answer to a question of that moment.
fn minecraft_token(reply: &Reply, asked: SystemTime) -> Result<Minecraft> {
    #[derive(Deserialize)]
    struct Answer {
        access_token: String,
        expires_in: u64,
    }

    if reply.status != 200 {
        return Err(refused_by_minecraft(reply));
    }
    serde_json::from_slice(&reply.body)
        .ok()
        .filter(|answer: &Answer| !answer.access_token.is_empty())
        .and_then(|answer| {
            Some(Minecraft {
                until: asked.checked_add(Duration::from_secs(answer.expires_in))?,
                token: Secret::new(answer.access_token),
            })
        })
        .ok_or_else(|| {
            problem(
                say("sign-in.minecraft-problem"),
                "an answer without a token",
            )
        })
}

fn refused_by_minecraft(reply: &Reply) -> Error {
    if let Some(trouble) = reply.trouble() {
        return trouble;
    }
    // Mojang approves each launcher by hand, and says so to one that it has not approved. It has no code
    // for that, only this sentence.
    let of_the_launcher = String::from_utf8_lossy(&reply.body)
        .to_ascii_lowercase()
        .contains("app registration");
    if of_the_launcher {
        return problem(
            say("sign-in.minecraft-not-approved"),
            &format!("status {}, the app is not approved", reply.status),
        );
    }
    problem(
        say("sign-in.minecraft-problem"),
        &format!("status {}", reply.status),
    )
}

fn problem(message: Text, detail: &str) -> Error {
    Error::new(ErrorCode::SignIn, message, detail)
}
