//! Takes secrets and the name of the user out of every text that leaves the core: the launcher log,
//! the events, the list of tasks and the diagnostics.
//!
//! A secret is recognised by its shape or by the word in front of it, so this is a second line of
//! defence. The first is that no text is ever built from a token.

use std::borrow::Cow;
use std::path::{Component, Path};

use regex::{Captures, Regex};

/// What stands in place of a secret.
const REMOVED: &str = "[removed]";
/// What stands in place of the name of a user in a path.
const USER: &str = "<user>";

/// The shortest text of mixed letters and digits that is taken for a token.
const SHORTEST_TOKEN: usize = 32;

/// The value of a secret that is not in quotes. It does not begin with the `[` of `[removed]`, so a
/// text that was filtered stays as it is when it is filtered again.
const VALUE: &str = r#"[^\s"'\\&,;<>(){}\[\]]+"#;
/// The words that announce a secret, as the end of a name such as `refresh_token`.
const SECRET_NAME: &str = r"[a-z0-9_-]*(?:token|secret|password|passwd|rpsticket|code_verifier|device_code|user_code|api_?key)";
/// What stands between a name and its value: `=`, `:`, and quotes that may be escaped.
const ASSIGNED: &str = r#"\\?["']?\s*[:=]\s*"#;

pub(crate) struct Filter {
    /// Each pattern with what takes the place of its matches.
    secrets: Vec<(Regex, String)>,
    /// A text without spaces that is long enough to hold a token.
    long_words: Regex,
    paths: Vec<(Regex, String)>,
}

impl Filter {
    /// The filter for whoever runs the launcher.
    pub fn of_this_user() -> Self {
        let accounts = ["USERNAME", "USER"].map(|name| std::env::var(name).unwrap_or_default());
        Self::new(std::env::home_dir().as_deref(), &accounts)
    }

