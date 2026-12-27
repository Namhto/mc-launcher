//! A local HTTP server for tests. It stands in for the outside services, and it can misbehave on
//! purpose: fail, be slow, send nothing, or cut the connection in the middle of a file.
//!
//! A test says what each path answers, request after request, and afterwards reads what was asked.
//! The server listens on this computer only, speaks plain HTTP/1.1 and closes the connection after
//! each answer. It is a development tool and is not part of the installed app.

use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, Instant};

/// A program that stands in for Java: `src/bin/stand-in-java.rs`. A test writes it where Java is expected.
pub const STAND_IN_JAVA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stand-in-java"));

/// The longest request head the server reads, and the longest body.
const LONGEST_HEAD: usize = 64 * 1024;
const LONGEST_BODY: usize = 1024 * 1024;

/// How long a client may take to send its request.
const PATIENCE: Duration = Duration::from_secs(10);

/// How often a waiting answer looks whether the server is closing.
const TICK: Duration = Duration::from_millis(5);

/// What the server answers to one request.
#[derive(Debug, Clone)]
pub struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    ranges: bool,
    length: bool,
    wait: Duration,
    signal: Option<Arc<AtomicBool>>,
    cut_after: Option<usize>,
    stall_after: Option<usize>,
}

impl Answer {
    /// A file: status 200, or 206 with the part that a `Range` header asks for.
    pub fn file(body: impl Into<Vec<u8>>) -> Self {
        Self {
            ranges: true,
            ..Self::status(200).body(body)
        }
    }

    /// An answer with this status and no body.
    pub fn status(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            ranges: false,
            length: true,
            wait: Duration::ZERO,
            signal: None,
            cut_after: None,
            stall_after: None,
        }
    }

    /// Sends the client on to another address.
    pub fn redirect(to: &str) -> Self {
        Self::status(302).header("Location", to)
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Sends the whole file whatever part the client asks for, as a server without ranges does.
    pub fn without_ranges(mut self) -> Self {
        self.ranges = false;
        self
    }

    /// Does not say how long the body is. The end of the connection is the end of the body.
    pub fn without_length(mut self) -> Self {
        self.length = false;
        self
    }

    /// Waits this long before it sends anything.
    pub fn after(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    /// Sends nothing before the test sets this signal. Use it when something else has to happen first:
    /// how long that takes depends on the computer.
    pub fn once(mut self, signal: &Arc<AtomicBool>) -> Self {
        self.signal = Some(Arc::clone(signal));
        self
    }

    /// Closes the connection after this many bytes of the body, as a lost connection does.
    pub fn cut_after(mut self, bytes: usize) -> Self {
        self.cut_after = Some(bytes);
        self
    }

    /// Sends this many bytes of the body and then nothing more, with the connection kept open
    /// until the client closes it or the server ends.
    pub fn stall_after(mut self, bytes: usize) -> Self {
        self.stall_after = Some(bytes);
        self
    }
}

/// One request as the server got it.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    /// The path with its query, as in the request line.
    pub path: String,
    /// In the order they came, names in lower case.
    pub headers: Vec<(String, String)>,
    /// What came after the headers, as long as `Content-Length` says.
    pub body: Vec<u8>,
    pub at: Instant,
}

