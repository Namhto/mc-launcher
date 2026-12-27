//! The downloads against a server on this computer that fails, stalls and cuts connections on
//! purpose.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mc_launcher_test_server::{Answer, Server};
use sha1::{Digest, Sha1};
use sha2::Sha512;
use tempfile::TempDir;
use tokio::time::{sleep, timeout};

use super::*;

/// Far longer than anything here takes, and short enough for a test that hangs to fail.
const TOO_LONG: Duration = Duration::from_secs(30);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha1_of(content: &[u8]) -> String {
    hex(&Sha1::digest(content))
}

fn sha512_of(content: &[u8]) -> String {
    hex(&Sha512::digest(content))
}

/// Bytes that differ from place to place and from seed to seed, so that a part in the wrong place
/// or from another file is noticed.
fn some_bytes(length: usize, seed: u8) -> Vec<u8> {
    (0..length)
        .map(|at| (at * 31 + at / 251 + usize::from(seed) * 7) as u8)
        .collect()
}

/// A network with short pauses, its folders, and the lines it wrote into the log.
struct Bench {
    folder: TempDir,
    net: Net,
    notes: Arc<Mutex<Vec<String>>>,
}

fn quick() -> Settings {
    Settings {
        at_once_per_host: 4,
        tries: 4,
        connect_timeout: Duration::from_secs(5),
        silence: Duration::from_secs(5),
        first_pause: Duration::from_millis(10),
        longest_pause: Duration::from_millis(40),
        longest_wait: Duration::from_secs(5),
        http_to_this_computer: true,
    }
}

impl Bench {
    fn new(settings: Settings) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let notes = Arc::new(Mutex::new(Vec::new()));
        let net = {
            let notes = Arc::clone(&notes);
            Net::new(folder.path().join("partials"), settings, move |_, text| {
                lock(&notes).push(text);
            })
            .unwrap()
        };
        Self { folder, net, notes }
    }

    fn target(&self, name: &str) -> PathBuf {
        self.folder.path().join("files").join(name)
    }

    /// A download of this content from this path, checked by SHA-1.
    fn file(&self, server: &Server, path: &str, content: &[u8]) -> Download {
        Download {
            url: server.url(path),
            target: self.target(path.trim_start_matches('/')),
            expected: Expected::sha1(content.len() as u64, &sha1_of(content)).unwrap(),
        }
    }

    fn partial(&self, file: &Download) -> PathBuf {
        self.folder
            .path()
            .join("partials")
            .join(format!("{}.part", file.expected.name()))
    }

    /// The unfinished files that are there.
    fn partials(&self) -> Vec<String> {
        names_in(&self.folder.path().join("partials"))
    }

    fn notes(&self) -> Vec<String> {
        lock(&self.notes).clone()
    }

    async fn download(&self, file: &Download) -> Result<()> {
        let (transfer, cancel) = (Transfer::new(), CancellationToken::new());
        let fetching = self.net.download(file, &transfer, &cancel);
        timeout(TOO_LONG, fetching).await.expect("it ends")
    }

    /// Fetches the files side by side, and says how the downloads ended and how far they came.
    async fn download_all(&self, files: &[Download]) -> (Result<()>, Arc<Transfer>) {
        let (transfer, cancel) = (Arc::new(Transfer::new()), CancellationToken::new());
        let fetching = self.net.download_all(files.to_vec(), &transfer, &cancel);
        let ended = timeout(TOO_LONG, fetching).await.expect("it ends");
        (ended, transfer)
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Waits until something is true that another thread or task brings about.
async fn until(what: &str, mut is_true: impl FnMut() -> bool) {
    let began = Instant::now();
    while !is_true() {
        assert!(began.elapsed() < TOO_LONG, "waited too long for: {what}");
        sleep(Duration::from_millis(2)).await;
    }
}

// Moving a file into place

#[tokio::test]
async fn a_file_with_the_right_size_and_hash_is_moved_into_place() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(70_000, 1);
    server.serve("/a/b/mod.jar", [Answer::file(content.clone())]);
    let file = bench.file(&server, "/a/b/mod.jar", &content);
    let transfer = Transfer::new();

    bench
        .net
        .download(&file, &transfer, &CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert_eq!((transfer.done(), transfer.total()), (70_000, 70_000));
    assert_eq!(server.requests().len(), 1);
    assert_eq!(bench.notes(), [] as [&str; 0]);
}

#[tokio::test]
async fn a_file_is_checked_by_sha512_and_by_both_hashes_as_well() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 2);
    server.serve("/file", [Answer::file(content.clone())]);
    let size = content.len() as u64;

    for (name, expected) in [
        ("sha512", Expected::sha512(size, &sha512_of(&content))),
        (
            "both",
            Expected::both(size, &sha1_of(&content), &sha512_of(&content)),
        ),
    ] {
        let file = Download {
            url: server.url("/file"),
            target: bench.target(name),
            expected: expected.unwrap(),
        };

        bench.download(&file).await.unwrap();

        assert_eq!(fs::read(&file.target).unwrap(), content, "{name}");
    }
}

