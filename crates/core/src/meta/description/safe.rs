//! Names and addresses in a description are the words of somebody else. Before one becomes the name of
//! a file or a folder, or a server that the launcher asks, it is looked at here.

use reqwest::Url;

use crate::signs::is_unseen;

/// Longer than any name of Mojang, and short enough for a path on Windows.
const LONGEST_NAME: usize = 100;

/// The longest name of a file that Windows takes, less room for an ending such as `.disabled`.
const LONGEST_FILE_NAME: usize = 240;

/// The names that Windows keeps for devices, whatever comes after a dot.
const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

/// Whether a text can be the name of one file or folder, as the ID of a version becomes one. Mojang has
/// IDs with spaces in them, such as "1.14 Pre-Release 5".
pub(crate) fn is_name(text: &str) -> bool {
    let plain =
        |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '.' | '_' | '+' | '-' | ' ');
    // Windows drops a dot or a space at the end, and `.` and `..` are other folders.
    let at_an_end = |sign: char| matches!(sign, '.' | ' ');
    !text.is_empty()
        && text.len() <= LONGEST_NAME
        && text.chars().all(plain)
        && !text.starts_with(at_an_end)
        && !text.ends_with(at_an_end)
        && !is_device(text)
}

/// Whether a text can be one part of a path that a description gives: a name without a space.
pub(crate) fn is_part(text: &str) -> bool {
    is_name(text) && !text.contains(' ')
}

/// Whether a text is a path below a folder, with `/` between its parts, as Maven writes one.
pub(crate) fn is_path(text: &str) -> bool {
    text.split('/').all(is_part)
}

/// The same for names that may have spaces in them, as those of a few assets do.
pub(crate) fn is_path_with_spaces(text: &str) -> bool {
    text.split('/').all(is_name)
}

