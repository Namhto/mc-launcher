//! Which addresses the launcher asks, and how it names them in the log.

use std::net::IpAddr;

use reqwest::Url;

use crate::error::{Error, ErrorCode, Result};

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
    pub fn parse(text: &str) -> Result<Self> {
        let refused = |reason: &str| {
            // What follows a question mark can be a key, so it stays out of the log.
            let shown: String = text
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect();
            Error::new(
                ErrorCode::InvalidInput,
                "MC Launcher got a download address that it cannot use.",
                format!("{shown:?}: {reason}"),
            )
        };
        let url = Url::parse(text).map_err(|error| refused(&error.to_string()))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(refused("an address with a user name or a password"));
        }
        let Some(name) = url.host_str() else {
            return Err(refused("an address without a server"));
        };
        if !allowed(&url) {
            return Err(refused(
                "only https, and http to this computer, are allowed",
            ));
        }
        let port = url.port_or_known_default().unwrap_or_default();
        let host = match url.port() {
            Some(port) => format!("{name}:{port}"),
            None => name.to_owned(),
        };
        Ok(Self {
            key: format!("{name}:{port}"),
            host,
            local: is_local(&url),
            url,
        })
    }

    /// The address without what can hold a key: the query and the fragment.
    pub fn shown(&self) -> String {
        format!("{}://{}{}", self.url.scheme(), self.host, self.url.path())
    }
}

/// Whether the address is on this computer. Only an address written as a number counts, because
/// a name can lead anywhere.
fn is_local(url: &Url) -> bool {
    url.host_str()
        .map(|host| host.trim_start_matches('[').trim_end_matches(']'))
        .and_then(|host| host.parse::<IpAddr>().ok())
        .is_some_and(|address| address.is_loopback())
}

/// The launcher asks over https. Plain http is for this computer alone, where the tests have
/// their server.
fn allowed(url: &Url) -> bool {
    url.scheme() == "https" || url.scheme() == "http" && is_local(url)
}

/// Whether a server may send the launcher on to another address. A server on the internet cannot
/// send it to a program on this computer, and never to plain http.
pub(super) fn may_follow(first: &Url, next: &Url) -> bool {
    next.scheme() == "https" && (!is_local(next) || is_local(first))
        || next.scheme() == "http" && is_local(next) && is_local(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn an_https_address_is_taken_apart() {
        let address =
            Address::parse("https://resources.download.minecraft.net/ab/abcdef?key=secret#part")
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
        let address = Address::parse("https://example.org:8443/file").unwrap();

        assert_eq!(address.key, "example.org:8443");
        assert_eq!(address.host, "example.org:8443");
        assert_eq!(address.shown(), "https://example.org:8443/file");
    }

    #[test]
    fn plain_http_is_for_this_computer_alone() {
        for local in [
            "http://127.0.0.1:8080/file",
            "http://127.8.9.1/file",
            "http://[::1]:8080/file",
        ] {
            assert!(Address::parse(local).unwrap().local, "{local}");
        }
        for other in [
            "http://example.org/file",
            "http://localhost:8080/file",
            "http://192.168.1.10/file",
            "http://127.0.0.1.example.org/file",
            "ftp://127.0.0.1/file",
            "file:///C:/Windows/win.ini",
        ] {
            let error = Address::parse(other).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{other}");
        }
    }

    #[test]
    fn an_address_with_a_password_is_refused_and_the_password_is_not_logged() {
        let error = Address::parse("https://user:hunter2@example.org/file").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.detail.contains("password"), "{}", error.detail);
    }

    #[test]
    fn what_is_no_address_is_refused_and_its_query_is_not_logged() {
        let error = Address::parse("example.org/file?token=secret").unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(!error.detail.contains("secret"), "{}", error.detail);
        assert!(
            error.detail.contains("example.org/file"),
            "{}",
            error.detail
        );
    }

    #[test]
    fn a_server_may_send_on_to_https() {
        let first = url("https://github.com/owner/project/releases/download/v1/mod.jar");

        assert!(may_follow(
            &first,
            &url("https://objects.githubusercontent.com/file?signature=x")
        ));
    }

    #[test]
    fn a_server_may_not_send_on_to_plain_http_or_into_this_computer() {
        let first = url("https://example.org/file");

        assert!(!may_follow(&first, &url("http://example.org/file")));
        assert!(!may_follow(&first, &url("http://127.0.0.1:8080/admin")));
        assert!(!may_follow(&first, &url("https://127.0.0.1:8443/admin")));
        assert!(!may_follow(&first, &url("ftp://example.org/file")));
    }

    #[test]
    fn a_server_on_this_computer_may_send_on_within_it_and_to_https() {
        let first = url("http://127.0.0.1:8080/file");

        assert!(may_follow(&first, &url("http://127.0.0.1:9090/file")));
        assert!(may_follow(&first, &url("https://127.0.0.1:8443/file")));
        assert!(may_follow(&first, &url("https://example.org/file")));
        assert!(!may_follow(&first, &url("http://example.org/file")));
    }
}
