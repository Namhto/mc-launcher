//! Which signs of a text nobody can see.

/// Signs that a person cannot see and that change what they read: they steer the output, join the others,
/// or turn the direction in which these go. A name with one can look like another name.
pub(crate) fn is_unseen(sign: char) -> bool {
    sign.is_control()
        || matches!(sign, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// The words of somebody else, without the signs that nobody can see.
pub(crate) fn without_unseen(text: &str) -> String {
    text.chars().filter(|sign| !is_unseen(*sign)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_that_nobody_can_see_is_known() {
        for sign in [
            '\0', '\t', '\n', '\u{1b}', '\u{85}', '\u{ad}', '\u{61c}', '\u{200b}', '\u{200d}',
            '\u{200f}', '\u{2028}', '\u{2029}', '\u{202e}', '\u{2060}', '\u{2066}', '\u{206f}',
            '\u{feff}',
        ] {
            assert!(is_unseen(sign), "{sign:?}");
        }
        for sign in [
            ' ', 'a', 'é', '§', '字', 'ا', '\u{a0}', '\u{2027}', '\u{202f}', '😀',
        ] {
            assert!(!is_unseen(sign), "{sign:?}");
        }
    }
}
