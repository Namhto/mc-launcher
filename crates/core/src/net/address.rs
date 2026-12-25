//! Which addresses the launcher asks, and how it names them in the log.

use std::net::{IpAddr, Ipv4Addr};

use reqwest::Url;

use crate::error::{Error, ErrorCode, Result};
use crate::text::say;

/// The longest address in a log line or in the detail of an error. Addresses come from outside,
/// and one can be as long as its writer likes.
const LONGEST_SHOWN: usize = 200;

/// The services the launcher asks, as a player knows them, by the end of the name of
/// their servers. A message for the player names the service and never the server (user decision,
/// 25 Dec 2026); the server is in the detail and in the log.
const SERVICES: [(&str, &str); 10] = [
    ("microsoftonline.com", "Microsoft"),
    ("xboxlive.com", "Xbox Live"),
    ("minecraftservices.com", "Mojang"),
    ("mojang.com", "Mojang"),
    ("minecraft.net", "Mojang"),
    ("modrinth.com", "Modrinth"),
    ("fabricmc.net", "Fabric"),
    ("github.com", "GitHub"),
    ("githubusercontent.com", "GitHub"),
    ("gitlab.com", "GitLab"),
];

/// An address the launcher may ask.
#[derive(Debug, Clone)]
pub(super) struct Address {
    pub url: Url,
    /// The server by name and port. The limit on requests at the same time is counted per such key.
    pub key: String,
    /// The service the server belongs to, when it is one the launcher knows. A message for the player
    /// names it, and has a sentence of its own for any other server.
    pub service: Option<&'static str>,
    /// On this computer. Such a request never goes through a proxy.
    pub local: bool,
}

impl Address {
    /// `local_http` says whether plain http to this computer is allowed, as the tests need it.
    pub fn parse(text: &str, local_http: bool) -> Result<Self> {
        let refused = |shown: &str, reason: &str| {
            Error::new(
                ErrorCode::InvalidInput,
                say("download.faulty"),
                format!("{shown:?}: {reason}"),
            )
        };
        let url = Url::parse(text).map_err(|error| refused(&unread(text), &error.to_string()))?;
        let Some(key) = key_of(&url) else {
            return Err(refused(&unread(text), "an address without a server"));
        };
        // An @ after the server is what is left of a user name and a password that were written
        // with a sign that ends the server: a /, a ? or a #, or a number that reads as a port.
        // What then looks like the server is the user name, so nothing of the address is shown,
        // and nothing is asked of a server that was never meant. An address that needs the sign
        // there can write it as %40.
        let after_the_server = [Some(url.path()), url.query(), url.fragment()];
        if after_the_server
            .iter()
            .flatten()
            .any(|part| part.contains('@'))
        {
            return Err(refused(NOT_SHOWN, "an address with an @ after its server"));
        }
        // From here on the address is shown as it was read, part by part. The text itself can be
        // written in ways that hide where a user name ends.
        let shown = shown(&url);
        let refused = |reason: &str| refused(&shown, reason);
        if !url.username().is_empty() || url.password().is_some() {
            return Err(refused("an address with a user name or a password"));
        }
        let local = is_local(&url);
        match url.scheme() {
            "https" => {}
            "http" if local && local_http => {}
            "http" if local => return Err(refused("plain http to this computer is switched off")),
            _ => return Err(refused("only https is allowed")),
        }
        Ok(Self {
            key,
            service: service_of(&url),
            local,
            url,
        })
    }

    /// The address for the log and for the detail of an error: without what can hold a key, the
    /// query and the fragment, and not longer than a line of the log should be.
    pub fn shown(&self) -> String {
        shown(&self.url)
    }
}

/// The address with these names and values as its query.
///
/// # Panics
///
/// When `address` is none: it is written in the code.
pub(crate) fn with_query(address: &str, values: &[(&str, &str)]) -> Url {
    Url::parse_with_params(address, values).expect("the address is written in the code")
}

/// An address that may be opened in the player's browser, as it was read: https, or plain http to this
/// computer where the tests allow it.
pub(crate) fn for_the_browser(text: &str, local_http: bool) -> Result<String> {
    Address::parse(text, local_http).map(|address| address.url.into())
}

