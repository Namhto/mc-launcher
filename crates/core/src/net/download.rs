//! One download, from the first request to the file in its place.
//!
//! The bytes go into an unfinished file in the download cache, named after the hash that is
//! expected. A try that fails leaves that file as it is, and the next try, now or in a later run of
//! the launcher, asks the server for the rest. When the file is complete it is read again from the
//! disk, and only a file with the expected size and hashes is moved to its place.

use std::fs::{self, File};
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, HeaderMap, RANGE};
use tokio::io::AsyncWriteExt;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::Inner;
use super::address::{self, Address};
use super::expected::Expected;
use super::host::Host;
use super::retry::{self, Said};
use crate::error::{Error, ErrorCode};
use crate::event::LogLevel;
use crate::store::patiently;
use crate::text::{fill, say};

/// One file to fetch.
#[derive(Debug, Clone)]
pub struct Download {
    /// Where the file is. Only https, and http to this computer, are asked.
    pub url: String,
    /// Where the file goes, with its full path. Folders that are missing are created, and a file
    /// that is there is replaced.
    pub target: PathBuf,
    pub expected: Expected,
}

/// How far a group of downloads is, in bytes. The numbers can be read at any time while the
/// downloads run. `done` goes back when a part of a file has to be fetched again.
#[derive(Debug, Default)]
pub struct Transfer {
    total: AtomicU64,
    done: AtomicU64,
}

impl Transfer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The size of all files that were handed over so far.
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    /// The bytes that are on the disk so far, counting what an earlier run left.
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    pub(super) fn expect(&self, bytes: u64) {
        self.total.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// Why a download ended without its file.
#[derive(Debug)]
pub(super) enum Stopped {
    /// Whoever asked for the download cancelled it.
    Cancelled,
    /// Another download of the same group failed, so this one was not finished.
    Halted,
    Failed(Error),
}

/// The two signals that end a download early.
#[derive(Clone, Copy)]
pub(super) struct Stops<'a> {
    pub cancel: &'a CancellationToken,
    pub halt: &'a CancellationToken,
}

impl Stops<'_> {
    /// Waits for something that takes time, and gives up as soon as one of the signals comes.
    /// Only waiting for the network or for a pause goes through here, never a write to the disk.
    async fn unless<T>(self, waiting: impl Future<Output = T>) -> Result<T, Stopped> {
        tokio::select! {
            biased;
            () = self.cancel.cancelled() => Err(Stopped::Cancelled),
            () = self.halt.cancelled() => Err(Stopped::Halted),
            done = waiting => Ok(done),
        }
    }
}

/// How one request ended.
enum Try {
    /// The unfinished file has all its bytes.
    Complete,
    /// It did not work this time, and another try may.
    Again(Again),
}

struct Again {
    /// For the log.
    reason: String,
    /// What is wrong, as far as the try told.
    trouble: Trouble,
    wait: Wait,
}

enum Trouble {
    /// No answer, or one that broke off.
    Connection,
    /// The server answered that it cannot help right now.
    Server,
    /// The server answered that it is asked too often.
    Busy,
}

/// How long to wait before the next try.
enum Wait {
    /// The usual pause, or what the server asked for when that is longer.
    AtLeast(Duration),
    /// No pause: the next try asks in another way than this one did.
    No,
}

fn again(reason: impl Into<String>) -> Try {
    Try::Again(Again {
        reason: reason.into(),
        trouble: Trouble::Connection,
        wait: Wait::AtLeast(Duration::ZERO),
    })
}

struct Job<'a> {
    net: &'a Inner,
    file: &'a Download,
    address: Address,
    host: Arc<Host>,
    partial: PathBuf,
    transfer: &'a Transfer,
    stops: Stops<'a>,
    /// The bytes of this file that are counted in `transfer.done`.
    counted: u64,
    /// The unfinished file holds one answer that began at the first byte and came during this call,
    /// and nothing from an earlier run or from a second request.
    one_answer: bool,
    /// The unfinished file was put together from parts, did not fit, and was begun anew.
    begun_anew: bool,
}