#[tokio::test]
async fn a_file_with_another_hash_is_refused_and_nothing_is_left() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let expected = some_bytes(5_000, 1);
    let sent = some_bytes(5_000, 2);
    server.serve("/file", [Answer::file(sent)]);
    let file = bench.file(&server, "/file", &expected);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert_eq!(
        error.message,
        "A file from the download server is not the one MC Launcher expected, so it was not \
         kept. Try again later."
    );
    // The server is named in the detail, and not in the message for the player.
    assert!(error.detail.contains(&server.host()), "{}", error.detail);
    assert!(error.detail.contains("its SHA-1 is"), "{}", error.detail);
    assert!(!file.target.exists());
    assert_eq!(bench.partials(), [] as [&str; 0]);
    // A wrong file is the same wrong file the next time, so the server is asked once.
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn with_two_hashes_a_file_that_matches_only_one_is_refused() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = Download {
        url: server.url("/file"),
        target: bench.target("file"),
        expected: Expected::both(5_000, &sha1_of(&content), &sha512_of(b"another")).unwrap(),
    };

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(error.detail.contains("its SHA-512 is"), "{}", error.detail);
    assert!(!file.target.exists());
}

#[tokio::test]
async fn a_file_that_is_refused_does_not_touch_the_one_already_in_place() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let expected = some_bytes(5_000, 1);
    server.serve("/file", [Answer::file(some_bytes(5_000, 2))]);
    let file = bench.file(&server, "/file", &expected);
    fs::create_dir_all(file.target.parent().unwrap()).unwrap();
    fs::write(&file.target, "the old file").unwrap();

    bench.download(&file).await.unwrap_err();

    assert_eq!(fs::read(&file.target).unwrap(), b"the old file");
}

#[tokio::test]
async fn a_file_that_fits_replaces_the_one_in_place() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = bench.file(&server, "/file", &content);
    fs::create_dir_all(file.target.parent().unwrap()).unwrap();
    fs::write(&file.target, "the old file").unwrap();

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
}

#[tokio::test]
async fn a_server_that_announces_another_size_is_refused_before_a_byte_is_kept() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let expected = some_bytes(5_000, 1);
    server.serve("/file", [Answer::file(some_bytes(9_000, 1))]);
    let file = bench.file(&server, "/file", &expected);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(
        error
            .detail
            .contains("the server has 9000 bytes, expected were 5000"),
        "{}",
        error.detail
    );
    assert!(!file.target.exists());
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn a_server_that_sends_more_than_expected_without_saying_so_is_cut_off() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let expected = some_bytes(5_000, 1);
    let sent = some_bytes(2_000_000, 1);
    server.serve("/file", [Answer::file(sent).without_length()]);
    let file = bench.file(&server, "/file", &expected);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(
        error.detail.contains("more than the 5000"),
        "{}",
        error.detail
    );
    assert!(!file.target.exists());
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn an_empty_file_is_checked_too_and_needs_no_request() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let file = bench.file(&server, "/empty", b"");
    let wrong = Download {
        target: bench.target("wrong"),
        expected: Expected::sha1(0, &sha1_of(b"not empty")).unwrap(),
        ..file.clone()
    };

    bench.download(&file).await.unwrap();
    let error = bench.download(&wrong).await.unwrap_err();

    assert_eq!(fs::read(&file.target).unwrap(), b"");
    assert_eq!(error.code, ErrorCode::WrongContent);
    assert!(!wrong.target.exists());
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert_eq!(server.requests().len(), 0);
    // Nothing was fetched, so the log does not speak of parts or of fetching anew.
    assert_eq!(bench.notes(), [] as [&str; 0]);
}

// Trying again

#[tokio::test]
async fn answers_of_the_5xx_kind_are_tried_again_with_growing_pauses() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        first_pause: Duration::from_millis(100),
        longest_pause: Duration::from_millis(400),
        ..quick()
    });
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(503),
            Answer::status(500),
            Answer::status(502),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let requests = server.requests();
    assert_eq!(requests.len(), 4);
    let pauses: Vec<_> = requests
        .windows(2)
        .map(|pair| pair[1].at.duration_since(pair[0].at).as_millis())
        .collect();
    // Each pause is between half and the whole of 100, 200 and 400 ms.
    assert!(pauses[0] >= 50, "{pauses:?}");
    assert!(pauses[1] >= 100, "{pauses:?}");
    assert!(pauses[2] >= 200, "{pauses:?}");
    let notes = bench.notes();
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[0].contains("status 503. Try 2 of 4"), "{notes:?}");
}

#[tokio::test]
async fn a_server_that_keeps_failing_ends_the_download_after_the_last_try() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve("/file", [Answer::status(503)]);
    let file = bench.file(&server, "/file", &content);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert_eq!(
        error.message,
        "The download server has a problem. Try again later."
    );
    assert!(error.detail.contains(&server.host()), "{}", error.detail);
    assert!(
        error.detail.ends_with("/file: status 503, after 4 tries"),
        "{}",
        error.detail
    );
    assert_eq!(server.requests().len(), 4);
    assert!(!file.target.exists());
}

#[tokio::test]
async fn an_answer_that_the_request_took_too_long_is_tried_again() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [Answer::status(408), Answer::file(content.clone())],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests().len(), 2);
    assert!(bench.notes()[0].contains("status 408"));
}

#[tokio::test]
async fn a_server_that_keeps_waiting_too_long_for_the_request_is_a_problem_of_the_connection() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/file", [Answer::status(408)]);
    let file = bench.file(&server, "/file", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert_eq!(
        error.message,
        "MC Launcher could not get a file from the download server. Check your internet \
         connection and try again."
    );
    assert_eq!(server.requests().len(), 4);
}

