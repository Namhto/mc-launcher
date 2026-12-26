//! The credential store of the system, the only place outside the memory where a token may be. On
//! Windows it is the Credential Manager; macOS and Linux come with story E25-3.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

/// Keeps one secret for each account. A missing one is no error. What an error says goes into the log,
/// so it never holds a piece of the secret.
pub trait CredentialStore: Send + Sync {
    fn set(&self, account: &str, secret: &str) -> io::Result<()>;
    fn get(&self, account: &str) -> io::Result<Option<String>>;
    fn delete(&self, account: &str) -> io::Result<()>;
}

/// The one of the system. `service` is the name of the program that the entries belong to.
pub fn of_the_system(service: &str) -> Arc<dyn CredentialStore> {
    Arc::new(OfTheSystem {
        service: service.to_owned(),
    })
}

struct OfTheSystem {
    service: String,
}

/// How often a change is made before it counts as failed, and how long it has to hold.
#[cfg(windows)]
const TRIES: u32 = 10;
#[cfg(windows)]
const PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

#[cfg(windows)]
impl OfTheSystem {
    fn entry(&self, account: &str) -> io::Result<keyring_core::Entry> {
        use keyring_core::api::CredentialStoreApi;

        // On this computer only, like the data folder. By itself it would go along with the profile of
        // the user to the other computers of a company.
        let here = HashMap::from([("persistence", "Local")]);
        windows_native_keyring_store::Store::new()
            .and_then(|store| store.build(&self.service, account, Some(&here)))
            .map_err(io::Error::other)
    }
}

/// Makes a change until it holds. Windows says that a change has worked and takes it back a moment later
/// when another entry, of any program, was changed at the same time.
#[cfg(windows)]
fn until_it_holds(
    change: impl Fn() -> io::Result<()>,
    read: impl Fn() -> io::Result<Option<String>>,
    wanted: Option<&str>,
) -> io::Result<()> {
    static ONE_CHANGE: Mutex<()> = Mutex::new(());
    let _alone = ONE_CHANGE.lock().unwrap_or_else(PoisonError::into_inner);
    for _ in 0..TRIES {
        change()?;
        std::thread::sleep(PAUSE);
        if read()?.as_deref() == wanted {
            return Ok(());
        }
    }
    Err(io::Error::other("the change was lost each time"))
}

#[cfg(windows)]
impl CredentialStore for OfTheSystem {
    fn set(&self, account: &str, secret: &str) -> io::Result<()> {
        // As bytes. As a password it would be stored in UTF-16, and only half as long a one fits.
        until_it_holds(
            || {
                self.entry(account)?
                    .set_secret(secret.as_bytes())
                    .map_err(io::Error::other)
            },
            || self.get(account),
            Some(secret),
        )
    }

    fn get(&self, account: &str) -> io::Result<Option<String>> {
        match self.entry(account)?.get_secret() {
            Ok(secret) => String::from_utf8(secret)
                .map(Some)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the entry is not a text")),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn delete(&self, account: &str) -> io::Result<()> {
        until_it_holds(
            || match self.entry(account)?.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
                Err(error) => Err(io::Error::other(error)),
            },
            || self.get(account),
            None,
        )
    }
}

#[cfg(not(windows))]
impl CredentialStore for OfTheSystem {
    fn set(&self, _account: &str, _secret: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn get(&self, _account: &str) -> io::Result<Option<String>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn delete(&self, _account: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// One that ends with the program, for a core that has none of the system.
#[derive(Default)]
pub struct InMemory(Mutex<HashMap<String, String>>);

impl CredentialStore for InMemory {
    fn set(&self, account: &str, secret: &str) -> io::Result<()> {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, account: &str) -> io::Result<Option<String>> {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(entries.get(account).cloned())
    }

    fn delete(&self, account: &str) -> io::Result<()> {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.remove(account);
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// Entries of this test alone, in the real Credential Manager. They are gone when it ends.
    struct Trial(OfTheSystem);

    impl Trial {
        fn new(test: &str) -> Self {
            let service = format!("mc-launcher-test-{test}-{}", std::process::id());
            Self(OfTheSystem { service })
        }
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            for account in ["one", "two"] {
                let _ = self.0.delete(account);
            }
        }
    }

    #[test]
    fn windows_keeps_a_secret_for_each_account_until_it_is_deleted() {
        let trial = Trial::new("keeps");
        let store = &trial.0;
        assert_eq!(store.get("one").unwrap(), None);

        store.set("one", "first").unwrap();
        store.set("two", "other").unwrap();
        store.set("one", "second").unwrap();

        // Read by a store of its own, as after a restart.
        let again = of_the_system(&store.service);
        assert_eq!(again.get("one").unwrap().as_deref(), Some("second"));
        assert_eq!(again.get("two").unwrap().as_deref(), Some("other"));
        again.delete("one").unwrap();
        assert_eq!(store.get("one").unwrap(), None);
        assert_eq!(store.get("two").unwrap().as_deref(), Some("other"));
        // It is gone already, which is what was asked for.
        store.delete("one").unwrap();
    }

    #[test]
    fn a_change_that_is_lost_is_made_again_and_not_for_ever() {
        let made = Cell::new(0);
        let change = || {
            made.set(made.get() + 1);
            Ok(())
        };

        // It is there after the third time only.
        let read = || Ok((made.get() == 3).then(|| "new".to_owned()));
        until_it_holds(change, read, Some("new")).unwrap();
        assert_eq!(made.get(), 3);
        made.set(0);
        let read = || Ok((made.get() < 2).then(|| "old".to_owned()));
        until_it_holds(change, read, None).unwrap();
        assert_eq!(made.get(), 2);

        made.set(0);
        let lost = until_it_holds(change, || Ok(Some("old".into())), Some("new")).unwrap_err();
        assert_eq!(lost.to_string(), "the change was lost each time");
        assert_eq!(made.get(), TRIES);
    }

    #[test]
    fn one_change_waits_for_the_other() {
        let under_way = AtomicBool::new(false);
        let one_after_the_other = || {
            let change = || {
                assert!(!under_way.swap(true, Ordering::SeqCst));
                Ok(())
            };
            let read = || Ok(under_way.swap(false, Ordering::SeqCst).then(String::new));
            until_it_holds(change, read, Some("")).unwrap();
        };

        std::thread::scope(|threads| {
            for _ in 0..3 {
                threads.spawn(one_after_the_other);
            }
        });
    }

    #[test]
    fn the_entry_stays_on_this_computer() {
        let trial = Trial::new("stays");
        trial.0.set("one", "secret").unwrap();

        let attributes = trial.0.entry("one").unwrap().get_attributes().unwrap();

        assert_eq!(attributes["persistence"], "Local");
        assert_eq!(attributes["username"], "one");
    }

    #[test]
    fn a_long_token_fits_and_one_that_is_too_long_is_refused_without_being_named() {
        let trial = Trial::new("long");
        let long = "x".repeat(2560);

        trial.0.set("one", &long).unwrap();
        let refused = trial.0.set("two", &format!("{long}y")).unwrap_err();

        assert_eq!(trial.0.get("one").unwrap(), Some(long));
        assert!(!refused.to_string().contains("xx"), "{refused}");
        assert_eq!(trial.0.get("two").unwrap(), None);
    }
}
