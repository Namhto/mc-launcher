//! The port on this computer where the player's browser comes back to after the sign-in.
//!
//! It is open for one sign-in only and can be reached from this computer only. Microsoft sends the
//! browser to `http://localhost:<port>/` with a code and the value `state` that the launcher gave it. A
//! request with another `state` is none of ours: it gets an error page, and the wait goes on.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use reqwest::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::secret::Secret;
use crate::text::{Text, say};

/// The longest head of a request that is read, in bytes.
const LONGEST_HEAD: usize = 32 * 1024;

/// How long a connection may take to send its request. A browser opens some that it never uses.
const PATIENCE: Duration = Duration::from_secs(10);

/// How many connections are looked at side by side. Whoever opens more waits.
const MOST_AT_ONCE: usize = 32;

/// How often a port is drawn when another program has the same number at the other loopback address.
const TRIES: usize = 10;

/// What the browser brought back.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Arrival {
    Code(Secret),
    /// Microsoft sent no code. The word is its name for the reason, such as `access_denied`.
    Refused(String),
}

pub(super) struct Doorway {
    v4: TcpListener,
    /// A browser may try `[::1]` for `localhost` first. A computer without it has none.
    v6: Option<TcpListener>,
    port: u16,
    /// How long a visitor may take.
    patience: Duration,
    /// How many visitors are looked at side by side.
    most_at_once: usize,
}

impl Doorway {
    /// Opens a free port at both loopback addresses.
    pub async fn open() -> io::Result<Self> {
        let mut last = None;
        for _ in 0..TRIES {
            match Self::beside(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?).await {
                Ok(doorway) => return Ok(doorway),
                Err(error) => last = Some(error),
            }
        }
        Err(last.expect("there was a try"))
    }

    /// Opens the same port at the other loopback address too. It fails when another program has it
    /// there, which would get the code of the player.
    async fn beside(v4: TcpListener) -> io::Result<Self> {
        let port = v4.local_addr()?.port();
        let v6 = match TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await {
            Ok(v6) => Some(v6),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
                ) =>
            {
                return Err(error);
            }
            // This computer has no such address.
            Err(_) => None,
        };
        Ok(Self {
            v4,
            v6,
            port,
            patience: PATIENCE,
            most_at_once: MOST_AT_ONCE,
        })
    }

    /// Where Microsoft sends the browser. The registration has `http://localhost`, which stands for
    /// every port.
    pub fn address(&self) -> String {
        format!("http://localhost:{}/", self.port)
    }

    /// Waits for the browser with this `state`. Whoever does not want to wait any longer drops the
    /// future, and the port is closed.
    pub async fn arrival(self, state: &Secret) -> Arrival {
        let mut visitors = JoinSet::new();
        loop {
            tokio::select! {
                stream = accept(&self.v4), if visitors.len() < self.most_at_once => {
                    visitors.spawn(visit(stream, state.clone(), self.patience));
                }
                stream = accept_or_never(self.v6.as_ref()), if visitors.len() < self.most_at_once => {
                    visitors.spawn(visit(stream, state.clone(), self.patience));
                }
                Some(visitor) = visitors.join_next() => {
                    if let Ok(Some(arrival)) = visitor {
                        return arrival;
                    }
                }
            }
        }
    }
}

async fn accept(listener: &TcpListener) -> TcpStream {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => return stream,
            // The visitor is gone already, or the system is short of something for a moment.
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
}

async fn accept_or_never(listener: Option<&TcpListener>) -> TcpStream {
    match listener {
        Some(listener) => accept(listener).await,
        None => std::future::pending().await,
    }
}

/// Reads one request and answers it. `None` when it was not the browser that is waited for.
async fn visit(mut stream: TcpStream, state: Secret, patience: Duration) -> Option<Arrival> {
    let head = timeout(patience, read_head(&mut stream)).await.ok()??;
    let request = read(&head, &state);
    let refused = |status| {
        page(
            status,
            &say("sign-in.page.refused.title"),
            &say("sign-in.page.refused"),
        )
    };
    let answer = match &request {
        Request::Ours(Arrival::Code(_)) => page(
            "200 OK",
            &say("sign-in.page.done.title"),
            &say("sign-in.page.done"),
        ),
        Request::Ours(Arrival::Refused(_)) => refused("200 OK"),
        Request::Other => refused("404 Not Found"),
    };
    // The code counts also when the browser does not wait for its page.
    let _ = timeout(patience, async {
        stream.write_all(answer.as_bytes()).await?;
        stream.shutdown().await
    })
    .await;
    match request {
        Request::Ours(arrival) => Some(arrival),
        Request::Other => None,
    }
}