#[tokio::test]
async fn the_detail_names_the_server_that_answered_after_being_sent_on() {
    let (first, second) = (Server::start(), Server::start());
    let bench = Bench::new(quick());
    first.serve("/gone", [Answer::redirect(&second.url("/gone"))]);
    first.serve("/fails", [Answer::redirect(&second.url("/fails"))]);
    first.serve("/waits", [Answer::redirect(&second.url("/waits"))]);
    second.serve("/gone", [Answer::status(404)]);
    second.serve("/fails", [Answer::status(500)]);
    second.serve(
        "/waits",
        [Answer::status(429).header("Retry-After", "3600")],
    );
    let answered = format!(", answered by {}", second.host());

    let gone = bench.file(&first, "/gone", b"12345");
    let error = bench.download(&gone).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::Unavailable);
    assert_eq!(
        error.message,
        "A file that MC Launcher needs is not available from the download server."
    );
    assert_eq!(
        error.detail,
        format!("{}: status 404{answered}", first.url("/gone"))
    );

    let fails = bench.file(&first, "/fails", b"12345");
    let error = bench.download(&fails).await.unwrap_err();
    assert_eq!(
        error.detail,
        format!(
            "{}: status 500{answered}, after 4 tries",
            first.url("/fails")
        )
    );

    let waits = bench.file(&first, "/waits", b"12345");
    let error = bench.download(&waits).await.unwrap_err();
    assert_eq!(
        error.detail,
        format!(
            "{}: status 429{answered}, and the server asks to wait 3600 s",
            first.url("/waits")
        )
    );
    // No message for the player names a server.
    for server in [&first, &second] {
        assert!(!error.message.contains(&server.host()), "{}", error.message);
    }
}

#[tokio::test]
async fn a_part_that_nobody_asked_for_is_not_taken() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [Answer::status(206)
            .header("Content-Range", "bytes 0-4999/5000")
            .body(content.clone())],
    );
    let file = bench.file(&server, "/file", &content);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(error.detail.ends_with("status 206"), "{}", error.detail);
    assert!(!file.target.exists());
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_server_that_does_not_answer_in_time_is_asked_again() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        silence: Duration::from_secs(1),
        ..quick()
    });
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [
            Answer::file(content.clone()).after(Duration::from_secs(20)),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests().len(), 2);
    assert!(bench.notes()[0].contains("no answer in 1s"));
}

#[tokio::test]
async fn a_server_that_goes_silent_in_the_middle_is_asked_for_the_rest() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        silence: Duration::from_secs(1),
        ..quick()
    });
    let content = some_bytes(50_000, 1);
    server.serve(
        "/file",
        [
            Answer::file(content.clone()).stall_after(20_000),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].header("range"), Some("bytes=20000-"));
    assert!(bench.notes()[0].contains("nothing came for 1s"));
}

#[tokio::test]
async fn a_server_that_cannot_be_reached_is_a_problem_of_the_connection() {
    // The port of a server that has ended: nobody listens there.
    let gone = Server::start();
    let url = gone.url("/file");
    drop(gone);
    let bench = Bench::new(Settings {
        tries: 2,
        connect_timeout: Duration::from_millis(300),
        ..quick()
    });
    let file = Download {
        url,
        target: bench.target("file"),
        expected: Expected::sha1(5, &sha1_of(b"12345")).unwrap(),
    };

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert_eq!(
        error.message,
        "MC Launcher could not get a file from the download server. Check your internet \
         connection and try again."
    );
    assert!(error.detail.contains("after 2 tries"), "{}", error.detail);
    assert_eq!(bench.notes().len(), 1);
}

#[tokio::test]
async fn an_answer_that_says_no_is_not_asked_for_again() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/forbidden", [Answer::status(403)]);

    for path in ["/gone", "/forbidden"] {
        let file = bench.file(&server, path, b"12345");

        let error = bench.download(&file).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Unavailable, "{path}");
        assert_eq!(server.requests_for(path).len(), 1, "{path}");
        assert!(!file.target.exists());
    }
}

// A server that asks to wait

#[tokio::test]
async fn a_429_waits_as_long_as_the_server_asks() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(429).header("Retry-After", "1"),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    let waited = requests[1].at.duration_since(requests[0].at);
    // The usual pause would have been 10 ms.
    assert!(waited >= Duration::from_millis(1000), "{waited:?}");
    assert!(waited < Duration::from_millis(3000), "{waited:?}");
    assert_eq!(fs::read(&file.target).unwrap(), content);
}

#[tokio::test]
async fn a_429_in_the_way_of_modrinth_is_waited_out_as_well() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(429).header("X-Ratelimit-Reset", "1"),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    let requests = server.requests();
    let waited = requests[1].at.duration_since(requests[0].at);
    assert!(waited >= Duration::from_millis(1000), "{waited:?}");
}

#[tokio::test]
async fn while_a_server_asks_to_wait_no_other_download_asks_it_either() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        at_once_per_host: 1,
        ..quick()
    });
    let (first, second) = (some_bytes(5_000, 1), some_bytes(5_000, 2));
    server.serve(
        "/first",
        [
            Answer::status(429).header("Retry-After", "1"),
            Answer::file(first.clone()),
        ],
    );
    server.serve("/second", [Answer::file(second.clone())]);
    let (first, second) = (
        bench.file(&server, "/first", &first),
        bench.file(&server, "/second", &second),
    );

    let refused = {
        let (net, first) = (bench.net.clone(), first.clone());
        tokio::spawn(async move {
            net.download(&first, &Transfer::new(), &CancellationToken::new())
                .await
        })
    };
    until("the server has asked to wait", || !bench.notes().is_empty()).await;
    bench.download(&second).await.unwrap();
    timeout(TOO_LONG, refused).await.unwrap().unwrap().unwrap();

    let refused = server.requests_for("/first")[0].at;
    let other = server.requests_for("/second")[0].at;
    let waited = other.duration_since(refused);
    assert!(waited >= Duration::from_millis(1000), "{waited:?}");
}

