//! What stays of a sign-in when the launcher ends: Microsoft's token in the credential store of the
//! system, under the ID of the account, and the ID, the name and the face in `accounts.json`.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::secret::Secret;
use crate::credentials::CredentialStore;
use crate::error::{Error, ErrorCode, Result};
use crate::profile::{self, Player};
use crate::store::{self, Document};
use crate::text::{Text, say};

/// The name of the file in the data folder.
pub(crate) const FILE: &str = "accounts.json";

/// The accounts on this computer. There is one at most until story E15-7.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Accounts {
    accounts: Vec<Account>,
}

impl Document for Accounts {
    const SCHEMA: u32 = 1;
}

/// An account as the screens show it, with the ID that its token is kept under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Account {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub face: Option<Vec<String>>,
    /// The player has signed out, and the token could not be deleted. The next start tries it again.
    #[serde(default, rename = "signedOut", skip_serializing_if = "is_false")]
    pub signed_out: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl Account {
    /// What stays of an account whose token may still be in the store.
    fn signed_out(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: String::new(),
            face: None,
            signed_out: true,
        }
    }

    pub fn player(&self) -> Player {
        Player {
            name: self.name.clone(),
            face: self.face.clone(),
        }
    }
}

pub(crate) struct Kept {
    path: PathBuf,
    tokens: Arc<dyn CredentialStore>,
}

impl Kept {
    pub fn new(path: PathBuf, tokens: Arc<dyn CredentialStore>) -> Self {
        Self { path, tokens }
    }

    /// The account that is still signed in from before, and its token. Without the token it is not.
    pub fn account(&self) -> Result<Option<(Account, Secret)>> {
        let again = |error: Error| error.with_state(say("sign-in.again"));
        let accounts: Accounts = store::read(&self.path).map_err(again)?.unwrap_or_default();
        let (signed_out, signed_in): (Vec<_>, Vec<_>) = accounts
            .accounts
            .into_iter()
            .partition(|account| account.signed_out);
        for account in signed_out {
            // What does not work now stays in the file for the next start.
            if profile::is_an_id(&account.id) && self.tokens.delete(&account.id).is_ok() {
                let _ = self.forget_name(&account.id);
            }
        }
        let Some(mut account) = signed_in.into_iter().next() else {
            return Ok(None);
        };
        // Whoever changed the file by hand does not get to name another entry of the store.
        if !profile::is_an_id(&account.id) {
            return Err(again(store::damaged(
                &self.path,
                "an account ID that is none",
            )));
        }
        account.face = account.face.filter(|face| profile::is_a_face(face));
        let token = self
            .tokens
            .get(&account.id)
            .map_err(|error| again(failed(say("sign-in.not-read"), "read", &error)))?;
        Ok(token.map(|token| (account, Secret::new(token))))
    }

    /// Keeps an account in place of any other. After an error nobody is signed in at the next start,
    /// neither with this sign-in nor with one from before.
    ///
    /// Until the new token is in the store, every account that may have one there is in the file as signed
    /// out. So whatever ends the launcher in between, the next start clears up.
    pub fn keep(&self, account: &Account, token: &Secret) -> Result<()> {
        let not_kept = |error| failed(say("sign-in.not-kept"), "write", &error);
        let mut ids = self.ids_before()?;
        if !ids.contains(&account.id) {
            ids.push(account.id.clone());
        }
        let accounts = ids.iter().map(|id| Account::signed_out(id)).collect();
        let written = store::write(&self.path, &Accounts { accounts });
        for id in &ids {
            self.tokens.delete(id).map_err(not_kept)?;
        }
        written?;
        let accounts = vec![account.clone()];
        let kept = self.tokens.set(&account.id, token.expose());
        kept.map_err(not_kept)
            .and_then(|()| store::write(&self.path, &Accounts { accounts }))
            .inspect_err(|_| {
                // It may be there in part. If it cannot be deleted either, the mark stays.
                if self.tokens.delete(&account.id).is_ok() {
                    let _ = self.forget_name(&account.id);
                }
            })
    }

    /// Puts a new token in the place of the one that is kept. After an error that one may still be there.
    pub fn replace_token(&self, id: &str, token: &Secret) -> Result<()> {
        self.tokens
            .set(id, token.expose())
            .map_err(|error| failed(say("sign-in.not-kept"), "write", &error))
    }

    /// Writes the new name and face of the account that is kept.
    pub fn change_account(&self, account: &Account) -> Result<()> {
        let mut accounts = store::read::<Accounts>(&self.path)?.unwrap_or_default();
        for kept in &mut accounts.accounts {
            if kept.id == account.id {
                *kept = account.clone();
            }
        }
        store::write(&self.path, &accounts)
    }

    /// The accounts that the file names, also when it is damaged: their tokens are still in the store.
    /// Such a file is not put aside, because it holds nothing that a player would miss.
    fn ids_before(&self) -> Result<Vec<String>> {
        match store::read::<Accounts>(&self.path) {
            Ok(accounts) => {
                let accounts = accounts.unwrap_or_default().accounts;
                let ids = accounts.into_iter().map(|account| account.id);
                Ok(ids.filter(|id| profile::is_an_id(id)).collect())
            }
            Err(error) if error.code == ErrorCode::DamagedFile => {
                let bytes = std::fs::read(&self.path).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes);
                let words = text.split(|sign: char| !sign.is_ascii_alphanumeric());
                let ids = words.filter(|word| profile::is_an_id(word));
                Ok(ids.map(str::to_owned).collect())
            }
            Err(error) => Err(error),
        }
    }

    /// Deletes the token of an account.
    pub fn forget_token(&self, id: &str) -> Result<()> {
        self.tokens
            .delete(id)
            .map_err(|error| failed(say("sign-in.not-signed-out"), "delete", &error))
    }

    /// Makes sure that no start signs this account in, although its token may still be in the store.
    pub fn mark_signed_out(&self, id: &str) -> Result<()> {
        let mut accounts = store::read::<Accounts>(&self.path)?.unwrap_or_default();
        accounts.accounts.retain(|account| account.id != id);
        accounts.accounts.push(Account::signed_out(id));
        store::write(&self.path, &accounts)
    }

    /// Takes an account out of the file.
    pub fn forget_name(&self, id: &str) -> Result<()> {
        let Some(mut accounts) = store::read::<Accounts>(&self.path)? else {
            return Ok(());
        };
        accounts.accounts.retain(|account| account.id != id);
        store::write(&self.path, &accounts)
    }
}

fn failed(message: Text, what: &str, error: &std::io::Error) -> Error {
    Error::new(
        ErrorCode::Storage,
        message,
        format!("the credential store did not {what} the entry: {error}"),
    )
}
