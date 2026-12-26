//! What Minecraft's services say about the player: whether the account owns the game, the name, the ID
//! and the skin.
//!
//! How they answer was read on the Minecraft Wiki on 26 Dec 2026, on its pages Microsoft authentication
//! and Mojang API. The player's token goes along with each question, so nothing of what is sent or comes
//! back is part of an error.

mod face;

use std::time::Duration;

use getrandom::fill as draw;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tokio::time::timeout;

use crate::auth::secret::Secret;
use crate::error::{Error, ErrorCode, Result};
use crate::log::is_unseen;
use crate::net::{Net, Reply, address};
use crate::text::{Text, say};

/// The player as the screens show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Player {
    pub name: String,
    /// The front of the head: 8 rows of 8 colours, such as `#c99a72`, from the top left. Nothing when
    /// the launcher could not get the skin.
    pub face: Option<Vec<String>>,
}

/// The player as Minecraft's services know them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Profile {
    /// 32 hexadecimal digits. It stays the same when the player takes another name.
    pub id: String,
    pub name: String,
    /// The name of the picture of the skin that is in use.
    pub skin: Option<String>,
}

/// Whether the account may play Java Edition, bought or through Game Pass.
///
/// The wiki names two addresses for this and disagrees with itself on what they say about Game Pass.
/// This is the one that Prism Launcher asks, and like there one of the two names is enough.
pub(crate) async fn owns_the_game(net: &Net, address: &str, token: &Secret) -> Result<bool> {
    #[derive(Deserialize)]
    struct Answer {
        items: Vec<Value>,
    }

    let address = address::with_query(address, &[("requestId", &by_lot())]);
    let reply = net
        .get_about_player(address.as_str(), token.expose())
        .await?;
    if reply.status != 200 {
        return Err(refused(&reply));
    }
    let answer: Answer =
        serde_json::from_slice(&reply.body).map_err(|_| problem("an answer without the items"))?;
    Ok(answer.items.iter().any(|item| {
        matches!(
            item["name"].as_str(),
            Some("product_minecraft" | "game_minecraft")
        )
    }))
}

/// The name, the ID and the skin of the player.
pub(crate) async fn load(net: &Net, address: &str, token: &Secret) -> Result<Profile> {
    #[derive(Deserialize)]
    struct Answer {
        id: String,
        name: String,
        #[serde(default)]
        skins: Vec<Value>,
    }

    let reply = net.get_about_player(address, token.expose()).await?;
    match reply.status {
        200 => {}
        // An account that owns the game has no profile before the player has chosen a name.
        404 => {
            return Err(failed(
                say("sign-in.no-profile"),
                "the account has no profile",
            ));
        }
        _ => return Err(refused(&reply)),
    }
    let answer: Answer =
        serde_json::from_slice(&reply.body).map_err(|_| problem("an answer without a profile"))?;
    if !is_an_id(&answer.id) {
        return Err(problem("an ID that is none"));
    }
    // Old names can have other signs in them than new ones may have.
    if !(1..=40).contains(&answer.name.chars().count())
        || answer.name.contains(is_unseen)
        || answer.name.trim().is_empty()
    {
        return Err(problem("a name that is none"));
    }
    let skin = answer
        .skins
        .iter()
        .find(|skin| skin["state"] == "ACTIVE")
        .and_then(|skin| skin["url"].as_str())
        .and_then(|address| address.rsplit('/').next())
        .map(str::to_owned);
    Ok(Profile {
        id: answer.id,
        name: answer.name,
        skin,
    })
}

/// Whether this can be the ID of a player.
pub(crate) fn is_an_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|sign| sign.is_ascii_hexdigit())
}

/// Whether these are the colours of a face, as the core makes them.
pub(crate) fn is_a_face(colours: &[String]) -> bool {
    colours.len() == 64
        && colours.iter().all(|colour| {
            colour.strip_prefix('#').is_some_and(|digits| {
                digits.len() == 6 && digits.bytes().all(|sign| sign.is_ascii_hexdigit())
            })
        })
}

/// The front of the head, or nothing for a player without a skin of their own. An error says for the log
/// why it is missing.
pub(crate) async fn face(
    net: &Net,
    textures: &str,
    profile: &Profile,
    patience: Duration,
) -> std::result::Result<Option<Vec<String>>, String> {
    let Some(skin) = &profile.skin else {
        return Ok(None);
    };
    // Mojang names the picture by a full address, with http. Only its last part is used, so the launcher
    // asks no server but the one it knows.
    if skin.is_empty() || skin.len() > 64 || !skin.bytes().all(|sign| sign.is_ascii_hexdigit()) {
        return Err("its name is none".into());
    }
    let address = format!("{textures}/{skin}");
    let reply = timeout(patience, net.get_small(&address))
        .await
        .map_err(|_| format!("it did not come in {patience:?}"))?
        // The name of the picture is as good as the picture, and that may tell who the player is.
        .map_err(|error| error.detail.replace(skin.as_str(), "<skin>"))?;
    if reply.status != 200 {
        return Err(format!("status {}", reply.status));
    }
    // The reader panics at some broken pictures. In a task of its own that costs the face only.
    tokio::task::spawn_blocking(move || face::of(&reply.body))
        .await
        .unwrap_or_else(|_| Err("it cannot be read".into()))
        .map(Some)
}

/// An ID for one question, in the form that the service wants: a random UUID.
fn by_lot() -> String {
    let mut bytes = [0; 16];
    draw(&mut bytes).expect("the system has a random source");
    let number = u128::from_be_bytes(bytes);
    // The version and the variant.
    let number = number & !(0xf000 << 64) & !(0xc000 << 48) | (0x4000 << 64) | (0x8000 << 48);
    let digits = format!("{number:032x}");
    [
        &digits[..8],
        &digits[8..12],
        &digits[12..16],
        &digits[16..20],
        &digits[20..],
    ]
    .join("-")
}

fn refused(reply: &Reply) -> Error {
    reply
        .trouble()
        .unwrap_or_else(|| problem(&format!("status {}", reply.status)))
}

fn problem(detail: &str) -> Error {
    failed(say("sign-in.minecraft-problem"), detail)
}

fn failed(message: Text, detail: &str) -> Error {
    Error::new(ErrorCode::SignIn, message, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_has_an_id_of_its_own_in_the_form_of_a_random_uuid() {
        let form = regex::Regex::new(
            "^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$",
        )
        .unwrap();

        for _ in 0..100 {
            let id = by_lot();
            assert!(form.is_match(&id), "{id}");
        }
        assert_ne!(by_lot(), by_lot());
    }
}