#[tokio::test]
async fn a_503_with_a_time_to_wait_is_waited_out_too() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(503).header("Retry-After", "1"),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    let requests = server.requests();
    let waited = requests[1].at.duration_since(requests[0].at);
    assert!(waited >= Duration::from_millis(1000), "{waited:?}");
}

#[tokio::test]
async fn a_429_that_names_no_time_gets_the_usual_pause() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [Answer::status(429), Answer::file(content.clone())],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    let requests = server.requests();
    let waited = requests[1].at.duration_since(requests[0].at);
    assert!(waited < Duration::from_millis(900), "{waited:?}");
}

#[tokio::test]
async fn a_server_that_asks_to_wait_longer_than_the_limit_ends_the_download() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/file", [Answer::status(429).header("Retry-After", "3600")]);
    let file = bench.file(&server, "/file", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert_eq!(
        error.message,
        "The download server is busy and asks to wait 60 minutes. Try again later."
    );
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_reset_time_too_large_to_be_a_moment_ends_the_download_with_an_error() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let files: Vec<_> = ["1798761660000", "18446744073709551615"]
        .into_iter()
        .map(|reset| {
            let path = format!("/reset-{reset}");
            let refusal = Answer::status(429).header("X-Ratelimit-Reset", reset);
            server.serve(&path, [refusal]);
            bench.file(&server, &path, b"12345")
        })
        .collect();

    for file in &files {
        let error = bench.download(file).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Network);
        assert_eq!(
            error.message,
            "The download server is busy and asks to wait a long time. Try again later."
        );
    }
    let (ended, _) = bench.download_all(&files).await;
    assert_eq!(ended.unwrap_err().code, ErrorCode::Network);
}

#[tokio::test]
async fn a_server_that_asks_to_wait_no_time_at_all_still_gets_the_usual_pause() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        first_pause: Duration::from_millis(200),
        longest_pause: Duration::from_millis(200),
        ..quick()
    });
    let content = some_bytes(5_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(503).header("Retry-After", "0"),
            Answer::status(429).header("Retry-After", "Thu, 01 Jan 2026 00:00:00 GMT"),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    for pair in requests.windows(2) {
        let waited = pair[1].at.duration_since(pair[0].at);
        assert!(waited >= Duration::from_millis(100), "{waited:?}");
    }
}

#[tokio::test]
async fn a_server_that_keeps_saying_it_is_asked_too_often_is_called_busy() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/file", [Answer::status(429)]);
    let file = bench.file(&server, "/file", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert_eq!(
        error.message,
        "The download server is busy. Try again later."
    );
    assert_eq!(server.requests().len(), 4);
}

#[tokio::test]
async fn the_server_that_was_asked_too_often_is_the_one_left_alone_also_after_being_sent_on() {
    let (first, second) = (Server::start(), Server::start());
    let bench = Bench::new(quick());
    let (moved, direct) = (some_bytes(5_000, 1), some_bytes(5_000, 2));
    first.serve("/moved", [Answer::redirect(&second.url("/file"))]);
    second.serve(
        "/file",
        [
            Answer::status(429).header("Retry-After", "1"),
            Answer::file(moved.clone()),
        ],
    );
    second.serve("/direct", [Answer::file(direct.clone())]);
    let (moved, direct) = (
        bench.file(&first, "/moved", &moved),
        bench.file(&second, "/direct", &direct),
    );

    let sent_on = {
        let (net, moved) = (bench.net.clone(), moved.clone());
        tokio::spawn(async move {
            net.download(&moved, &Transfer::new(), &CancellationToken::new())
                .await
        })
    };
    until("the second server has asked to wait", || {
        !bench.notes().is_empty()
    })
    .await;
    bench.download(&direct).await.unwrap();
    timeout(TOO_LONG, sent_on).await.unwrap().unwrap().unwrap();

    let refused = second.requests_for("/file")[0].at;
    let other = second.requests_for("/direct")[0].at;
    let waited = other.duration_since(refused);
    assert!(waited >= Duration::from_millis(1000), "{waited:?}");
}

// Going on from where a download stopped

#[tokio::test]
async fn a_connection_that_is_cut_goes_on_from_where_it_stopped() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    server.serve(
        "/file",
        [
            Answer::file(content.clone()).cut_after(30_000),
            Answer::file(content.clone()).cut_after(50_000),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);
    let transfer = Transfer::new();

    bench
        .net
        .download(&file, &transfer, &CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let ranges: Vec<_> = server
        .requests()
        .iter()
        .map(|request| request.header("range").map(str::to_owned))
        .collect();
    assert_eq!(
        ranges,
        [
            None,
            Some("bytes=30000-".to_owned()),
            Some("bytes=80000-".to_owned())
        ]
    );
    assert_eq!(transfer.done(), 100_000);
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn a_download_that_failed_is_finished_by_the_next_call() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    server.serve(
        "/file",
        [
            Answer::file(content.clone()).cut_after(30_000),
            Answer::status(503),
        ],
    );
    let file = bench.file(&server, "/file", &content);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert!(!file.target.exists());
    assert_eq!(fs::read(bench.partial(&file)).unwrap(), content[..30_000]);

    server.serve("/file", [Answer::file(content.clone())]);
    let asked_before = server.requests().len();
    let transfer = Transfer::new();
    bench
        .net
        .download(&file, &transfer, &CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let requests = server.requests();
    assert_eq!(requests.len(), asked_before + 1);
    assert_eq!(
        requests.last().unwrap().header("range"),
        Some("bytes=30000-")
    );
    assert_eq!((transfer.done(), transfer.total()), (100_000, 100_000));
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn a_try_that_brought_new_bytes_does_not_count_towards_giving_up() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        tries: 2,
        ..quick()
    });
    let content = some_bytes(60_000, 1);
    // Six connections in a row are cut, each after another 10 000 bytes.
    server.serve("/file", [Answer::file(content.clone()).cut_after(10_000)]);
    let file = bench.file(&server, "/file", &content);

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests().len(), 6);
}