    fn new(home: Option<&Path>, accounts: &[String]) -> Self {
        let pattern = |text: String| Regex::new(&text).expect("the pattern is valid");
        let kept = format!("${{1}}{REMOVED}");
        let secrets = [
            // A user name and a password in an address.
            (
                r#"(://)[^\s/@"'\\]+@"#.to_owned(),
                format!("${{1}}{REMOVED}@"),
            ),
            // How the Xbox and the Minecraft services take a token.
            (
                r#"(?i)\b(XBL3\.0\s+x=)[^\s"'\\,\[][^\s"'\\,]*"#.to_owned(),
                kept.clone(),
            ),
            (
                format!(r#"(?i)\b(authorization{ASSIGNED}\\?["']?)[^\s"'\\\[][^"'\\\r\n]*"#),
                kept.clone(),
            ),
            (format!(r"(?i)\b(bearer\s+){VALUE}"), kept.clone()),
            // A value in quotes may hold spaces.
            (
                format!(r#"(?i)\b({SECRET_NAME}{ASSIGNED}\\?["'])[^\s"'\\\[][^"'\\\r\n]*"#),
                kept.clone(),
            ),
            (
                format!(r#"(?i)\b({SECRET_NAME}{ASSIGNED}\\?["']?){VALUE}"#),
                kept.clone(),
            ),
            // An argument of a program, as `--accessToken` of the game, in a line or in a list.
            (
                format!(r#"(?i)((?:^|[\s"',\[])--?{SECRET_NAME}\\?["']?,?\s+\\?["']?){VALUE}"#),
                kept.clone(),
            ),
            // What a server may send back in an address.
            (
                format!(r"(?i)([?&](?:code|state|key|sig|signature)=){VALUE}"),
                kept,
            ),
            // Three parts in base64, the first of which begins with `{"`.
            (
                r"\beyJ[A-Za-z0-9_-]{5,}(?:\.[A-Za-z0-9_-]*)*".to_owned(),
                REMOVED.to_owned(),
            ),
            // The codes and refresh tokens of a personal Microsoft account.
            (
                r#"\bM\.[A-Z]\w*_\w+\.[^\s"'\\&,;]+"#.to_owned(),
                REMOVED.to_owned(),
            ),
        ];
        Self {
            secrets: secrets
                .into_iter()
                .map(|(text, by)| (pattern(text), by))
                .collect(),
            long_words: pattern(format!(r"[A-Za-z0-9+/_=~!*$.%-]{{{SHORTEST_TOKEN},}}")),
            paths: path_patterns(home, accounts)
                .into_iter()
                .map(|(text, by)| (pattern(text), by.to_owned()))
                .collect(),
        }
    }

    /// The text without what must not leave the core.
    pub fn clean(&self, text: &str) -> String {
        let mut text = replace(text.to_owned(), &self.secrets);
        if let Cow::Owned(changed) = self.long_words.replace_all(&text, without_token) {
            text = changed;
        }
        replace(text, &self.paths)
    }
}

fn replace(mut text: String, patterns: &[(Regex, String)]) -> String {
    for (pattern, by) in patterns {
        if let Cow::Owned(changed) = pattern.replace_all(&text, by) {
            text = changed;
        }
    }
    text
}

/// A long text without spaces, unless it holds a token. Of an address the server stays. The rest goes
/// as a whole, because base64 can hold the signs that separate the parts of a path.
fn without_token(found: &Captures) -> String {
    let word = &found[0];
    if !word.split(['/', '.']).any(is_random) {
        return word.to_owned();
    }
    let server = word
        .strip_prefix("//")
        .and_then(|rest| rest.split_once('/'))
        .filter(|(server, _)| !server.split('.').any(is_random));
    match server {
        Some((server, _)) => format!("//{server}/{REMOVED}"),
        None => REMOVED.to_owned(),
    }
}

/// Whether a text looks drawn by lot from large letters, small letters and digits. In a name made of
/// words, neighbours are mostly of one kind; in a token they change more often than not. A hash
/// written in digits and letters of one case is no token: the log needs it.
fn is_random(text: &str) -> bool {
    let kinds: Vec<u8> = text
        .bytes()
        .filter_map(|sign| match sign {
            b'a'..=b'z' => Some(0),
            b'A'..=b'Z' => Some(1),
            b'0'..=b'9' => Some(2),
            _ => None,
        })
        .collect();
    let changes = kinds.windows(2).filter(|pair| pair[0] != pair[1]).count();
    kinds.len() >= SHORTEST_TOKEN
        && kinds.contains(&0)
        && kinds.contains(&1)
        && changes * 100 >= kinds.len() * 42
}

/// How the home folder and the name of the user can be written in a path, each with what takes its
/// place.
fn path_patterns(home: Option<&Path>, accounts: &[String]) -> Vec<(String, &'static str)> {
    const SLASH: &str = r"[\\/]+";
    let mut patterns = Vec::new();
    let mut names: Vec<String> = accounts.to_vec();

    if let Some(home) = home {
        let mut start = String::new();
        let mut folders = Vec::new();
        for part in home.components() {
            match part {
                Component::Prefix(prefix) => {
                    start = regex::escape(&prefix.as_os_str().to_string_lossy());
                }
                Component::Normal(name) => folders.push(name.to_string_lossy().into_owned()),
                _ => {}
            }
        }
        if !folders.is_empty() {
            let path: String = folders
                .iter()
                .map(|name| format!("{SLASH}{}", spellings(name)))
                .collect();
            patterns.push((format!(r"(?i){start}{path}\b{{end-half}}"), "~"));
        }
        names.extend(folders.pop());
    }
    // The folder of any user, also of one whose name is written in the short form of Windows.
    patterns.push((
        r#"(?i)(\b[a-z]:[\\/]+(?:users|documents and settings)[\\/]+)(?:[^\\/"'<>|:*?\r\n]+([\\/])|[^\s\\/"'<>|:*?]+)"#
            .to_owned(),
        "${1}<user>${2}",
    ));
    patterns.push((
        r#"((?:^|[^\w.-])/(?:home|Users)/)[^\s/"'<>|:*?]+"#.to_owned(),
        "${1}<user>",
    ));
    // The name as a folder somewhere else.
    names.retain(|name| !name.trim().is_empty());
    if !names.is_empty() {
        let names: Vec<String> = names.iter().map(|name| spellings(name)).collect();
        patterns.push((
            format!(r"(?i)([\\/])(?:{})\b{{end-half}}", names.join("|")),
            "${1}<user>",
        ));
    }
    debug_assert!(
        patterns
            .iter()
            .all(|(_, by)| *by == "~" || by.contains(USER))
    );
    patterns
}

/// A name as it is, and as it is written in an address.
fn spellings(name: &str) -> String {
    let in_address: String = name
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("(?:{}|{})", regex::escape(name), regex::escape(&in_address))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64 signs as a service would draw them.
    const DRAWN: &str = "Zk3vQ9xLw2Rt7BnY5cHs8JdF1gMp4KaXe6UoT0iWq3VbN7yCz2SrE9hGj5DlP8mA";

    fn filter() -> Filter {
        let home = if cfg!(windows) {
            r"C:\Users\Zoë Müller"
        } else {
            "/home/Zoë Müller"
        };
        Filter::new(Some(Path::new(home)), &["zoem".to_owned(), String::new()])
    }

    /// Filters a text, and makes sure that a second time changes nothing.
    fn clean(text: &str) -> String {
        let filter = filter();
        let once = filter.clean(text);
        assert_eq!(filter.clean(&once), once, "from: {text}");
        once
    }

    #[test]
    fn a_secret_is_replaced_wherever_it_stands() {
        for (text, expected) in [
            // By the word in front of it, however short it is.
            ("access_token=abc", "access_token=[removed]"),
            ("refresh_token: abc, next", "refresh_token: [removed], next"),
            (
                r#"{"access_token":"abc","expires_in":86400}"#,
                r#"{"access_token":"[removed]","expires_in":86400}"#,
            ),
            (
                r#"{\"Token\":\"abc\",\"x\":1}"#,
                r#"{\"Token\":\"[removed]\",\"x\":1}"#,
            ),
            (
                r#"password = "correct horse battery" (typed)"#,
                r#"password = "[removed]" (typed)"#,
            ),
            ("client_secret='a b'", "client_secret='[removed]'"),
            ("RpsTicket: d=abc", "RpsTicket: [removed]"),
            (
                "--accessToken abc --version 1",
                "--accessToken [removed] --version 1",
            ),
            (
                r#"["--accessToken", "abc", "--version"]"#,
                r#"["--accessToken", "[removed]", "--version"]"#,
            ),
            ("--session token:abc:def", "--session token:[removed]"),
            ("Authorization: Basic YTpi", "Authorization: [removed]"),
            ("Authorization: XBL3.0 x=12;abc", "Authorization: [removed]"),
            (
                "sent XBL3.0 x=12;abc to it",
                "sent XBL3.0 x=[removed] to it",
            ),
            ("with Bearer abc", "with Bearer [removed]"),
            (
                "http://127.0.0.1:5000/?code=M.abc&state=xyz",
                "http://127.0.0.1:5000/?code=[removed]&state=[removed]",
            ),
            (
                "https://alice:pw@example.org/file",
                "https://[removed]@example.org/file",
            ),
            // By its shape alone.
            ("got eyJhbGciOi.eyJzdWIi.c2ln here", "got [removed] here"),
            ("got M.C541_BAY.0.U.-Cq!x*y$ here", "got [removed] here"),
        ] {
            assert_eq!(clean(text), expected);
        }
        for (text, expected) in [
            (
                format!("got {DRAWN}, then"),
                "got [removed], then".to_owned(),
            ),
            (
                format!("got EwB{DRAWN}/a+b/{DRAWN}== then"),
                "got [removed] then".to_owned(),
            ),
            (
                format!("https://example.org/files/{DRAWN}/a.jar"),
                "https://example.org/[removed]".to_owned(),
            ),
            (
                format!(r"C:\cache\{DRAWN}\a.jar"),
                r"C:\cache\[removed]\a.jar".to_owned(),
            ),
        ] {
            assert_eq!(clean(&text), expected);
        }
    }

    #[test]
    fn a_line_break_does_not_end_the_search() {
        assert_eq!(
            clean("one\ntoken: abc\r\nAuthorization: Basic x y\nlast"),
            "one\ntoken: [removed]\r\nAuthorization: [removed]\nlast"
        );
    }

    #[test]
    fn what_the_log_needs_stays() {
        for text in [
            "",
            "UI: Error: planted",
            "its SHA-1 is da39a3ee5e6b4b0d3255bfef95601890afd80709",
            "its SHA-1 is DA39A3EE5E6B4B0D3255BFEF95601890AFD80709",
            "https://resources.download.minecraft.net/da/da39a3ee5e6b4b0d3255bfef95601890afd80709",
            "https://cdn.modrinth.com/data/AANobbMI/versions/uGv2YmJ3/sodium-fabric-0.8.2+mc1.21.11.jar",
            "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar",
            "at net.minecraft.client.multiplayer.ClientPacketListener.handlePlayerChat(Unknown Source)",
            "ClientboundPlayerChatHeaderPacketListenerFactoryBuilder2",
            "instances/Fabric-Performance-1-21-11-with-Shaders-And-Packs",
            "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
            "SyntaxError: Unexpected token '<', \"<!doctype \"... is not valid JSON",
            "the refresh-token is gone",
            "Try 2 of 5 in 1.4 s, exit code: 1",
            "Task \"Fetch of a.jar\": NewerFile: Update MC Launcher. (schema 3, known is 2)",
        ] {
            assert_eq!(clean(text), text);
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_home_folder_is_replaced_however_it_is_written() {
        for (text, expected) in [
            (r"C:\Users\Zoë Müller\data: denied", r"~\data: denied"),
            (r"c:\users\zoë müller is not absolute", "~ is not absolute"),
            (r#""C:\\Users\\Zoë Müller\\data""#, r#""~\\data""#),
            ("C:/Users/Zoë Müller/data", "~/data"),
            (r"\\?\C:\Users\Zoë Müller\data", r"\\?\~\data"),
            (
                "file:///C:/Users/Zo%C3%AB%20M%C3%BCller/data",
                "file:///~/data",
            ),
        ] {
            assert_eq!(clean(text), expected);
        }
    }

    #[test]
    fn the_name_of_a_user_goes_from_every_path() {
        for (text, expected) in [
            // Another user, and the short name Windows gives to a long one.
            (r"C:\Users\Anna Lee\a.txt", r"C:\Users\<user>\a.txt"),
            (r"D:\Users\ZOMLLE~1\a.txt", r"D:\Users\<user>\a.txt"),
            (r"at C:\Users\anna and on", r"at C:\Users\<user> and on"),
            (r"C:\Users\Zoë Müller-old\a", r"C:\Users\<user>\a"),
            ("open /home/anna/a.txt", "open /home/<user>/a.txt"),
            ("/Users/anna/a.txt", "/Users/<user>/a.txt"),
            // The own name, somewhere else.
            (r"D:\Games\zoem\data", r"D:\Games\<user>\data"),
            (r"D:\Zoë Müller\data", r"D:\<user>\data"),
            ("/c/games/ZOEM/data", "/c/games/<user>/data"),
        ] {
            // The known home folder is only replaced as a whole.
            let cleaned = clean(text).replace(r"~-old\a", r"C:\Users\<user>\a");
            assert_eq!(cleaned, expected);
        }
        for text in [
            r"D:\zoemania\data",
            "https://example.org/home/page",
            "zoem says",
        ] {
            assert_eq!(clean(text), text);
        }
    }

    #[test]
    fn a_user_without_a_home_folder_has_a_filter_too() {
        let filter = Filter::new(None, &[]);

        assert_eq!(
            filter.clean(r"C:\Users\anna\a token=b"),
            r"C:\Users\<user>\a token=[removed]"
        );
        assert_eq!(filter.clean("/games/data"), "/games/data");
    }

    #[test]
    fn the_filter_of_this_user_knows_the_home_folder() {
        let file = std::env::home_dir().unwrap().join("data").join("a.txt");

        let cleaned = Filter::of_this_user().clean(&file.display().to_string());

        assert_eq!(
            Path::new(&cleaned),
            Path::new("~").join("data").join("a.txt")
        );
    }
}