/// The scheme, the server and the path of an address that has a server. The port is named when
/// it is not the usual one.
fn shown(url: &Url) -> String {
    let name = url.host_str().unwrap_or_default();
    let server = match url.port() {
        Some(port) => format!("{name}:{port}"),
        None => name.to_owned(),
    };
    cut(&format!("{}://{server}{}", url.scheme(), url.path()))
}

fn service_of(url: &Url) -> Option<&'static str> {
    let name = url.host_str()?.trim_end_matches('.');
    SERVICES
        .iter()
        .find(|(end, _)| {
            name.strip_suffix(end)
                .is_some_and(|before| before.is_empty() || before.ends_with('.'))
        })
        .map(|(_, service)| *service)
}

/// The server of an address by name and port, as `Address::key` has it.
pub(super) fn key_of(url: &Url) -> Option<String> {
    let port = url.port_or_known_default().unwrap_or_default();
    url.host_str().map(|name| format!("{name}:{port}"))
}

pub(super) fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST_SHOWN) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

/// What is shown in place of a text of which no part can be shown.
const NOT_SHOWN: &str = "(an address that is not shown)";
const AT_AS_CODE: &str = "%40";

/// A text that could not be read as an address with a server, for the log: without the query and
/// the fragment, which can hold a key, and without anything before its last @. Where the server
/// begins in such a text nobody can tell, and a user name and a password always end with an @.
/// Nothing of the text is shown when an @ follows its first ? or #. An @ written as the code %40
/// counts as one here: whoever wrote the user name and the password in codes wrote it so too.
fn unread(text: &str) -> String {
    let end = text.find(['?', '#']).unwrap_or(text.len());
    let (text, rest) = text.split_at(end);
    // An @ after the first ? or # can end a password that was written with such a sign in it, and
    // it can be part of a key in a query. Nobody can tell which, so nothing of the text is shown.
    if rest.contains('@') || rest.contains(AT_AS_CODE) {
        return NOT_SHOWN.to_owned();
    }
    let after_sign = text.rfind('@').map(|at| at + 1);
    let after_code = text.rfind(AT_AS_CODE).map(|at| at + AT_AS_CODE.len());
    cut(&text[after_sign.max(after_code).unwrap_or(0)..])
}

fn ip_of(url: &Url) -> Option<IpAddr> {
    url.host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}

/// Whether the address is on this computer. Only an address written as a number counts, because
/// a name can lead anywhere.
fn is_local(url: &Url) -> bool {
    ip_of(url).is_some_and(|address| address.is_loopback())
}

/// Whether the address names this computer or the network around it, as far as the address itself
/// tells: a name that leads there by way of the name service cannot be seen here.
fn is_inward(url: &Url) -> bool {
    let inward_v4 = |address: Ipv4Addr| {
        address.is_loopback()
            || address.is_unspecified()
            || address.is_private()
            || address.is_link_local()
    };
    match ip_of(url) {
        Some(IpAddr::V4(address)) => inward_v4(address),
        Some(IpAddr::V6(address)) => {
            address.is_loopback()
                || address.is_unspecified()
                || address.is_unique_local()
                || address.is_unicast_link_local()
                || address.to_ipv4_mapped().is_some_and(inward_v4)
        }
        None => url.host_str().is_some_and(|name| {
            let name = name.trim_end_matches('.');
            name == "localhost" || name.ends_with(".localhost")
        }),
    }
}