/// Removes an unfinished file. When that does not work, the log says so.
async fn discard(net: &Inner, address: &Address, partial: &Path) {
    let file = partial.to_owned();
    let removed = tokio::task::spawn_blocking(move || patiently(|| fs::remove_file(&file)))
        .await
        .expect("removing a file does not panic");
    match removed {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => (net.notes)(
            LogLevel::Warning,
            format!(
                "Download: the unfinished file of {} could not be removed: {error}",
                address.shown()
            ),
        ),
    }
}

/// Fetches one file. On `Cancelled` nothing of it is left; after any other end the unfinished
/// file may stay for the next try.
pub(super) async fn fetch(
    net: &Inner,
    file: &Download,
    transfer: &Transfer,
    stops: Stops<'_>,
) -> Result<(), Stopped> {
    let address =
        Address::parse(&file.url, net.settings.http_to_this_computer).map_err(Stopped::Failed)?;
    let name = format!("{}.part", file.expected.name());
    let partial = net.partials.join(&name);
    let _alone = match stops.unless(net.busy.take(&name)).await {
        Ok(alone) => alone,
        // Cancelled before it began. What an earlier try left of the file goes as well, unless
        // another download is writing it just now: that one decides about it.
        Err(Stopped::Cancelled) => {
            if let Some(_alone) = net.busy.try_take(&name) {
                discard(net, &address, &partial).await;
            }
            return Err(Stopped::Cancelled);
        }
        Err(stopped) => return Err(stopped),
    };
    let mut job = Job {
        net,
        file,
        host: net.host(&address.key),
        address,
        partial,
        transfer,
        stops,
        counted: 0,
        one_answer: false,
        begun_anew: false,
    };
    let result = job.run().await;
    if matches!(result, Err(Stopped::Cancelled)) {
        job.forget().await;
    }
    result
}

