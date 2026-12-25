//! Which addresses the launcher asks, and how it names them in the log.

use std::net::{IpAddr, Ipv4Addr};

use reqwest::Url;

use crate::error::{Error, ErrorCode, Result};

/// The longest address in a log line or in the detail of an error. Addresses come from outside,
/// and one can be as long as its writer likes.
const LONGEST_SHOWN: usize = 200;

/// An address the launcher may ask.
#[derive(Debug, Clone)]
pub(super) struct Address {
    pub url: Url,
    /// The server by name and port. The limit on requests at the same time is counted per such key.
    pub key: String,
    /// The server as a player reads it: the name, and the port when it is not the usual one.
    pub host: String,
    /// On this computer. Such a request never goes through a proxy.
    pub local: bool,
}

impl Address {
    /// `local_http` says whether plain http to this computer is allowed, as the tests need it.
    pub fn parse(text: &str, local_http: bool) -> Result<Self> {
        let refused = |reason: &str| {
            Error::new(
                ErrorCode::InvalidInput,
                "MC Launcher got a faulty description of a file, so it cannot download it.",
                format!("{:?}: {reason}", without_secrets(text)),
            )
        };
        let url = Url::parse(text).map_err(|error| refused(&error.to_string()))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(refused("an address with a user name or a password"));
        }
        let (Some(name), Some(key)) = (url.host_str(), key_of(&url)) else {
            return Err(refused("an address without a server"));
        };
        let local = is_local(&url);
        match url.scheme() {
            "https" => {}
            "http" if local && local_http => {}
            "http" if local => return Err(refused("plain http to this computer is switched off")),
            _ => return Err(refused("only https is allowed")),
        }
        let host = match url.port() {
            Some(port) => format!("{name}:{port}"),
            None => name.to_owned(),
        };
        Ok(Self {
            key,
            host,
            local,
            url,
        })
    }

    /// The address without what can hold a key, the query and the fragment, and not longer than
    /// a line of the log should be.
    pub fn shown(&self) -> String {
        cut(&format!(
            "{}://{}{}",
            self.url.scheme(),
            self.host,
            self.url.path()
        ))
    }
}

/// The server of an address by name and port, as `Address::key` has it.
pub(super) fn key_of(url: &Url) -> Option<String> {
    let port = url.port_or_known_default().unwrap_or_default();
    url.host_str().map(|name| format!("{name}:{port}"))
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST_SHOWN) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

/// A text that was refused as an address, for the log: without the query and the fragment, which
/// can hold a key, and without a user name and a password.
fn without_secrets(text: &str) -> String {
    let text = text.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (Some(scheme), rest),
        None => (None, text),
    };
    // The server ends at the first slash, of either kind. Whatever is before the last @ in it is
    // a user name, with or without a password.
    let end = rest.find(['/', '\\']).unwrap_or(rest.len());
    let (server, path) = rest.split_at(end);
    let server = server.rsplit_once('@').map_or(server, |(_, server)| server);
    cut(&match scheme {
        Some(scheme) => format!("{scheme}://{server}{path}"),
        None => format!("{server}{path}"),
    })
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
    fn an_https_address_is_taken_apart() {
        let address = Address::parse(
            "https://resources.download.minecraft.net/ab/abcdef?key=secret#part",
            false,
        )
        .unwrap();

        assert_eq!(address.key, "resources.download.minecraft.net:443");
        assert_eq!(address.host, "resources.download.minecraft.net");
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
        assert_eq!(address.host, "example.org:8443");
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
        ] {
            let error = Address::parse(address, false).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{address}");
            assert!(!error.detail.contains("hunter2"), "{}", error.detail);
            assert!(!error.detail.contains("alice"), "{}", error.detail);
            assert!(error.detail.contains("mple.org"), "{}", error.detail);
        }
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
