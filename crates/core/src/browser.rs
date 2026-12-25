//! The player's browser: the only way an address leaves the launcher. The window itself never goes to
//! another page (see `navigation.rs` of the app).

use std::io;

use crate::error::{Error, ErrorCode, Result};
use crate::net::address;
use crate::text::say;

/// Hands an address to the browser. The app has one that asks the system, and a test has one that
/// writes down what it got.
pub type Opener = Box<dyn Fn(&str) -> io::Result<()> + Send + Sync>;

pub(crate) struct Browser {
    open: Opener,
    local_http: bool,
}

impl Browser {
    /// `local_http` allows plain http to this computer, where the tests have their servers.
    pub fn new(open: Opener, local_http: bool) -> Self {
        Self { open, local_http }
    }

    /// Opens an address in the player's browser. The system starts a program for whatever it is given,
    /// so only a web address gets there, written anew from what was read. The address is not part of
    /// the error, because the one of the sign-in holds values that belong to one player. This can take
    /// a moment.
    pub fn open(&self, address: &str) -> Result<()> {
        let address = address::for_the_browser(address, self.local_http)?;
        (self.open)(&address).map_err(|error| {
            Error::new(
                ErrorCode::Unavailable,
                say("browser.not-opened"),
                format!("the system could not open an address: {error}"),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn a_web_address_is_opened_and_anything_else_is_not() {
        let opened = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&opened);
        let browser = Browser::new(
            Box::new(move |address| {
                seen.lock().unwrap().push(address.to_owned());
                Ok(())
            }),
            false,
        );

        browser.open("https://modrinth.com/mod/sodium").unwrap();
        let refused = browser.open("file:///C:/Windows/explorer.exe").unwrap_err();

        assert_eq!(refused.code, ErrorCode::InvalidInput);
        assert_eq!(*opened.lock().unwrap(), ["https://modrinth.com/mod/sodium"]);
    }

    #[test]
    fn a_browser_that_does_not_open_is_said_without_the_address() {
        let browser = Browser::new(Box::new(|_| Err(io::Error::other("no program"))), false);

        let error = browser.open("https://a.example/?state=abc").unwrap_err();

        assert!(error.message.contains("your browser"), "{error}");
        assert!(error.detail.contains("no program"), "{error}");
        assert!(!error.detail.contains("a.example"), "{error}");
    }
}