impl Request {
    /// The value of a header, whatever case its name is asked in.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(header, _)| *header == name)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Default)]
struct Shared {
    routes: Mutex<HashMap<String, VecDeque<Answer>>>,
    requests: Mutex<Vec<Request>>,
    answering: AtomicUsize,
    most_at_once: AtomicUsize,
    closing: AtomicBool,
}

/// The running server. It ends when it is dropped.
pub struct Server {
    address: SocketAddr,
    shared: Arc<Shared>,
    accepting: Option<JoinHandle<()>>,
}

impl Server {
    /// Starts a server on a free port of this computer.
    pub fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a local port is free");
        let address = listener.local_addr().expect("the listener has an address");
        let shared = Arc::new(Shared::default());
        let accepting = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || accept(&listener, &shared))
        };
        Self {
            address,
            shared,
            accepting: Some(accepting),
        }
    }

    /// The server's name and port, as a `Host` header has it.
    pub fn host(&self) -> String {
        self.address.to_string()
    }

    /// The full address of a path, which begins with a slash.
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    /// Says what a path answers: the first request gets the first answer, the next one the next,
    /// and the last answer stays for every request after that. Replaces what the path answered
    /// before. A path that was never named answers 404. One that was named without a query answers
    /// whatever query comes with it.
    pub fn serve(&self, path: &str, answers: impl IntoIterator<Item = Answer>) {
        let answers: VecDeque<_> = answers.into_iter().collect();
        assert!(!answers.is_empty(), "{path} needs at least one answer");
        lock(&self.shared.routes).insert(path.to_owned(), answers);
    }

    /// Every request so far, in the order they came.
    pub fn requests(&self) -> Vec<Request> {
        lock(&self.shared.requests).clone()
    }

    /// The requests so far for one path, whatever query came with it when the path has none here.
    pub fn requests_for(&self, path: &str) -> Vec<Request> {
        let mut requests = self.requests();
        requests.retain(|request| request.path == path || without_query(&request.path) == path);
        requests
    }

    /// The highest number of requests that were being answered at the same moment. The time in which an
    /// answer leaves is not counted, except for one that stalls.
    pub fn most_at_once(&self) -> usize {
        self.shared.most_at_once.load(Ordering::SeqCst)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.closing.store(true, Ordering::SeqCst);
        if let Some(accepting) = self.accepting.take() {
            // Wakes the thread that waits for the next connection. A system that is short of ports for a
            // moment refuses this one too, and the thread would wait forever.
            while TcpStream::connect(self.address).is_err() && !accepting.is_finished() {
                sleep(TICK);
            }
            let _ = accepting.join();
        }
    }
}

fn without_query(path: &str) -> &str {
    path.split_once('?').map_or(path, |(path, _)| path)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    let mut answering = Vec::new();
    for stream in listener.incoming() {
        if shared.closing.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let shared = Arc::clone(shared);
        answering.push(thread::spawn(move || {
            // A client that goes away in the middle is part of what the tests do.
            let _ = answer(stream, &shared);
        }));
        answering.retain(|thread| !thread.is_finished());
    }
    for thread in answering {
        let _ = thread.join();
    }
}

/// Counts a request as being answered for as long as it lives. That ends just before the answer leaves:
/// a client that has all of it may ask again before this thread gets to run, and would seem to have
/// asked for more at once than it did.
struct Answering<'a>(&'a Shared);

impl<'a> Answering<'a> {
    fn begin(shared: &'a Shared) -> Self {
        let now = shared.answering.fetch_add(1, Ordering::SeqCst) + 1;
        shared.most_at_once.fetch_max(now, Ordering::SeqCst);
        Self(shared)
    }
}

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        self.0.answering.fetch_sub(1, Ordering::SeqCst);
    }
}