#[tokio::test]
async fn getting_only_as_far_as_before_counts_towards_giving_up() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    // A server without ranges sends the file from its start each time. Its connections are cut in
    // turn after 30 000 and after 20 000 bytes, so every second try gets further than the one
    // before it, and none gets further than the first.
    let mut answers = Vec::new();
    for _ in 0..20 {
        for cut in [30_000, 20_000] {
            answers.push(
                Answer::file(content.clone())
                    .without_ranges()
                    .cut_after(cut),
            );
        }
    }
    server.serve("/file", answers);
    let file = bench.file(&server, "/file", &content);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Network);
    assert_eq!(server.requests().len(), 4);
    assert!(!file.target.exists());
}

#[tokio::test]
async fn a_server_without_ranges_sends_the_file_again_from_the_start() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    server.serve(
        "/file",
        [
            Answer::file(content.clone()).cut_after(30_000),
            Answer::file(content.clone()).without_ranges(),
        ],
    );
    let file = bench.file(&server, "/file", &content);
    let transfer = Transfer::new();

    bench
        .net
        .download(&file, &transfer, &CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests()[1].header("range"), Some("bytes=30000-"));
    assert_eq!(transfer.done(), 100_000);
}

#[tokio::test]
async fn a_part_of_another_file_is_noticed_and_the_file_is_fetched_anew() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = bench.file(&server, "/file", &content);
    // What an earlier run left, from a file that the server has replaced since.
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), some_bytes(30_000, 9)).unwrap();

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let ranges: Vec<_> = server
        .requests()
        .iter()
        .map(|request| request.header("range").map(str::to_owned))
        .collect();
    assert_eq!(ranges, [Some("bytes=30000-".to_owned()), None]);
    assert!(bench.notes()[0].contains("did not fit together"));
}

#[tokio::test]
async fn after_a_fresh_start_new_bytes_count_as_getting_further_again() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    // The rest of the old part, then the file from its start on a connection that is cut after
    // every 15 000 bytes: seven tries, each of which brings something new.
    let mut answers = vec![Answer::file(content.clone())];
    answers.extend((0..6).map(|_| Answer::file(content.clone()).cut_after(15_000)));
    answers.push(Answer::file(content.clone()));
    server.serve("/file", answers);
    let file = bench.file(&server, "/file", &content);
    // What an earlier run left, from a file that the server has replaced since.
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), some_bytes(90_000, 9)).unwrap();

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let ranges: Vec<_> = server
        .requests()
        .iter()
        .map(|request| request.header("range").map(str::to_owned))
        .collect();
    assert_eq!(ranges.len(), 8);
    assert_eq!(ranges[0], Some("bytes=90000-".to_owned()));
    assert_eq!(ranges[1], None);
    assert_eq!(ranges[7], Some("bytes=90000-".to_owned()));
}

#[tokio::test]
async fn a_file_that_is_wrong_even_after_a_fresh_start_is_refused() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let expected = some_bytes(100_000, 1);
    let sent = some_bytes(100_000, 2);
    server.serve(
        "/file",
        [
            Answer::file(sent.clone()).cut_after(30_000),
            Answer::file(sent.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &expected);

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    // The cut one, the rest, and one fresh start.
    assert_eq!(server.requests().len(), 3);
    assert!(!file.target.exists());
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn a_complete_file_from_an_earlier_run_is_checked_and_placed_without_a_request() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    let file = bench.file(&server, "/file", &content);
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), &content).unwrap();
    let transfer = Transfer::new();

    bench
        .net
        .download(&file, &transfer, &CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests().len(), 0);
    assert_eq!((transfer.done(), transfer.total()), (100_000, 100_000));
}

#[tokio::test]
async fn an_unfinished_file_that_is_too_long_is_thrown_away() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(10_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = bench.file(&server, "/file", &content);
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), some_bytes(10_001, 1)).unwrap();

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests()[0].header("range"), None);
}

#[tokio::test]
async fn a_server_that_has_no_such_part_is_asked_for_the_whole_file() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(10_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(416).header("Content-Range", "bytes */10000"),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), &content[..4_000]).unwrap();

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].header("range"), Some("bytes=4000-"));
    assert_eq!(requests[1].header("range"), None);
}

#[tokio::test]
async fn a_server_that_goes_on_at_another_place_is_asked_for_the_whole_file() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(10_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(206)
                .header("Content-Range", "bytes 5000-9999/10000")
                .body(&content[5_000..]),
            Answer::file(content.clone()),
        ],
    );
    let file = bench.file(&server, "/file", &content);
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), &content[..4_000]).unwrap();

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests()[1].header("range"), None);
}

#[tokio::test]
async fn a_server_whose_file_has_another_size_now_is_refused_when_it_goes_on() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(10_000, 1);
    server.serve("/file", [Answer::file(some_bytes(12_000, 1))]);
    let file = bench.file(&server, "/file", &content);
    fs::create_dir_all(bench.folder.path().join("partials")).unwrap();
    fs::write(bench.partial(&file), &content[..4_000]).unwrap();

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

