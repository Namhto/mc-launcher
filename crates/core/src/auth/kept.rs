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
}

impl Account {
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

    /// The account that is still signed in from before. Without its token it is not.
    pub fn account(&self) -> Result<Option<Account>> {
        let again = |error: Error| error.with_state(say("sign-in.again"));
        let accounts: Accounts = store::read(&self.path).map_err(again)?.unwrap_or_default();
        let Some(mut account) = accounts.accounts.into_iter().next() else {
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
        Ok(token.is_some().then_some(account))
    }

    /// Keeps an account in place of any other. After an error the new sign-in is not kept.
    pub fn keep(&self, account: &Account, token: &Secret) -> Result<()> {
        let before: Accounts = match store::read(&self.path) {
            Ok(accounts) => accounts.unwrap_or_default(),
            Err(error) if error.code == ErrorCode::DamagedFile => {
                store::set_aside(&self.path)?;
                Accounts::default()
            }
            Err(error) => return Err(error),
        };
        let not_kept = |error| failed(say("sign-in.not-kept"), "write", &error);
        for other in &before.accounts {
            // No token stays behind that nothing points at any more.
            if other.id != account.id && profile::is_an_id(&other.id) {
                self.tokens.delete(&other.id).map_err(not_kept)?;
            }
        }
        self.tokens
            .set(&account.id, token.expose())
            .map_err(not_kept)?;
        let accounts = Accounts {
            accounts: vec![account.clone()],
        };
        store::write(&self.path, &accounts).inspect_err(|_| {
            // The file is the reason that counts.
            let _ = self.tokens.delete(&account.id);
        })
    }

    /// Deletes the token of an account.
    pub fn forget_token(&self, id: &str) -> Result<()> {
        self.tokens
            .delete(id)
            .map_err(|error| failed(say("sign-in.not-signed-out"), "delete", &error))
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