/// Whether a text can be the name of a file that a player made or uploaded, which may have any letters and
/// signs that Windows takes, and that the player can see: a name with others can look like another one.
pub(crate) fn is_file_name(text: &str) -> bool {
    let refused = |sign: char| {
        is_unseen(sign) || matches!(sign, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    };
    // Windows drops a dot or a space at the end, and `.` and `..` are other folders.
    !text.is_empty()
        && text.encode_utf16().count() <= LONGEST_FILE_NAME
        && !text.contains(refused)
        && !text.ends_with(['.', ' '])
        && !is_device(text)
}

pub(crate) fn is_device(name: &str) -> bool {
    let before_the_dot = name.split('.').next().unwrap_or(name).trim_end();
    let upper = before_the_dot.to_ascii_uppercase();
    DEVICES.contains(&&*upper)
        || NUMBERED_DEVICES.iter().any(|device| {
            let number = upper.strip_prefix(device);
            // Windows takes the small raised digits for digits here.
            let is_number = |sign: char| sign.is_ascii_digit() || matches!(sign, '¹' | '²' | '³');
            number.is_some_and(|number| {
                let mut signs = number.chars();
                signs.next().is_some_and(is_number) && signs.next().is_none()
            })
        })
}

/// A SHA-1 as 40 hexadecimal digits, in small letters.
pub(crate) fn sha1(text: &str) -> Option<String> {
    let fits = text.len() == 40 && text.bytes().all(|digit| digit.is_ascii_hexdigit());
    fits.then(|| text.to_ascii_lowercase())
}

/// Whether an address is on one of these servers. The network decides about the rest of it, such as
/// that it is https.
pub(crate) fn comes_from(address: &str, hosts: &[String]) -> bool {
    let url = Url::parse(address).ok();
    let host = url.as_ref().and_then(Url::host_str);
    host.is_some_and(|host| hosts.iter().any(|known| known == host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_may_have_any_name_that_windows_takes() {
        for name in [
            "sodium-fabric-0.9.4+mc26.4.jar",
            "[1.21] Mod Menu (Fabric) v2.jar",
            "Dörfer & Städte §r.zip",
            "com²5.zip",
        ] {
            assert!(is_file_name(name), "{name}");
        }
        let long = "a".repeat(241);
        for name in [
            "",
            ".",
            "..",
            "../a.jar",
            "a\\b.jar",
            "C:a.jar",
            "a.jar:hidden",
            "a.jar.",
            "a.jar ",
            "con.jar",
            "a\0.jar",
            "a\n.jar",
            "a?.jar",
            "COM\u{b9}.jar",
            "conin$",
            "a\u{202e}raj.jar",
            "a\u{200b}.jar",
            &long,
        ] {
            assert!(!is_file_name(name), "{name:?}");
        }
    }

    #[test]
    fn the_ids_of_mojang_are_names() {
        for id in [
            "26.4.1",
            "1.8.9",
            "1.14 Pre-Release 5",
            "3D Shareware v1.34",
            "23w13a_or_b",
            &"a".repeat(100),
            "1.RV-Pre1",
            "b1.8.1",
            "rd-132211",
            "fabric-loader-0.20.1-26.4.1",
            "0.17.5+mixin.0.8.7",
        ] {
            assert!(is_name(id), "{id}");
        }
    }

    #[test]
    fn what_could_leave_its_folder_or_confuse_windows_is_no_name() {
        let long = "a".repeat(101);
        for text in [
            "",
            ".",
            "..",
            "../26.4.1",
            "a/b",
            "a\\b",
            "C:",
            "a:b",
            " 26.4.1",
            "26.4.1 ",
            "26.4.1.",
            ".hidden",
            "nul",
            "NUL.json",
            "con",
            "prn.log",
            "Com1",
            "com0",
            "LPT0",
            "lpt9.txt",
            "aux .json",
            "26.4\n1",
            "26.4\u{0}1",
            "vérsion",
            "a*",
            "a?",
            "a|b",
            "a\"b",
            "a<b",
            "%2e%2e",
            &long,
        ] {
            assert!(!is_name(text), "{text:?}");
        }
        // Only the device itself is kept, not every name that begins like it.
        for text in ["console", "com10", "come", "compat", "nullable", "lpt"] {
            assert!(is_name(text), "{text:?}");
        }
    }

    #[test]
    fn a_part_of_a_path_has_no_space_and_a_path_only_such_parts() {
        assert!(is_part("lwjgl-3.3.3-natives-windows.jar"));
        assert!(!is_part("1.14 Pre-Release 5"));

        assert!(is_path("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar"));
        for path in [
            "",
            "/org/lwjgl.jar",
            "org//lwjgl.jar",
            "org/lwjgl/",
            "org/../../lwjgl.jar",
            "org\\lwjgl.jar",
            "C:/lwjgl.jar",
            "org/./lwjgl.jar",
            "org/nul/lwjgl.jar",
            "org/lw jgl/lwjgl.jar",
        ] {
            assert!(!is_path(path), "{path:?}");
        }
    }

    #[test]
    fn a_sha1_has_forty_digits_and_is_kept_in_small_letters() {
        let digits = "2E78CCD27D8B41F8450BA452A9D47689EE544578";
        assert_eq!(sha1(digits).unwrap(), digits.to_lowercase());
        for text in [
            "",
            "2e78",
            &digits[1..],
            &format!("{digits}0"),
            &"g".repeat(40),
        ] {
            assert_eq!(sha1(text), None, "{text:?}");
        }
        // Forty signs that are not forty bytes.
        assert_eq!(sha1(&"é".repeat(20)), None);
    }

    #[test]
    fn an_address_counts_by_the_server_it_really_goes_to() {
        let hosts = ["libraries.minecraft.net".to_owned(), "127.0.0.1".to_owned()];
        for address in [
            "https://libraries.minecraft.net/a.jar",
            "https://LIBRARIES.minecraft.net:443/a.jar",
            "http://127.0.0.1:4321/a.jar",
        ] {
            assert!(comes_from(address, &hosts), "{address}");
        }
        for address in [
            "https://example.org/a.jar",
            "https://libraries.minecraft.net.example.org/a.jar",
            "https://example.org/libraries.minecraft.net/a.jar",
            "https://libraries.minecraft.net@example.org/a.jar",
            "https://example.org#libraries.minecraft.net",
            "https://evil-libraries.minecraft.net/a.jar",
            "https://minecraft.net/a.jar",
            "libraries.minecraft.net/a.jar",
            "",
        ] {
            assert!(!comes_from(address, &hosts), "{address}");
        }
    }
}