/// Whether a server may send the launcher on to another address. It is never sent to plain http,
/// except between addresses of this computer when the tests have switched that on. And a server
/// on the internet cannot send it into this computer or the network around it.
pub(super) fn may_follow(first: &Url, next: &Url, local_http: bool) -> bool {
    match next.scheme() {
        "https" => !is_inward(next) || is_inward(first),
        "http" => local_http && is_local(next) && is_local(first),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn only_a_web_address_goes_to_the_browser() {
        let open = |text: &str| for_the_browser(text, false).ok();

        assert_eq!(
            open("https://modrinth.com/mod/a b?x=\"&calc").as_deref(),
            Some("https://modrinth.com/mod/a%20b?x=%22&calc")
        );
        for refused in [
            "http://modrinth.com",
            "http://127.0.0.1:1/",
            "file:///C:/Windows/System32/calc.exe",
            "calc.exe",
            "\\\\server\\share\\a.exe",
            "ms-settings:",
            "javascript:alert(1)",
            "https://user:pass@modrinth.com",
        ] {
            assert_eq!(open(refused), None, "{refused}");
        }
    }

    #[test]
    fn an_https_address_is_taken_apart() {
        let address = Address::parse(
            "https://resources.download.minecraft.net/ab/abcdef?key=secret#part",
            false,
        )
        .unwrap();

        assert_eq!(address.key, "resources.download.minecraft.net:443");
        assert_eq!(address.service, Some("Mojang"));
        assert!(!address.local);
        assert_eq!(
            address.shown(),
            "https://resources.download.minecraft.net/ab/abcdef"
        );
    }

    #[test]
    fn a_port_is_part_of_the_server() {
        let address = Address::parse("https://example.org:8443/file", false).unwrap();

        assert_eq!(address.key, "example.org:8443");
        assert_eq!(address.service, None);
        assert_eq!(address.shown(), "https://example.org:8443/file");
        assert_eq!(key_of(&address.url), Some("example.org:8443".to_owned()));
    }

    #[test]
    fn plain_http_is_for_this_computer_alone_and_only_when_it_is_switched_on() {
        for local in [
            "http://127.0.0.1:8080/file",
            "http://127.8.9.1/file",
            "http://[::1]:8080/file",
        ] {
            assert!(Address::parse(local, true).unwrap().local, "{local}");

            let error = Address::parse(local, false).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput, "{local}");
            assert!(error.detail.contains("switched off"), "{}", error.detail);
        }
        for other in [
            "http://example.org/file",
            "http://localhost:8080/file",
            "http://192.168.1.10/file",
            "http://0.0.0.0:8080/file",
            "http://[::ffff:127.0.0.1]:8080/file",
            "http://127.0.0.1.example.org/file",
            "ftp://127.0.0.1/file",
            "file:///C:/Windows/win.ini",
        ] {
            let error = Address::parse(other, true).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{other}");
        }
    }

    #[test]
    fn https_to_this_computer_is_local_too() {
        assert!(
            Address::parse("https://127.0.0.1:8443/file", false)
                .unwrap()
                .local
        );
    }

    #[test]
    fn an_address_with_a_password_is_refused_and_the_password_is_not_logged() {
        for address in [
            "https://alice:hunter2@example.org/file",
            "https://hunter2@example.org/file",
            // These two cannot be read as addresses at all.
            "https://alice:hunter2@exa mple.org/file?x=1",
            "alice:hunter2@example.org/file",
            "https://alice:hunter2@example.org\\file",
            "https://alice:p@ss:hunter2@example.org/file",
            // The reader of addresses takes all of these as "https://", and so reads a user name
            // and a password in them.
            "https:/alice:hunter2@example.org/file",
            "https:///alice:hunter2@example.org/file?k=1",
            "https:////alice:hunter2@example.org/file",
            "https:\\\\alice:hunter2@example.org/file",
            "https:/\\alice:hunter2@example.org/file",
            "https://\\alice:hunter2@example.org/file",
            "https:alice:hunter2@example.org/file",
            "https:\t//alice:hunter2@example.org/file",
            "https:/\n/alice:hunter2@example.org/file",
            "  https:////alice:hunter2@example.org/file",
            "ftp:///alice:hunter2@example.org/file",
            "http:///alice:hunter2@example.org/file",
            "https:///alice:hunter2@exa mple.org/file",
            // And these are no addresses with a server at all.
            "//alice:hunter2@example.org/file",
            "mailto:alice:hunter2@example.org",
            "alice:hunter2@@example.org/file",
        ] {
            let error = Address::parse(address, false).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{address}");
            assert!(!error.detail.contains("hunter2"), "{}", error.detail);
            assert!(!error.detail.contains("alice"), "{}", error.detail);
            assert!(error.detail.contains("mple.org"), "{}", error.detail);
        }
    }

    #[test]
    fn a_text_with_an_at_sign_after_its_query_begins_is_not_shown_at_all() {
        for text in [
            // A password written with a ? or a # in it. The reader of addresses takes the first
            // two as the server "alice" with a port that it cannot read.
            "https://alice:hun?ter2@exa mple.org/file",
            "https://alice:hun#ter2@example.org/file",
            "alice:hun#ter2@example.org/file",
            // A key in a query that holds an @.
            "https://exa mple.org/file?mail=alice@hunter2",
            "example.org/file#alice@hunter2",
        ] {
            let error = Address::parse(text, false).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{text}");
            assert!(
                error
                    .detail
                    .starts_with("\"(an address that is not shown)\": "),
                "{}",
                error.detail
            );
            for secret in ["alice", "hun", "ter2"] {
                assert!(!error.detail.contains(secret), "{}", error.detail);
            }
        }
    }

    #[test]
    fn a_text_that_cannot_be_read_is_shown_from_its_last_at_sign_also_when_it_is_written_as_a_code()
    {
        for text in [
            "https://alice:hunter2%40example.org/file",
            "https://alice%3Ahunter2%40example.org/file",
            // The later of the two kinds counts, whichever it is.
            "https://bob@alice:hunter2%40example.org/file",
            "https://alice%40hunter2:x@exa mple.org/file",
        ] {
            let error = Address::parse(text, false).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{text}");
            for secret in ["alice", "hunter2", "bob", "%40", "@"] {
                assert!(!error.detail.contains(secret), "{}", error.detail);
            }
            assert!(error.detail.contains("mple.org/file\""), "{}", error.detail);
        }

        // After the first ? or #, the code hides the whole text, as the sign does.
        for text in [
            "https://alice:hun?ter2%40example.org/file",
            "alice:hun#ter2%40example.org/file",
        ] {
            let error = Address::parse(text, false).unwrap_err();

            assert!(
                error
                    .detail
                    .starts_with("\"(an address that is not shown)\": "),
                "{}",
                error.detail
            );
        }
    }

    #[test]
    fn an_address_with_an_at_sign_after_its_server_is_refused_and_not_shown_at_all() {
        for text in [
            // A password written with a sign in it that ends the server. The reader of addresses
            // takes "alice" as the server of all of them.
            "https://alice/hunter2@example.org/file",
            "https://alice:8080?hunter2@example.org/file",
            "https://alice:8080/hunter2@example.org/file?key=hunter2",
            "https://alice:8080#hunter2@example.org/file",
            "http://alice:8080?hunter2@127.0.0.1:9000/file",
            "ftp://alice/hunter2@example.org/file",
            // A user name before it does not change that.
            "https://bob:hunter2@alice/hunter2@example.org/file",
        ] {
            let error = Address::parse(text, true).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{text}");
            assert_eq!(
                error.detail,
                "\"(an address that is not shown)\": an address with an @ after its server",
                "{text}"
            );
        }
    }

    #[test]
    fn an_at_sign_written_as_a_code_is_part_of_an_address_like_any_other_sign() {
        let address =
            Address::parse("https://example.org/a%40b/mod%401.0.jar?mail=a%40b", false).unwrap();

        assert_eq!(address.key, "example.org:443");
        assert_eq!(address.shown(), "https://example.org/a%40b/mod%401.0.jar");
    }

    #[test]
    fn what_is_no_address_is_refused_and_its_query_is_not_logged() {
        let error = Address::parse("example.org/file?token=secret", false).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(!error.detail.contains("secret"), "{}", error.detail);
        assert!(
            error.detail.contains("example.org/file"),
            "{}",
            error.detail
        );
    }

    #[test]
    fn a_refused_address_is_shown_as_it_was_read() {
        let error =
            Address::parse("ftp:\\\\example.org:2121\\folder/file?key=secret", false).unwrap_err();

        assert_eq!(
            error.detail,
            "\"ftp://example.org:2121/folder/file\": only https is allowed"
        );
    }

    #[test]
    fn a_known_service_is_named_and_any_other_server_is_not() {
        for (address, service) in [
            (
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
                "Mojang",
            ),
            ("https://libraries.minecraft.net/a/b.jar", "Mojang"),
            ("https://cdn.modrinth.com/data/a/b.jar", "Modrinth"),
            ("https://api.modrinth.com./v2/project/a", "Modrinth"),
            ("https://modrinth.com/mod/a", "Modrinth"),
            ("https://maven.fabricmc.net/a/b.jar", "Fabric"),
            (
                "https://github.com/a/b/releases/download/v1/b.jar",
                "GitHub",
            ),
            ("https://raw.githubusercontent.com/a/b/main/b.jar", "GitHub"),
            ("https://gitlab.com/a/b/-/raw/main/b.jar", "GitLab"),
            (
                "https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
                "Microsoft",
            ),
            ("https://xsts.auth.xboxlive.com/xsts/authorize", "Xbox Live"),
            (
                "https://api.minecraftservices.com/minecraft/profile",
                "Mojang",
            ),
        ] {
            let address = Address::parse(address, false).unwrap();

            assert_eq!(address.service, Some(service), "{}", address.shown());
        }
        for address in [
            "https://example.org/file",
            "https://notmodrinth.com/file",
            "https://modrinth.com.example.org/file",
            "https://módrinth.com/file",
            "https://127.0.0.1:8443/file",
        ] {
            let address = Address::parse(address, false).unwrap();

            assert_eq!(address.service, None, "{}", address.shown());
        }
    }

    #[test]
    fn a_long_address_is_cut_short_in_the_log() {
        let long = format!("https://example.org/{}", "é".repeat(5000));

        let shown = Address::parse(&long, false).unwrap().shown();
        let refused = Address::parse(&long.replace("https", "ftp"), false).unwrap_err();

        assert_eq!(shown.chars().count(), LONGEST_SHOWN + 3);
        assert!(shown.starts_with("https://example.org/%C3%A9"), "{shown}");
        assert!(shown.ends_with("..."), "{shown}");
        assert!(refused.detail.chars().count() < LONGEST_SHOWN + 50);
    }

    #[test]
    fn a_server_may_send_on_to_https() {
        let first = url("https://github.com/owner/project/releases/download/v1/mod.jar");

        for local_http in [false, true] {
            assert!(may_follow(
                &first,
                &url("https://objects.githubusercontent.com/file?signature=x"),
                local_http
            ));
        }
    }

    #[test]
    fn a_server_may_not_send_on_to_plain_http() {
        let first = url("https://example.org/file");

        for local_http in [false, true] {
            assert!(!may_follow(
                &first,
                &url("http://example.org/file"),
                local_http
            ));
            assert!(!may_follow(
                &first,
                &url("http://127.0.0.1:8080/admin"),
                local_http
            ));
            assert!(!may_follow(
                &first,
                &url("ftp://example.org/file"),
                local_http
            ));
        }
    }

    #[test]
    fn a_server_on_the_internet_may_not_send_on_into_this_computer_or_its_network() {
        let first = url("https://cdn.example.org/file");

        for inward in [
            "https://127.0.0.1:8443/admin",
            "https://[::1]:8443/admin",
            "https://localhost:8443/",
            "https://localhost.:8443/",
            "https://printer.localhost/",
            "https://[::ffff:127.0.0.1]:8443/",
            "https://0.0.0.0:8443/",
            "https://[::]:8443/",
            "https://10.0.0.1/",
            "https://172.16.0.1/",
            "https://192.168.1.1/",
            "https://169.254.169.254/",
            "https://[fe80::1]/",
            "https://[fd00::1]/",
            "https://[::ffff:192.168.1.1]/",
        ] {
            assert!(!may_follow(&first, &url(inward), true), "{inward}");
        }
        for outward in [
            "https://localhost.example.org/",
            "https://notlocalhost/",
            "https://8.8.8.8/",
            "https://172.32.0.1/",
            "https://[2001:db8::1]/",
        ] {
            assert!(may_follow(&first, &url(outward), false), "{outward}");
        }
    }

    #[test]
    fn a_server_on_this_computer_may_send_on_within_it_and_to_https() {
        let first = url("http://127.0.0.1:8080/file");

        assert!(may_follow(&first, &url("http://127.0.0.1:9090/file"), true));
        assert!(may_follow(
            &first,
            &url("https://127.0.0.1:8443/file"),
            true
        ));
        assert!(may_follow(&first, &url("https://example.org/file"), true));
        assert!(!may_follow(&first, &url("http://example.org/file"), true));
        assert!(!may_follow(&first, &url("http://192.168.1.1/file"), true));
    }

    #[test]
    fn without_the_switch_nothing_is_sent_on_to_plain_http_even_on_this_computer() {
        let first = url("https://127.0.0.1:8443/file");

        assert!(!may_follow(
            &first,
            &url("http://127.0.0.1:9090/file"),
            false
        ));
        assert!(may_follow(
            &first,
            &url("https://127.0.0.1:9443/file"),
            false
        ));
    }
}
