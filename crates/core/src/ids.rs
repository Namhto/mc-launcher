//! The IDs of what the player names: each is the name of a file or of a folder on every system.

use icu_normalizer::DecomposingNormalizer;

use crate::meta::description::is_device;

/// How many signs of a name go into the ID. Windows has little room for a path, and the game makes long
/// ones below the folder of an instance.
pub(crate) const LONGEST_ID: usize = 40;

/// How many things of one name there can be.
const MOST_OF_ONE_NAME: usize = 1000;

/// The IDs that something of this name can have, best first. The second one of a name gets a number: `survival-2`.
pub(crate) fn ids(name: &str, unnamed: &str) -> impl Iterator<Item = String> + use<> {
    let plain = id_of(name, unnamed);
    // Windows keeps a few names for devices, such as `con`. With a number they are free.
    let first = if is_device(&plain) { 2 } else { 1 };
    (first..=MOST_OF_ONE_NAME).map(move |number| match number {
        1 => plain.clone(),
        _ => format!("{plain}-{number}"),
    })
}

/// The ID for a name: its letters and digits in small, with hyphens between the words. A letter loses its
/// accent, and one that is a letter of its own gets the plain ones that it is written with elsewhere.
/// Of a script without plain letters nothing is left but a hyphen between two words. Without anything
/// that could go into one it is `unnamed`.
pub(crate) fn id_of(name: &str, unnamed: &str) -> String {
    let mut id = String::new();
    let apart = DecomposingNormalizer::new_nfkd()
        .normalize(name)
        .to_lowercase();
    for sign in apart.chars() {
        if id.len() >= LONGEST_ID {
            break;
        }
        match sign {
            'a'..='z' | '0'..='9' => id.push(sign),
            // The accents stand after their letters now.
            '\u{300}'..='\u{36f}' => {}
            'ß' => id.push_str("ss"),
            'æ' => id.push_str("ae"),
            'œ' => id.push_str("oe"),
            'þ' => id.push_str("th"),
            'ø' => id.push('o'),
            'ł' => id.push('l'),
            'đ' | 'ð' => id.push('d'),
            'ı' => id.push('i'),
            // Of an apostrophe nothing stays: "Tom's world" is `toms-world`.
            '\'' | '’' => {}
            _ if id.is_empty() || id.ends_with('-') => {}
            _ => id.push('-'),
        }
    }
    // The last one may have been two letters.
    id.truncate(LONGEST_ID);
    let id = id.trim_end_matches('-');
    if id.is_empty() { unnamed } else { id }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_made_of_the_plain_letters_and_digits_of_the_name() {
        for (name, id) in [
            ("Vanilla 26.4.1", "vanilla-26-4-1"),
            ("Été à la forêt", "ete-a-la-foret"),
            ("Tom's  world!!", "toms-world"),
            ("../../evil", "evil"),
            ("C:\\Windows", "c-windows"),
            ("--- a ---", "a"),
            ("İstanbul", "istanbul"),
            ("①②", "12"),
            ("Søren", "soren"),
            ("Łódź Straße", "lodz-strasse"),
            ("Æther", "aether"),
            ("世界", "instance"),
            ("...", "instance"),
        ] {
            assert_eq!(id_of(name, "instance"), id, "{name}");
        }
        let long = id_of(&"abc ".repeat(15), "instance");
        assert_eq!(long.len(), 39);
        assert!(long.ends_with("abc"), "{long}");
        assert_eq!(
            id_of(&format!("a{}", "ß".repeat(30)), "instance").len(),
            LONGEST_ID
        );
    }
}