fn answer(mut stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let Some(request) = read_request(&mut stream)? else {
        return Ok(());
    };
    let answering = Answering::begin(shared);
    let range = request.header("range").map(str::to_owned);
    let path = request.path.clone();
    lock(&shared.requests).push(request);

    let answer = {
        let mut routes = lock(&shared.routes);
        let named = if routes.contains_key(&path) {
            &*path
        } else {
            without_query(&path)
        };
        match routes.get_mut(named) {
            Some(answers) if answers.len() > 1 => answers.pop_front().expect("it is not empty"),
            Some(answers) => answers[0].clone(),
            None => Answer::status(404),
        }
    };

    let waited = Instant::now();
    let signalled = || {
        let signal = answer.signal.as_ref();
        signal.is_none_or(|signal| signal.load(Ordering::SeqCst))
    };
    while waited.elapsed() < answer.wait || !signalled() {
        if shared.closing.load(Ordering::SeqCst) {
            return Ok(());
        }
        sleep(TICK);
    }

    let whole = answer.body.len();
    let (status, from, mut headers) = match range.as_deref().map(|range| first_byte(range, whole)) {
        Some(Some(from)) if answer.ranges => (
            206,
            from,
            vec![(
                "Content-Range".to_owned(),
                format!("bytes {from}-{}/{whole}", whole - 1),
            )],
        ),
        Some(None) if answer.ranges => (
            416,
            whole,
            vec![("Content-Range".to_owned(), format!("bytes */{whole}"))],
        ),
        _ => (answer.status, 0, Vec::new()),
    };
    let body = &answer.body[from..];
    headers.extend(answer.headers.iter().cloned());
    if answer.length {
        headers.push(("Content-Length".to_owned(), body.len().to_string()));
    }
    headers.push(("Connection".to_owned(), "close".to_owned()));

    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    // An answer that stalls never comes to its end, so it counts until the client goes.
    let _stalling = answer.stall_after.map(|_| answering);
    stream.write_all(head.as_bytes())?;

    let limit = answer
        .cut_after
        .or(answer.stall_after)
        .unwrap_or(usize::MAX);
    stream.write_all(&body[..body.len().min(limit)])?;
    stream.flush()?;
    if answer.stall_after.is_some() {
        wait_for_the_end(&mut stream, shared);
    }
    stream.shutdown(Shutdown::Both)
}

/// Keeps the connection open until the client closes it or the server ends.
fn wait_for_the_end(stream: &mut TcpStream, shared: &Shared) {
    let _ = stream.set_read_timeout(Some(TICK));
    let mut byte = [0];
    while !shared.closing.load(Ordering::SeqCst) {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
}

/// Reads the request line, the headers and the body. `None` when the client sent nothing that can be read
/// as a request, as the connection does that wakes the server to end it.
fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut head = Vec::new();
    let mut buffer = [0; 1024];
    let end = loop {
        if let Some(end) = head.windows(4).position(|window| window == b"\r\n\r\n") {
            break end + 4;
        }
        let read = stream.read(&mut buffer)?;
        if read == 0 || head.len() > LONGEST_HEAD {
            return Ok(None);
        }
        head.extend_from_slice(&buffer[..read]);
    };
    let mut body = head.split_off(end);
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(path)) = (first.next(), first.next()) else {
        return Ok(None);
    };
    let headers: Vec<(String, String)> = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, length)| length.parse().ok())
        .unwrap_or(0);
    if length > LONGEST_BODY {
        return Ok(None);
    }
    while body.len() < length {
        let read = stream.read(&mut buffer)?;
        if read == 0 {
            return Ok(None);
        }
        body.extend_from_slice(&buffer[..read]);
    }
    Ok(Some(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        body,
        at: Instant::now(),
    }))
}