async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut buffer = [0; 2048];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 || head.len() + read > LONGEST_HEAD {
            return None;
        }
        head.extend_from_slice(&buffer[..read]);
    }
    // Only the first line is read. A cookie of another program on this computer may be anything.
    Some(String::from_utf8_lossy(&head).into_owned())
}

#[derive(Debug, PartialEq, Eq)]
enum Request {
    Ours(Arrival),
    Other,
}

/// What a request says, by its first line: `GET /?code=...&state=... HTTP/1.1`.
fn read(head: &str, state: &Secret) -> Request {
    let mut first = head.lines().next().unwrap_or_default().split(' ');
    let (Some("GET"), Some(target)) = (first.next(), first.next()) else {
        return Request::Other;
    };
    let Some(query) = target.strip_prefix("/?") else {
        return Request::Other;
    };
    let Ok(address) = Url::parse(&format!("http://localhost/?{query}")) else {
        return Request::Other;
    };
    let value = |name: &str| {
        let mut values = address.query_pairs().filter(|(key, _)| key == name);
        // A value that is there twice is not from Microsoft.
        let first = values.next()?.1.into_owned();
        values.next().is_none().then_some(first)
    };
    if value("state").is_none_or(|given| Secret::new(given) != *state) {
        return Request::Other;
    }
    match (value("code"), value("error")) {
        (Some(code), None) if !code.is_empty() => Request::Ours(Arrival::Code(Secret::new(code))),
        (None, Some(error)) => Request::Ours(Arrival::Refused(word(&error))),
        _ => Request::Other,
    }
}

/// The name of an error as it may stand in the log: Microsoft's are words such as `access_denied`.
pub(super) fn word(text: &str) -> String {
    text.chars()
        .filter(|sign| sign.is_ascii_alphanumeric() || *sign == '_')
        .take(60)
        .collect()
}