// Cancelling

#[tokio::test]
async fn cancelling_in_the_middle_of_a_file_leaves_nothing_behind() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    server.serve("/file", [Answer::file(content.clone()).stall_after(40_000)]);
    let file = bench.file(&server, "/file", &content);
    let cancel = CancellationToken::new();
    let transfer = Arc::new(Transfer::new());

    let fetching = {
        let (net, file, cancel) = (bench.net.clone(), file.clone(), cancel.clone());
        let transfer = Arc::clone(&transfer);
        tokio::spawn(async move { net.download(&file, &transfer, &cancel).await })
    };
    until("the first part is on the disk", || {
        fs::metadata(bench.partial(&file)).is_ok_and(|partial| partial.len() == 40_000)
    })
    .await;
    assert_eq!(transfer.done(), 40_000);
    let cancelled = Instant::now();
    cancel.cancel();
    let error = timeout(TOO_LONG, fetching)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    // It does not wait for the server, which would stay silent for 5 more seconds.
    assert!(cancelled.elapsed() < Duration::from_secs(2));
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert!(!file.target.exists());
    assert_eq!(transfer.done(), 0);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn cancelling_while_the_server_does_not_answer_ends_at_once() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve(
        "/file",
        [Answer::file("12345").after(Duration::from_secs(20))],
    );
    let file = bench.file(&server, "/file", b"12345");
    let cancel = CancellationToken::new();

    let fetching = {
        let (net, file, cancel) = (bench.net.clone(), file.clone(), cancel.clone());
        tokio::spawn(async move { net.download(&file, &Transfer::new(), &cancel).await })
    };
    until("the request has come", || !server.requests().is_empty()).await;
    let cancelled = Instant::now();
    cancel.cancel();
    let error = timeout(TOO_LONG, fetching)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    assert!(cancelled.elapsed() < Duration::from_secs(2));
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn cancelling_during_a_pause_ends_at_once_and_removes_the_part_that_came() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        first_pause: Duration::from_secs(20),
        longest_pause: Duration::from_secs(20),
        ..quick()
    });
    let content = some_bytes(100_000, 1);
    server.serve("/file", [Answer::file(content.clone()).cut_after(40_000)]);
    let file = bench.file(&server, "/file", &content);
    let cancel = CancellationToken::new();

    let fetching = {
        let (net, file, cancel) = (bench.net.clone(), file.clone(), cancel.clone());
        tokio::spawn(async move { net.download(&file, &Transfer::new(), &cancel).await })
    };
    until("the pause has begun", || !bench.notes().is_empty()).await;
    assert_eq!(bench.partials().len(), 1);
    cancel.cancel();
    let error = timeout(TOO_LONG, fetching)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_download_that_is_cancelled_before_it_begins_removes_what_an_earlier_try_left() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        tries: 1,
        ..quick()
    });
    let content = some_bytes(100_000, 1);
    server.serve("/file", [Answer::file(content.clone()).cut_after(40_000)]);
    let file = bench.file(&server, "/file", &content);
    bench.download(&file).await.unwrap_err();
    assert_eq!(bench.partials().len(), 1);
    let cancel = CancellationToken::new();
    cancel.cancel();

    let error = bench
        .net
        .download(&file, &Transfer::new(), &cancel)
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_download_that_is_cancelled_while_another_one_writes_its_file_leaves_that_file_alone() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(100_000, 1);
    server.serve("/file", [Answer::file(content.clone()).stall_after(40_000)]);
    let file = bench.file(&server, "/file", &content);
    let first = {
        let (net, file) = (bench.net.clone(), file.clone());
        tokio::spawn(async move {
            net.download(&file, &Transfer::new(), &CancellationToken::new())
                .await
        })
    };
    let partial = bench.partial(&file);
    until("the first one has written", || {
        fs::metadata(&partial).is_ok_and(|part| part.len() == 40_000)
    })
    .await;
    let cancel = CancellationToken::new();
    cancel.cancel();

    let error = bench
        .net
        .download(&file, &Transfer::new(), &cancel)
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(fs::metadata(&partial).unwrap().len(), 40_000);
    first.abort();
}

#[tokio::test]
async fn a_download_that_is_cancelled_before_it_begins_asks_nobody() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let file = bench.file(&server, "/file", b"12345");
    let cancel = CancellationToken::new();
    cancel.cancel();

    let error = bench
        .net
        .download(&file, &Transfer::new(), &cancel)
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(server.requests().len(), 0);
}

#[tokio::test]
async fn cancelling_many_downloads_leaves_no_unfinished_file_and_keeps_what_was_done() {
    // The file that gets done has a server of its own, so that it does not wait for a place
    // behind the ones that stall.
    let (server, other) = (Server::start(), Server::start());
    let bench = Bench::new(Settings {
        at_once_per_host: 2,
        ..quick()
    });
    let done = some_bytes(20_000, 1);
    other.serve("/done", [Answer::file(done.clone())]);
    let mut files = vec![bench.file(&other, "/done", &done)];
    for number in 2..=6 {
        let content = some_bytes(20_000, number);
        let path = format!("/stalls-{number}");
        server.serve(&path, [Answer::file(content.clone()).stall_after(8_000)]);
        files.push(bench.file(&server, &path, &content));
    }
    let cancel = CancellationToken::new();

    let fetching = {
        let (net, files, cancel) = (bench.net.clone(), files.clone(), cancel.clone());
        tokio::spawn(async move {
            net.download_all(files, &Arc::new(Transfer::new()), &cancel)
                .await
        })
    };
    until("one is done and two are in the middle", || {
        files[0].target.exists()
            && bench.partials().len() == 2
            && files[1..]
                .iter()
                .filter(|file| {
                    fs::metadata(bench.partial(file)).is_ok_and(|partial| partial.len() == 8_000)
                })
                .count()
                == 2
    })
    .await;
    cancel.cancel();
    let error = timeout(TOO_LONG, fetching)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(bench.partials(), [] as [&str; 0]);
    assert_eq!(names_in(&bench.target("")), ["done"]);
    // The three that waited for a place never asked.
    assert_eq!(server.requests().len(), 2);
    assert_eq!(server.most_at_once(), 2);
}