/// Where the part begins that `Range: bytes=<from>-` asks for. `None` when the file has no such
/// byte, or when the header asks in another way.
fn first_byte(range: &str, whole: usize) -> Option<usize> {
    let from = range.strip_prefix("bytes=")?.strip_suffix('-')?;
    from.parse().ok().filter(|from| *from < whole)
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        302 => "Found",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Answer",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a client gets: the status line, the headers in lower case, and the body as far as it
    /// came before the connection ended.
    struct Got {
        status: u16,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    fn get(server: &Server, path: &str, headers: &[(&str, &str)]) -> Got {
        let mut stream = TcpStream::connect(server.address).unwrap();
        let mut request = format!("GET {path} HTTP/1.1\r\nHost: {}\r\n", server.host());
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        // A connection that the server cuts may end with an error instead of an end.
        let _ = stream.read_to_end(&mut answer);

        let end = answer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("the answer has a head");
        let head = String::from_utf8(answer[..end].to_vec()).unwrap();
        let mut lines = head.split("\r\n");
        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        Got {
            status: status.parse().unwrap(),
            headers: lines
                .map(|line| line.split_once(": ").unwrap())
                .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
                .collect(),
            body: answer[end + 4..].to_vec(),
        }
    }

    #[test]
    fn the_body_of_a_request_is_kept_also_when_it_comes_later() {
        let server = Server::start();
        server.serve("/form", [Answer::status(200)]);
        let mut stream = TcpStream::connect(server.address).unwrap();

        stream
            .write_all(b"POST /form HTTP/1.1\r\nContent-Length: 7\r\n\r\na=1")
            .unwrap();
        sleep(Duration::from_millis(30));
        stream.write_all(b"&b=2").unwrap();
        stream.read_to_end(&mut Vec::new()).unwrap();

        let asked = &server.requests()[0];
        assert_eq!(asked.method, "POST");
        assert_eq!(asked.body, b"a=1&b=2");
    }

    #[test]
    fn a_path_without_a_query_answers_every_query_that_has_no_answer_of_its_own() {
        let server = Server::start();
        server.serve("/a", [Answer::status(200)]);
        server.serve("/a?own=1", [Answer::status(201)]);

        let statuses =
            ["/a", "/a?x=1", "/a?own=1", "/b?x=1"].map(|path| get(&server, path, &[]).status);

        assert_eq!(statuses, [200, 200, 201, 404]);
        assert_eq!(server.requests_for("/a").len(), 3);
        assert_eq!(server.requests_for("/a?own=1").len(), 1);
    }

    #[test]
    fn a_file_is_sent_whole_with_its_length() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789")]);

        let got = get(&server, "/file", &[]);

        assert_eq!(got.status, 200);
        assert_eq!(got.headers["content-length"], "10");
        assert_eq!(got.body, b"0123456789");
    }

    #[test]
    fn a_range_gets_the_rest_of_the_file() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789")]);

        let got = get(&server, "/file", &[("Range", "bytes=4-")]);

        assert_eq!(got.status, 206);
        assert_eq!(got.headers["content-range"], "bytes 4-9/10");
        assert_eq!(got.headers["content-length"], "6");
        assert_eq!(got.body, b"456789");
    }

    #[test]
    fn a_range_behind_the_end_is_refused() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789")]);

        let got = get(&server, "/file", &[("Range", "bytes=10-")]);

        assert_eq!(got.status, 416);
        assert_eq!(got.headers["content-range"], "bytes */10");
        assert!(got.body.is_empty());
    }

    #[test]
    fn a_server_without_ranges_sends_the_whole_file() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789").without_ranges()]);

        let got = get(&server, "/file", &[("Range", "bytes=4-")]);

        assert_eq!(got.status, 200);
        assert_eq!(got.body, b"0123456789");
    }

    #[test]
    fn answers_come_in_their_order_and_the_last_one_stays() {
        let server = Server::start();
        server.serve(
            "/file",
            [
                Answer::status(503).header("Retry-After", "2"),
                Answer::file("there"),
            ],
        );

        let first = get(&server, "/file", &[]);
        let second = get(&server, "/file", &[]);
        let third = get(&server, "/file", &[]);

        assert_eq!(first.status, 503);
        assert_eq!(first.headers["retry-after"], "2");
        assert_eq!(second.body, b"there");
        assert_eq!(third.body, b"there");
    }

    #[test]
    fn a_path_nobody_named_is_not_found() {
        let server = Server::start();

        assert_eq!(get(&server, "/nothing", &[]).status, 404);
    }

    #[test]
    fn a_cut_answer_promises_everything_and_sends_a_part() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789").cut_after(3)]);

        let got = get(&server, "/file", &[]);

        assert_eq!(got.headers["content-length"], "10");
        assert_eq!(got.body, b"012");
    }

    #[test]
    fn a_stalled_answer_sends_a_part_and_ends_with_the_server() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789").stall_after(4)]);
        let mut stream = TcpStream::connect(server.address).unwrap();
        stream.write_all(b"GET /file HTTP/1.1\r\n\r\n").unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();

        let mut got = Vec::new();
        let waiting = stream.read_to_end(&mut got).unwrap_err();

        assert!(matches!(
            waiting.kind(),
            ErrorKind::WouldBlock | ErrorKind::TimedOut
        ));
        assert!(got.ends_with(b"\r\n\r\n0123"), "{got:?}");

        drop(server);
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut rest = Vec::new();
        let _ = stream.read_to_end(&mut rest);
        assert!(rest.is_empty());
    }

    #[test]
    fn an_answer_without_a_length_ends_with_the_connection() {
        let server = Server::start();
        server.serve("/file", [Answer::file("0123456789").without_length()]);

        let got = get(&server, "/file", &[]);

        assert!(!got.headers.contains_key("content-length"));
        assert_eq!(got.body, b"0123456789");
    }

    #[test]
    fn a_redirect_names_the_other_address() {
        let server = Server::start();
        server.serve("/old", [Answer::redirect("/new")]);

        let got = get(&server, "/old", &[]);

        assert_eq!(got.status, 302);
        assert_eq!(got.headers["location"], "/new");
    }

    #[test]
    fn every_request_is_kept_with_its_headers() {
        let server = Server::start();
        server.serve("/a", [Answer::file("a")]);

        get(&server, "/a?x=1", &[("User-Agent", "test/1")]);
        get(&server, "/a", &[("RANGE", "bytes=0-")]);

        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].path, "/a?x=1");
        assert_eq!(requests[0].header("user-agent"), Some("test/1"));
        assert_eq!(requests[1].header("Range"), Some("bytes=0-"));
        assert!(requests[1].at >= requests[0].at);
        assert_eq!(server.requests_for("/a?x=1").len(), 1);
        // Without a query it is every request for the path.
        assert_eq!(server.requests_for("/a").len(), 2);
    }

    #[test]
    fn the_server_counts_how_many_requests_it_answers_at_once() {
        let server = Server::start();
        server.serve(
            "/slow",
            [Answer::file("x").after(Duration::from_millis(300))],
        );

        thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| get(&server, "/slow", &[]));
            }
        });
        get(&server, "/slow", &[]);

        assert_eq!(server.most_at_once(), 3);
    }

    #[test]
    fn an_answer_waits_for_its_signal() {
        let server = Server::start();
        let signal = Arc::new(AtomicBool::new(false));
        server.serve("/file", [Answer::file("x").once(&signal)]);
        let mut stream = TcpStream::connect(server.address).unwrap();
        stream.write_all(b"GET /file HTTP/1.1\r\n\r\n").unwrap();

        let soon = Some(Duration::from_millis(200));
        stream.set_read_timeout(soon).unwrap();
        assert!(stream.read(&mut [0]).is_err());

        signal.store(true, Ordering::SeqCst);
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut got = String::new();
        stream.read_to_string(&mut got).unwrap();
        assert!(got.ends_with("\r\n\r\nx"), "{got}");
    }

    #[test]
    fn a_waiting_answer_does_not_keep_the_server_from_ending() {
        let never = Arc::new(AtomicBool::new(false));
        for slow in [
            Answer::file("x").after(Duration::from_secs(60)),
            Answer::file("x").once(&never),
        ] {
            let server = Server::start();
            server.serve("/slow", [slow]);
            let mut stream = TcpStream::connect(server.address).unwrap();
            stream.write_all(b"GET /slow HTTP/1.1\r\n\r\n").unwrap();
            while server.requests().is_empty() {
                sleep(TICK);
            }

            let closing = Instant::now();
            drop(server);

            assert!(closing.elapsed() < Duration::from_secs(5));
        }
    }
}
