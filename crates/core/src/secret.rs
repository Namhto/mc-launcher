//! What nobody may read in a log, a message or a file.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use getrandom::fill as draw;

/// A token, a code, or another secret of the sign-in. It is in memory only. It has no way into a log, a
/// file or the UI by accident: `Debug` hides it, and there is neither `Display` nor `Serialize`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// 32 bytes from the random source of the system, in 43 signs that an address may hold as they are.
    pub fn by_lot() -> Self {
        let mut bytes = [0; 32];
        draw(&mut bytes).expect("the system has a random source");
        Self(URL_SAFE_NO_PAD.encode(bytes))
    }

    /// The secret itself, for the request that needs it and for nothing else.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[secret]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_does_not_show_itself() {
        assert_eq!(format!("{:?}", Some(Secret::new("abc"))), "Some([secret])");
    }

    #[test]
    fn each_draw_is_another_one_and_fits_into_an_address() {
        let (one, two) = (Secret::by_lot(), Secret::by_lot());

        assert_ne!(one, two);
        assert_eq!(one.expose().len(), 43);
        assert!(
            one.expose()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }
}