// Side by side

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn downloads_run_side_by_side_up_to_the_limit_of_each_server() {
    let (one, other) = (Server::start(), Server::start());
    let bench = Bench::new(Settings {
        at_once_per_host: 3,
        ..quick()
    });
    let mut files = Vec::new();
    for number in 0..12 {
        for (index, server) in [&one, &other].into_iter().enumerate() {
            let content = some_bytes(3_000, number * 2 + index as u8);
            let path = format!("/file-{number}");
            server.serve(
                &path,
                [Answer::file(content.clone()).after(Duration::from_millis(150))],
            );
            let mut file = bench.file(server, &path, &content);
            file.target = bench.target(&format!("{}-{number}", server.host().replace(':', "-")));
            files.push(file);
        }
    }
    let began = Instant::now();

    let (ended, transfer) = bench.download_all(&files).await;
    ended.unwrap();

    // Each server answered three at a time: never more, and not one after the other.
    assert_eq!(one.most_at_once(), 3);
    assert_eq!(other.most_at_once(), 3);
    // One after the other, 24 answers of 150 ms would take 3.6 s. Three at a time against two
    // servers, they take 0.6 s.
    assert!(
        began.elapsed() < Duration::from_millis(2500),
        "{:?}",
        began.elapsed()
    );
    for file in &files {
        assert!(file.expected.fits(&file.target).unwrap());
    }
    assert_eq!((transfer.done(), transfer.total()), (72_000, 72_000));
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn the_first_error_ends_the_other_downloads_and_their_parts_stay_for_the_next_try() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let (slow, gone) = (some_bytes(50_000, 1), some_bytes(50_000, 2));
    server.serve("/slow", [Answer::file(slow.clone()).stall_after(20_000)]);
    server.serve(
        "/gone",
        [Answer::status(404).after(Duration::from_millis(300))],
    );
    let files = vec![
        bench.file(&server, "/slow", &slow),
        bench.file(&server, "/gone", &gone),
    ];

    let (ended, transfer) = bench.download_all(&files).await;
    let error = ended.unwrap_err();

    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(
        error.detail.contains("/gone: status 404"),
        "{}",
        error.detail
    );
    assert_eq!(fs::read(bench.partial(&files[0])).unwrap(), slow[..20_000]);
    assert_eq!(transfer.total(), 100_000);
    assert_eq!(transfer.done(), 20_000);
}

#[tokio::test]
async fn the_same_content_for_two_places_is_fetched_for_each_without_mixing() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(200_000, 1);
    server.serve(
        "/file",
        [Answer::file(content.clone()).after(Duration::from_millis(50))],
    );
    let first = bench.file(&server, "/file", &content);
    let second = Download {
        target: bench.target("second"),
        ..first.clone()
    };

    let files = [first.clone(), second.clone()];
    bench.download_all(&files).await.0.unwrap();

    assert_eq!(fs::read(&first.target).unwrap(), content);
    assert_eq!(fs::read(&second.target).unwrap(), content);
    // One waited for the other, as both write the same unfinished file.
    assert_eq!(server.most_at_once(), 1);
}

#[tokio::test]
async fn a_file_that_is_in_its_place_is_not_asked_for() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(50_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let file = bench.file(&server, "/file", &content);
    bench.download(&file).await.unwrap();
    // What another download of the same content left.
    fs::write(bench.partial(&file), &content[..100]).unwrap();

    let (ended, transfer) = bench.download_all(std::slice::from_ref(&file)).await;

    assert_eq!(ended, Ok(()));
    assert_eq!((transfer.done(), transfer.total()), (50_000, 50_000));
    assert_eq!(server.requests().len(), 1);
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn whoever_waited_for_a_download_of_the_same_file_does_not_fetch_it_again() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(50_000, 1);
    server.serve(
        "/file",
        [Answer::file(content.clone()).after(Duration::from_millis(50))],
    );
    let file = bench.file(&server, "/file", &content);

    let (first, second) = tokio::join!(bench.download(&file), bench.download(&file));

    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!(fs::read(&file.target).unwrap(), content);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn no_download_at_all_is_done_at_once() {
    let bench = Bench::new(quick());

    let (ended, transfer) = bench.download_all(&[]).await;

    assert_eq!(ended, Ok(()));
    assert_eq!((transfer.done(), transfer.total()), (0, 0));
}

// What a request carries, and where it may go

#[tokio::test]
async fn every_request_says_who_asks() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(50_000, 1);
    server.serve(
        "/file",
        [
            Answer::status(503),
            Answer::file(content.clone()).cut_after(10_000),
            Answer::file(content.clone()),
        ],
    );
    server.serve("/moved", [Answer::redirect("/file")]);
    let file = bench.file(&server, "/moved", &content);

    bench.download(&file).await.unwrap();

    let requests = server.requests();
    assert!(requests.len() >= 6, "{}", requests.len());
    for request in &requests {
        assert_eq!(request.header("user-agent"), Some(USER_AGENT));
        assert_eq!(request.header("accept-encoding"), Some("identity"));
        assert_eq!(request.header("referer"), None);
    }
}

