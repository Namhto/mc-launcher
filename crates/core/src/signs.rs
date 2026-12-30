//! Which signs of a text nobody can see.

/// Signs that a person cannot see and that change what they read: they steer the output, join the others,
/// or turn the direction in which these go. A name with one can look like another name.
pub(crate) fn is_unseen(sign: char) -> bool {
    sign.is_control()
        || matches!(sign, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// The words of somebody else on one line, without the signs that nobody can see. A line break and any other
/// white space is one space.
pub(crate) fn on_one_line(text: &str) -> String {
    let words = text.split_whitespace().map(|word| {
        let seen = word.chars().filter(|sign| !is_unseen(*sign));
        seen.collect::<String>()
    });
    let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// The text as the game shows it: a sign of paragraph and the one after it only say how it is drawn.
pub(crate) fn without_colours(text: &str) -> String {
    let mut signs = text.chars();
    let mut plain = String::with_capacity(text.len());
    while let Some(sign) = signs.next() {
        if sign == '§' {
            signs.next();
        } else {
            plain.push(sign);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_says_how_a_text_is_drawn_is_not_shown() {
        assert_eq!(without_colours("§6Fancy§r pack"), "Fancy pack");
        assert_eq!(without_colours("plain§"), "plain");
    }

    #[test]
    fn the_words_of_somebody_else_stay_apart_on_one_line() {
        let text = " in-game!\n\nWith\tsel\u{200b}ections, \u{202e} and\u{7}\r\nmore ";
        assert_eq!(on_one_line(text), "in-game! With selections, and more");
        assert_eq!(on_one_line("\u{200b}\n"), "");
    }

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