impl Job<'_> {
    async fn run(&mut self) -> Result<(), Stopped> {
        let net = self.net;
        let settings = &net.settings;
        let host = Arc::clone(&self.host);
        let size = self.file.expected.size();
        let mut failures = 0;
        // The most bytes the unfinished file ever had during this call.
        let mut furthest = None;
        loop {
            let have = self.have().await?;
            self.count(have);
            let reached = *furthest.get_or_insert(have);
            if have == size {
                let Some(different) = self.place().await? else {
                    return Ok(());
                };
                let in_one_answer = self.one_answer;
                self.forget().await;
                // Nothing came in parts when there is nothing to come.
                if in_one_answer || self.begun_anew || size == 0 {
                    return Err(Stopped::Failed(self.wrong_content(different)));
                }
                // A part from an earlier try may belong to a file that the server has replaced
                // since. One fresh start tells. It happens once, and how far the file got is
                // counted from the start again.
                self.begun_anew = true;
                furthest = None;
                self.note(format!(
                    "the parts of {} did not fit together ({different}), it is fetched anew",
                    self.address.shown()
                ));
                continue;
            }

            let tried = {
                let _place = self.stops.unless(host.place()).await?;
                self.stops.unless(host.may_be_asked()).await?;
                self.request(have).await?
            };
            let Try::Again(again) = tried else {
                continue;
            };
            // A try that got the file further than it ever was is no step towards giving up: a
            // large file on a bad connection arrives in many parts. Getting as far as before does
            // not count, or a server that sends the file from its start each time, and is cut each
            // time, would be asked forever.
            let length = self.length().await?;
            if length > reached {
                furthest = Some(length);
                failures = 0;
            }
            failures += 1;
            if failures >= settings.tries {
                return Err(Stopped::Failed(self.gave_up(&again, failures)));
            }
            let pause = match again.wait {
                Wait::No => Duration::ZERO,
                // A server that asks for no time at all, or for a moment that has passed by this
                // computer's clock, still gets the usual pause.
                Wait::AtLeast(asked) => asked.max(retry::pause(
                    failures,
                    settings.first_pause,
                    settings.longest_pause,
                    fastrand::f64(),
                )),
            };
            self.note(format!(
                "{}: {}. Try {} of {} follows in {} ms",
                self.address.shown(),
                again.reason,
                failures + 1,
                settings.tries,
                pause.as_millis()
            ));
            self.stops.unless(sleep(pause)).await?;
        }
    }

    /// Sends one request and writes what comes to the end of the unfinished file, which has
    /// `have` bytes.
    async fn request(&mut self, have: u64) -> Result<Try, Stopped> {
        let net = self.net;
        let settings = &net.settings;
        let size = self.file.expected.size();
        let client = if self.address.local {
            &net.local
        } else {
            &net.web
        };
        // The bytes have to be the ones the hash was made of, so no compression on the way.
        let mut request = client
            .get(self.address.url.clone())
            .header(ACCEPT_ENCODING, "identity");
        if have > 0 {
            request = request.header(RANGE, format!("bytes={have}-"));
        }
        let sent = timeout(settings.silence, request.send());
        let mut response = match self.stops.unless(sent).await? {
            Err(_) => return Ok(again(format!("no answer in {:?}", settings.silence))),
            Ok(Err(error)) if error.is_redirect() => {
                return Err(Stopped::Failed(self.unavailable(chain(error))));
            }
            Ok(Err(error)) => return Ok(again(chain(error))),
            Ok(Ok(response)) => response,
        };

        let status = response.status().as_u16();
        let elsewhere = self.elsewhere(response.url());
        let from = match status {
            200 => {
                if let Some(length) = response.content_length()
                    && length != size
                {
                    self.forget().await;
                    return Err(Stopped::Failed(self.wrong_content(format!(
                        "the server has {length} bytes, expected were {size}"
                    ))));
                }
                0
            }
            206 if have > 0 => match content_range(response.headers()) {
                Some((_, Some(whole))) if whole != size => {
                    self.forget().await;
                    return Err(Stopped::Failed(self.wrong_content(format!(
                        "the server has {whole} bytes, expected were {size}"
                    ))));
                }
                Some((first, _)) if first == have => have,
                _ => {
                    self.forget().await;
                    return Ok(self.anew("the server went on at another place than asked"));
                }
            },
            416 if have > 0 => {
                self.forget().await;
                return Ok(self.anew("the server has no such part of the file"));
            }
            408 | 429 | 500..=599 => {
                let limited = status == 429;
                let wait = retry::asked(response.headers(), SystemTime::now(), limited);
                if let Some(wait) = wait {
                    if wait > settings.longest_wait {
                        let asked = format!("status {status}{elsewhere}");
                        return Err(Stopped::Failed(self.asks_too_long(&asked, wait)));
                    }
                    if limited {
                        // The server that answered, which is another one when the launcher was
                        // sent on.
                        let answered = address::key_of(response.url());
                        let host =
                            answered.map_or_else(|| Arc::clone(&self.host), |key| net.host(&key));
                        host.quiet_for(wait);
                    }
                }
                return Ok(Try::Again(Again {
                    reason: format!("status {status}{elsewhere}"),
                    trouble: match status {
                        429 => Trouble::Busy,
                        // The server waited too long for the request, which is the way to it.
                        408 => Trouble::Connection,
                        _ => Trouble::Server,
                    },
                    wait: Wait::AtLeast(wait.unwrap_or_default()),
                }));
            }
            _ => {
                return Err(Stopped::Failed(
                    self.unavailable(format!("status {status}{elsewhere}")),
                ));
            }
        };

        let partial = self.partial.clone();
        let opened = tokio::task::spawn_blocking(move || {
            let mut options = File::options();
            if from == 0 {
                options.write(true).create(true).truncate(true);
            } else {
                options.append(true);
            }
            create_folder_of(&partial)?;
            patiently(|| options.open(&partial))
        })
        .await
        .expect("opening a file does not panic");
        let file = opened.map_err(|error| self.not_saved(&self.partial, error))?;
        let mut file = tokio::fs::File::from_std(file);
        self.one_answer = from == 0;
        self.count(from);

        let mut at = from;
        let mut too_much = false;
        let ended = loop {
            let chunk = timeout(settings.silence, response.chunk());
            let chunk = match self.stops.unless(chunk).await {
                Err(stopped) => break Err(stopped),
                Ok(Err(_)) => break Ok(again(format!("nothing came for {:?}", settings.silence))),
                Ok(Ok(Err(error))) => break Ok(again(chain(error))),
                Ok(Ok(Ok(None))) if at == size => break Ok(Try::Complete),
                Ok(Ok(Ok(None))) => {
                    break Ok(again(format!(
                        "the answer ended after {at} of {size} bytes"
                    )));
                }
                Ok(Ok(Ok(Some(chunk)))) => chunk,
            };
            if at + chunk.len() as u64 > size {
                too_much = true;
                break Err(Stopped::Failed(self.wrong_content(format!(
                    "the server sent more than the {size} bytes that were expected"
                ))));
            }
            if let Err(error) = file.write_all(&chunk).await {
                break Err(self.not_saved(&self.partial, error));
            }
            at += chunk.len() as u64;
            self.count(at);
        };
        // However the answer ended: what was written is in the file, and the file is closed,
        // before anyone looks at it again.
        let flushed = file.flush().await;
        drop(file);
        if too_much {
            self.forget().await;
        }
        match (ended, flushed) {
            (Ok(_), Err(error)) => Err(self.not_saved(&self.partial, error)),
            (ended, _) => ended,
        }
    }

    /// A try that failed in a way that calls for a fresh start at once, not for a pause.
    fn anew(&self, reason: &str) -> Try {
        Try::Again(Again {
            reason: reason.to_owned(),
            trouble: Trouble::Server,
            wait: Wait::No,
        })
    }

    /// The length of the unfinished file, which is 0 when there is none.
    async fn length(&self) -> Result<u64, Stopped> {
        match tokio::fs::metadata(&self.partial).await {
            Ok(file) => Ok(file.len()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(self.not_saved(&self.partial, error)),
        }
    }

    /// How many bytes of the file are there to go on from. An unfinished file that is longer than
    /// the whole file is of no use and is removed.
    async fn have(&mut self) -> Result<u64, Stopped> {
        let length = self.length().await?;
        if length > self.file.expected.size() {
            self.forget().await;
            return Ok(0);
        }
        Ok(length)
    }

    /// Reads the complete unfinished file from the disk. When it is the expected one, it is moved
    /// to its place and the answer is `None`; otherwise the answer says what is different, and the
    /// file is still where it was.
    async fn place(&self) -> Result<Option<String>, Stopped> {
        let (partial, target) = (self.partial.clone(), self.file.target.clone());
        let expected = self.file.expected.clone();
        let placed = tokio::task::spawn_blocking(move || -> io::Result<Option<String>> {
            // Opened for writing as well, because Windows only flushes a file for a writer. An
            // empty file is complete before a byte has come, so there may be no file yet.
            create_folder_of(&partial)?;
            let mut file = patiently(|| {
                File::options()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(&partial)
            })?;
            if let Some(different) = expected.differs(&mut file)? {
                return Ok(Some(different));
            }
            // Without this, a power cut after the move could leave a file of the right size with
            // nothing in it.
            file.sync_all()?;
            drop(file);
            create_folder_of(&target)?;
            patiently(|| fs::rename(&partial, &target))?;
            Ok(None)
        })
        .await
        .expect("checking a file does not panic");
        placed.map_err(|error| self.not_saved(&self.file.target, error))
    }

    /// Removes the unfinished file.
    async fn forget(&mut self) {
        self.count(0);
        self.one_answer = false;
        discard(self.net, &self.address, &self.partial).await;
    }

    /// Brings `transfer.done` to where this file has `bytes` on the disk.
    fn count(&mut self, bytes: u64) {
        if bytes >= self.counted {
            self.transfer
                .done
                .fetch_add(bytes - self.counted, Ordering::Relaxed);
        } else {
            self.transfer
                .done
                .fetch_sub(self.counted - bytes, Ordering::Relaxed);
        }
        self.counted = bytes;
    }

    fn note(&self, text: String) {
        (self.net.notes)(LogLevel::Warning, format!("Download: {text}"));
    }

    /// For the detail of an error and for the log: which server answered, when it is not the one
    /// that was asked. A server may send the launcher on to another one.
    fn elsewhere(&self, answered: &reqwest::Url) -> String {
        match address::key_of(answered) {
            Some(key) if key != self.address.key => {
                format!(", answered by {}", address::cut(&key))
            }
            _ => String::new(),
        }
    }

    // The messages name the service, as the player knows it, and never the server. The server is
    // in the detail, with the address.

    fn gave_up(&self, last: &Again, tries: u32) -> Error {
        let message = match (&last.trouble, self.address.service) {
            (Trouble::Busy, Some(service)) => fill("download.busy", &[("service", service)]),
            (Trouble::Busy, None) => say("download.busy.unnamed"),
            (Trouble::Server, Some(service)) => {
                fill("download.server-problem", &[("service", service)])
            }
            (Trouble::Server, None) => say("download.server-problem.unnamed"),
            (Trouble::Connection, Some(service)) => {
                fill("download.no-connection", &[("service", service)])
            }
            (Trouble::Connection, None) => say("download.no-connection.unnamed"),
        };
        Error::new(
            ErrorCode::Network,
            message,
            format!(
                "{}: {}, after {tries} tries",
                self.address.shown(),
                last.reason
            ),
        )
    }

    fn asks_too_long(&self, asked: &str, wait: Duration) -> Error {
        let message = match (Said::from(wait), self.address.service) {
            (Said::Minutes(minutes), Some(service)) => fill(
                "download.busy-minutes",
                &[("service", service), ("minutes", &minutes.to_string())],
            ),
            (Said::Minutes(minutes), None) => fill(
                "download.busy-minutes.unnamed",
                &[("minutes", &minutes.to_string())],
            ),
            (Said::Hours(hours), Some(service)) => fill(
                "download.busy-hours",
                &[("service", service), ("hours", &hours.to_string())],
            ),
            (Said::Hours(hours), None) => fill(
                "download.busy-hours.unnamed",
                &[("hours", &hours.to_string())],
            ),
            (Said::Long, Some(service)) => fill("download.busy-long", &[("service", service)]),
            (Said::Long, None) => say("download.busy-long.unnamed"),
        };
        Error::new(
            ErrorCode::Network,
            message,
            format!(
                "{}: {asked}, and the server asks to wait {} s",
                self.address.shown(),
                wait.as_secs()
            ),
        )
    }

    fn unavailable(&self, reason: String) -> Error {
        let message = match self.address.service {
            Some(service) => fill("download.unavailable", &[("service", service)]),
            None => say("download.unavailable.unnamed"),
        };
        Error::new(
            ErrorCode::Unavailable,
            message,
            format!("{}: {reason}", self.address.shown()),
        )
    }

    fn wrong_content(&self, different: String) -> Error {
        let message = match self.address.service {
            Some(service) => fill("download.wrong-content", &[("service", service)]),
            None => say("download.wrong-content.unnamed"),
        };
        Error::new(
            ErrorCode::WrongContent,
            message,
            format!("{}: {different}", self.address.shown()),
        )
    }

    fn not_saved(&self, path: &std::path::Path, error: io::Error) -> Stopped {
        Stopped::Failed(Error::new(
            ErrorCode::Storage,
            say("download.not-saved"),
            format!("{}: {}: {error}", self.address.shown(), path.display()),
        ))
    }
}

/// Creates the folder a file is in. The folder of the unfinished files is in the cache, which may
/// be emptied at any time, so it is made again whenever a file is opened there.
fn create_folder_of(file: &std::path::Path) -> io::Result<()> {
    match file.parent() {
        Some(folder) => fs::create_dir_all(folder),
        None => Ok(()),
    }
}

/// The first byte and the size of the whole file in `Content-Range: bytes 100-999/1000`. The size
/// may be `*`, which is `None`.
fn content_range(headers: &HeaderMap) -> Option<(u64, Option<u64>)> {
    let range = headers.get(CONTENT_RANGE)?.to_str().ok()?;
    let (part, whole) = range.trim().strip_prefix("bytes ")?.split_once('/')?;
    let (first, _) = part.split_once('-')?;
    let whole = match whole.trim() {
        "*" => None,
        whole => Some(whole.parse().ok()?),
    };
    Some((first.trim().parse().ok()?, whole))
}

/// An error of the network with everything that led to it, without the address: that is named
/// beside it, in a form that holds no key.
fn chain(error: reqwest::Error) -> String {
    use std::error::Error;

    let error = error.without_url();
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text.push_str(&format!(": {error}"));
        source = error.source();
    }
    text
}