#[test]
fn the_launcher_names_its_project_its_version_and_where_to_find_it() {
    assert_eq!(
        USER_AGENT,
        format!(
            "Namhto/mc-launcher/{} (github.com/Namhto/mc-launcher)",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[tokio::test]
async fn a_server_may_send_the_launcher_on_to_where_the_file_is() {
    let (first, second) = (Server::start(), Server::start());
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    first.serve("/file", [Answer::redirect(&second.url("/elsewhere?key=1"))]);
    second.serve("/elsewhere?key=1", [Answer::file(content.clone())]);
    let file = bench.file(&first, "/file", &content);

    bench.download(&file).await.unwrap();

    assert_eq!(fs::read(&file.target).unwrap(), content);
}

#[tokio::test]
async fn a_server_that_sends_the_launcher_on_to_plain_http_elsewhere_is_not_followed() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/file", [Answer::redirect("http://example.invalid/file")]);
    let file = bench.file(&server, "/file", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(
        error.detail.contains("an address it may not ask"),
        "{}",
        error.detail
    );
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn a_server_that_sends_the_launcher_in_circles_is_given_up() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/file", [Answer::redirect("/file")]);
    let file = bench.file(&server, "/file", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Unavailable);
    assert!(error.detail.contains("too many times"), "{}", error.detail);
    assert_eq!(server.requests().len(), MOST_REDIRECTS + 1);
}

#[tokio::test]
async fn plain_http_to_this_computer_is_refused_unless_it_is_switched_on() {
    let server = Server::start();
    let bench = Bench::new(Settings {
        http_to_this_computer: false,
        ..quick()
    });
    server.serve("/file", [Answer::file("12345")]);
    let file = bench.file(&server, "/file", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(error.detail.contains("switched off"), "{}", error.detail);
    assert_eq!(server.requests().len(), 0);
    assert!(!file.target.exists());
}

#[test]
fn the_numbers_the_launcher_works_by_are_the_ones_the_documents_name() {
    let settings = Settings::default();

    assert_eq!(settings.at_once_per_host, 8);
    assert_eq!(settings.tries, 5);
    assert_eq!(settings.connect_timeout, Duration::from_secs(15));
    assert_eq!(settings.silence, Duration::from_secs(30));
    assert_eq!(settings.first_pause, Duration::from_millis(500));
    assert_eq!(settings.longest_pause, Duration::from_secs(8));
    assert_eq!(settings.longest_wait, Duration::from_secs(300));
    assert!(!settings.http_to_this_computer);
}

#[tokio::test]
async fn an_address_that_may_not_be_asked_is_refused_without_a_request() {
    let bench = Bench::new(quick());
    let file = Download {
        url: "http://example.invalid/file?key=secret".to_owned(),
        target: bench.target("file"),
        expected: Expected::sha1(5, &sha1_of(b"12345")).unwrap(),
    };

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(!error.detail.contains("secret"), "{}", error.detail);
    assert_eq!(bench.partials(), [] as [&str; 0]);
}

#[tokio::test]
async fn what_follows_the_question_mark_of_an_address_stays_out_of_errors_and_the_log() {
    let server = Server::start();
    let bench = Bench::new(quick());
    server.serve("/file?key=secret", [Answer::status(503)]);
    let file = bench.file(&server, "/file?key=secret", b"12345");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(server.requests_for("/file?key=secret").len(), 4);
    assert!(!error.to_string().contains("secret"), "{error}");
    let notes = bench.notes();
    assert_eq!(notes.len(), 3);
    assert!(!notes.concat().contains("secret"), "{notes:?}");
    assert!(notes[0].contains("/file: status 503"), "{notes:?}");
}

#[tokio::test]
async fn a_target_that_cannot_be_written_is_a_problem_of_the_disk_and_the_file_stays_for_later() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let content = some_bytes(5_000, 1);
    server.serve("/file", [Answer::file(content.clone())]);
    let mut file = bench.file(&server, "/file", &content);
    // A file where the folder of the target would have to be.
    fs::write(bench.folder.path().join("in-the-way"), "").unwrap();
    file.target = bench.folder.path().join("in-the-way").join("file");

    let error = bench.download(&file).await.unwrap_err();

    assert_eq!(error.code, ErrorCode::Storage);
    assert_eq!(
        error.message,
        "MC Launcher could not save a file it downloaded. Check that the disk is not full."
    );
    assert_eq!(fs::read(bench.partial(&file)).unwrap(), content);
}

#[tokio::test]
async fn the_folder_of_the_unfinished_files_may_be_deleted_between_downloads() {
    let server = Server::start();
    let bench = Bench::new(quick());
    let (first, second) = (some_bytes(5_000, 1), some_bytes(5_000, 2));
    server.serve("/first", [Answer::file(first.clone())]);
    server.serve("/second", [Answer::file(second.clone())]);

    bench
        .download(&bench.file(&server, "/first", &first))
        .await
        .unwrap();
    fs::remove_dir_all(bench.folder.path().join("partials")).unwrap();
    bench
        .download(&bench.file(&server, "/second", &second))
        .await
        .unwrap();
    fs::remove_dir_all(bench.folder.path().join("partials")).unwrap();
    bench
        .download(&bench.file(&server, "/empty", b""))
        .await
        .unwrap();

    assert_eq!(names_in(&bench.target("")), ["empty", "first", "second"]);
}