/// A small page for the browser. It loads nothing and runs nothing, and nothing of the request is in it.
fn page(status: &str, title: &Text, line: &Text) -> String {
    let body = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{margin:20vh auto;max-width:30rem;padding:0 1.5rem;font:1.1rem/1.5 system-ui,\
         sans-serif;background:#1f2128;color:#eceae4}}h1{{font-size:1.6rem}}</style></head>\
         <body><h1>{title}</h1><p>{line}</p></body></html>"
    );
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Secret {
        Secret::new("right")
    }

    fn code(code: &str) -> Request {
        Request::Ours(Arrival::Code(Secret::new(code)))
    }

    #[test]
    fn only_a_request_with_the_right_state_is_ours() {
        let read = |first: &str| read(&format!("{first}\r\nHost: localhost\r\n\r\n"), &state());

        assert_eq!(
            read("GET /?code=M.a%2Fb&state=right HTTP/1.1"),
            code("M.a/b")
        );
        assert_eq!(
            read("GET /?error=access_denied&error_description=x&state=right HTTP/1.1"),
            Request::Ours(Arrival::Refused("access_denied".into()))
        );
        for other in [
            "GET /?code=abc&state=wrong HTTP/1.1",
            "GET /?code=abc HTTP/1.1",
            "GET /?code=abc&state=right&state=right HTTP/1.1",
            "GET /?code=abc&code=def&state=right HTTP/1.1",
            "GET /?code=abc&error=x&state=right HTTP/1.1",
            "GET /?code=&state=right HTTP/1.1",
            "GET /?state=right HTTP/1.1",
            "GET /favicon.ico HTTP/1.1",
            "GET /other?code=abc&state=right HTTP/1.1",
            "POST /?code=abc&state=right HTTP/1.1",
            "",
        ] {
            assert_eq!(read(other), Request::Other, "{other}");
        }
    }

    #[test]
    fn the_reason_of_a_refusal_is_one_word_for_the_log() {
        assert_eq!(
            word("server_error\r\n2026 ERROR <b>"),
            "server_error2026ERRORb"
        );
        assert_eq!(word(&"a".repeat(100)).len(), 60);
    }

    /// Only a test that would never end takes this long, however busy the computer is.
    const FAR_TOO_LONG: Duration = Duration::from_secs(60);

    /// A port that gives nobody up. A busy computer can need longer for a request than a browser does.
    async fn patient() -> Doorway {
        let mut doorway = Doorway::open().await.unwrap();
        doorway.patience = FAR_TOO_LONG * 2;
        doorway
    }

    /// Sends a request to the port as a browser does, and gives the whole answer.
    async fn ask(address: (std::net::IpAddr, u16), target: &str) -> String {
        let head = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        timeout(FAR_TOO_LONG, send(address, head.as_bytes()))
            .await
            .expect("there is an answer")
    }

    /// Sends these bytes and gives the answer, which is empty when the port gives the visitor up.
    async fn send(address: (std::net::IpAddr, u16), head: &[u8]) -> String {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let _ = stream.write_all(head).await;
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer).await;
        String::from_utf8(answer).unwrap()
    }

    #[tokio::test]
    async fn the_browser_brings_the_code_past_visitors_that_are_none_of_ours() {
        let doorway = patient().await;
        let port = doorway.port;
        let v4 = (Ipv4Addr::LOCALHOST.into(), port);
        assert_eq!(doorway.address(), format!("http://localhost:{port}/"));
        let waiting = tokio::spawn(async move { doorway.arrival(&state()).await });

        // A connection that says nothing, as a browser opens them ahead of time.
        let _silent = TcpStream::connect(v4).await.unwrap();
        // Visitors are looked at side by side: that connection is still open when this is answered.
        let wrong = ask(v4, "/?code=forged&state=wrong").await;
        assert!(wrong.starts_with("HTTP/1.1 404 "), "{wrong}");
        let right = ask(v4, "/?code=abc&state=right").await;

        assert!(right.starts_with("HTTP/1.1 200 OK\r\n"), "{right}");
        assert!(right.contains("You can close this tab"), "{right}");
        assert!(!right.contains("abc"), "{right}");
        assert_eq!(waiting.await.unwrap(), Arrival::Code(Secret::new("abc")));
        // The port is closed as soon as the code is there.
        assert!(TcpStream::connect(v4).await.is_err());
    }

    #[tokio::test]
    async fn visitors_that_say_nothing_do_not_keep_the_browser_out() {
        let mut doorway = Doorway::open().await.unwrap();
        assert_eq!(doorway.patience, Duration::from_secs(10));
        doorway.patience = Duration::from_millis(100);
        // Few are enough here, and a busy system does not run out of connections.
        assert_eq!(doorway.most_at_once, 32);
        doorway.most_at_once = 3;
        let v4 = (Ipv4Addr::LOCALHOST.into(), doorway.port);
        let waiting = tokio::spawn(async move { doorway.arrival(&state()).await });
        let mut silent = Vec::new();
        for _ in 0..3 {
            silent.push(TcpStream::connect(v4).await.unwrap());
        }

        let page = timeout(FAR_TOO_LONG, async {
            loop {
                let page = ask(v4, "/?code=abc&state=right").await;
                // On a busy computer the browser can be given up as well, and then it comes again.
                if !page.is_empty() {
                    return page;
                }
            }
        })
        .await
        .expect("the silent ones are given up");

        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
        assert_eq!(waiting.await.unwrap(), Arrival::Code(Secret::new("abc")));
    }

    #[tokio::test]
    async fn the_browser_may_come_by_the_other_address_of_this_computer() {
        if std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_err() {
            return; // This computer has no such address.
        }
        let doorway = patient().await;
        let v6 = (Ipv6Addr::LOCALHOST.into(), doorway.port);
        let waiting = tokio::spawn(async move { doorway.arrival(&state()).await });

        let page = ask(v6, "/?error=access_denied&state=right").await;

        assert!(page.contains("The sign-in was not finished"), "{page}");
        assert_eq!(
            waiting.await.unwrap(),
            Arrival::Refused("access_denied".into())
        );
    }

    #[tokio::test]
    async fn a_port_that_another_program_has_at_the_other_address_is_not_taken() {
        let Ok(other) = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).await else {
            return; // This computer has no such address.
        };
        let port = other.local_addr().unwrap().port();
        let Ok(v4) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await else {
            return; // Somebody else has it here as well.
        };

        assert!(Doorway::beside(v4).await.is_err());
    }

    #[tokio::test]
    async fn a_request_may_hold_any_signs_and_has_a_longest_length() {
        let doorway = patient().await;
        let v4 = (Ipv4Addr::LOCALHOST.into(), doorway.port);
        let waiting = tokio::spawn(async move { doorway.arrival(&state()).await });
        let mut long = b"GET /?code=long&state=right HTTP/1.1\r\nCookie: ".to_vec();
        long.resize(LONGEST_HEAD + 1, b'a');
        long.extend_from_slice(b"\r\n\r\n");

        assert_eq!(send(v4, &long).await, "");
        let odd = b"GET /?code=abc&state=right HTTP/1.1\r\nCookie: a=\xff\xfe\r\n\r\n";
        assert!(send(v4, odd).await.starts_with("HTTP/1.1 200 OK"));

        assert_eq!(waiting.await.unwrap(), Arrival::Code(Secret::new("abc")));
    }

    #[tokio::test]
    async fn the_port_cannot_be_reached_from_outside() {
        let doorway = Doorway::open().await.unwrap();

        assert!(doorway.v4.local_addr().unwrap().ip().is_loopback());
        if let Some(v6) = &doorway.v6 {
            assert!(v6.local_addr().unwrap().ip().is_loopback());
        }
    }
}
