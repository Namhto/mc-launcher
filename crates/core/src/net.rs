//! The network: the only place in the launcher that sends a request.
//!
//! It fetches files, and it asks a service a question whose answer stays in memory (`question.rs`). Each
//! file is checked against the size and the hash that its service gave for it, and is moved to its
//! place only when both fit. Requests to one server run side by side up to a limit, a try that fails
//! is repeated after a pause, and a server that asks to be left alone for a while is left alone. How
//! one download goes is in `download.rs`.

pub(crate) mod address;
mod budget;
mod download;
mod expected;
mod host;
mod question;
mod retry;
mod words;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::text::say;
use download::{Stopped, Stops, chain};
use host::{Busy, Host, lock};
use reqwest::Client;
use reqwest::redirect::Policy;
use tokio::task::JoinSet;

pub use budget::Budget;
pub use download::{Download, Transfer};
pub use expected::Expected;
pub(crate) use expected::{sha1_of, sha512_of};
pub use question::{Fetched, Reply};
/// The signal that cancels downloads. Whoever asks for them keeps a copy and calls `cancel` on it.
pub use tokio_util::sync::CancellationToken;

/// How the launcher names itself in every request: the project, the version, and where to find
/// who makes it. Modrinth asks for this form, and blocks clients that do not say who they are.
pub const USER_AGENT: &str = concat!(
    "Namhto/mc-launcher/",
    env!("CARGO_PKG_VERSION"),
    " (github.com/Namhto/mc-launcher)"
);

/// How many times a server may send the launcher on to another address for one request.
const MOST_REDIRECTS: usize = 10;

/// The numbers the network works by.
#[derive(Debug, Clone)]
pub struct Settings {
    /// How many requests run at the same time against one server.
    pub at_once_per_host: usize,
    /// After this many tries in a row that brought nothing, a download gives up.
    pub tries: u32,
    /// How long a connection may take to come about.
    pub connect_timeout: Duration,
    /// How long a server may send nothing, before the answer begins or in the middle of it.
    pub silence: Duration,
    /// The pause after the first failed try. It doubles with each further one.
    pub first_pause: Duration,
    pub longest_pause: Duration,
    /// The longest time a server may ask the launcher to wait. When it asks for more, the
    /// download ends with an error that says so. More than a minute, because the text of that error
    /// has no form for one.
    pub longest_wait: Duration,
    /// Whether plain http is allowed to an address of this computer written as a number. The
    /// tests switch it on for their server. The launcher itself asks over https only.
    pub http_to_this_computer: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            at_once_per_host: 8,
            tries: 5,
            connect_timeout: Duration::from_secs(15),
            silence: Duration::from_secs(30),
            first_pause: Duration::from_millis(500),
            longest_pause: Duration::from_secs(8),
            longest_wait: Duration::from_secs(5 * 60),
            http_to_this_computer: false,
        }
    }
}

/// The network, as every part of the core uses it. A copy is the same network: the limits and
/// the connections are shared.
#[derive(Clone)]
pub struct Net {
    inner: Arc<Inner>,
}

struct Inner {
    /// For the internet, through the proxy of the system when there is one.
    web: Client,
    /// For addresses on this computer, which a proxy could not reach.
    local: Client,
    /// The same two for a question to a service. They never follow a server that sends the launcher
    /// on, because what is sent holds the player's sign-in.
    web_direct: Client,
    local_direct: Client,
    settings: Settings,
    /// The folder of the unfinished files.
    partials: PathBuf,
    hosts: Mutex<HashMap<String, Arc<Host>>>,
    busy: Busy,
    notes: Box<dyn Fn(LogLevel, String) + Send + Sync>,
}

impl Inner {
    /// The server with this name and port, as `Address::key` has it.
    fn host(&self, key: &str) -> Arc<Host> {
        let mut hosts = lock(&self.hosts);
        let host = hosts
            .entry(key.to_owned())
            .or_insert_with(|| Arc::new(Host::new(self.settings.at_once_per_host)));
        Arc::clone(host)
    }
}

impl Net {
    /// `partials` is the folder for unfinished files. It has to be on the same disk as the places
    /// the files go to, and it is created when the first download begins. `notes` gets a line for
    /// the launcher log whenever a try fails.
    pub fn new(
        partials: impl Into<PathBuf>,
        settings: Settings,
        notes: impl Fn(LogLevel, String) + Send + Sync + 'static,
    ) -> Result<Self> {
        let local_http = settings.http_to_this_computer;
        let client = |proxy: bool, follow: bool| {
            let mut builder = Client::builder()
                .user_agent(USER_AGENT)
                .connect_timeout(settings.connect_timeout)
                .referer(false)
                .redirect(if !follow {
                    Policy::none()
                } else {
                    Policy::custom(move |attempt| {
                        let first = attempt.previous().first().cloned();
                        if attempt.previous().len() > MOST_REDIRECTS {
                            attempt.error("the server sent the launcher on too many times")
                        } else if first.is_some_and(|first| {
                            address::may_follow(&first, attempt.url(), local_http)
                        }) {
                            attempt.follow()
                        } else {
                            attempt.error(
                                "the server sent the launcher on to an address it may not ask",
                            )
                        }
                    })
                });
            if !proxy {
                builder = builder.no_proxy();
            }
            builder.build().map_err(|error| {
                Error::new(
                    ErrorCode::Network,
                    say("network.unusable"),
                    format!("the HTTP client could not be made: {error}"),
                )
            })
        };
        Ok(Self {
            inner: Arc::new(Inner {
                web: client(true, true)?,
                local: client(false, true)?,
                web_direct: client(true, false)?,
                local_direct: client(false, false)?,
                settings,
                partials: partials.into(),
                hosts: Mutex::default(),
                busy: Busy::default(),
                notes: Box::new(notes),
            }),
        })
    }

    /// Fetches one file, unless it is in its place already. It gets there only when its size and its
    /// hashes are the expected ones. After `cancel` nothing of it is left; after an error the part that
    /// came stays in the folder for unfinished files, and the next call goes on from it.
    pub async fn download(
        &self,
        file: &Download,
        transfer: &Transfer,
        cancel: &CancellationToken,
    ) -> Result<()> {
        transfer.expect(file.expected.size());
        let stops = Stops {
            cancel,
            halt: &CancellationToken::new(),
        };
        download::fetch(&self.inner, file, transfer, stops)
            .await
            .map_err(Error::from)
    }

    /// Sends a form to a service and reads its answer, whatever its status is. It is asked once. An
    /// error means that there was no whole answer; it never holds anything of the form or the answer.
    pub async fn post_form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Reply> {
        question::form(&self.inner, url, fields).await
    }

    /// The same with JSON, which is what Xbox Live and Minecraft's services take.
    pub async fn post_json(&self, url: &str, question: &serde_json::Value) -> Result<Reply> {
        question::json(&self.inner, url, question).await
    }

    /// Asks a service what it knows about the player whom this token stands for. Like the two above it
    /// is asked once, and follows no server to another address, so that nobody else gets the token.
    pub async fn get_about_player(&self, url: &str, token: &str) -> Result<Reply> {
        question::about_player(&self.inner, url, token).await
    }

    /// Fetches something small that everybody may have, such as a skin, into memory.
    pub async fn get_small(&self, url: &str) -> Result<Reply> {
        question::small(&self.inner, url).await
    }

    /// The same for something that has up to so many bytes, such as the icon of a mod.
    pub async fn get_up_to(&self, longest: usize, url: &str) -> Result<Reply> {
        question::up_to(&self.inner, longest, url).await
    }

    /// Fetches a list that everybody may have, such as Mojang's of the game versions, unless it is still
    /// the one that the service calls `etag`. A try that fails is repeated until `patience` is over.
    pub async fn get_list(
        &self,
        url: &str,
        etag: Option<&str>,
        patience: Duration,
    ) -> Result<Fetched> {
        question::list(&self.inner, url, etag, patience).await
    }

    /// Fetches a small file that everybody may have and that its service described by a SHA-1 alone, as
    /// Mojang does with the description of a version. It is the described one, or an error. A try that
    /// fails is repeated until `patience` is over.
    pub async fn get_described(
        &self,
        url: &str,
        sha1: &str,
        patience: Duration,
    ) -> Result<Vec<u8>> {
        question::described(&self.inner, url, sha1, patience).await
    }

    /// Asks what a service that everybody may ask knows, such as Modrinth of a mod, with `question` as JSON
    /// when it does not fit into the address. It is nothing when there is no such thing. A try that fails is
    /// repeated until `patience` is over, and every try counts in `budget`.
    pub async fn look_up(
        &self,
        url: &str,
        question: Option<&serde_json::Value>,
        budget: &Budget,
        patience: Duration,
    ) -> Result<Option<Vec<u8>>> {
        question::look_up(&self.inner, url, question, budget, patience).await
    }

    /// Asks for the size of a file that everybody may have, in bytes, without fetching it. A try that
    /// fails is repeated until `patience` is over.
    pub async fn size_of(&self, url: &str, patience: Duration) -> Result<u64> {
        question::size(&self.inner, url, patience).await
    }

    /// Fetches many files side by side, as many at a time as each server is allowed. The first
    /// error ends all of them and is the answer. The call returns when every download has come to
    /// rest, so after `cancel` no unfinished file is left.
    pub async fn download_all(
        &self,
        files: Vec<Download>,
        transfer: &Arc<Transfer>,
        cancel: &CancellationToken,
    ) -> Result<()> {
        for file in &files {
            transfer.expect(file.expected.size());
        }
        let halt = CancellationToken::new();
        let mut running = JoinSet::new();
        for file in files {
            let net = self.clone();
            let transfer = Arc::clone(transfer);
            let (cancel, halt) = (cancel.clone(), halt.clone());
            running.spawn(async move {
                let stops = Stops {
                    cancel: &cancel,
                    halt: &halt,
                };
                download::fetch(&net.inner, &file, &transfer, stops).await
            });
        }

        let mut first = None;
        while let Some(ended) = running.join_next().await {
            match ended {
                Ok(Ok(()) | Err(Stopped::Halted)) => {}
                Ok(Err(stopped)) => {
                    halt.cancel();
                    first.get_or_insert(stopped);
                }
                Err(ended) => match ended.try_into_panic() {
                    // A mistake in the program. It goes on to whoever called.
                    Ok(panic) => std::panic::resume_unwind(panic),
                    // The runtime is ending and took the download with it.
                    Err(_) => {
                        first.get_or_insert(Stopped::Cancelled);
                    }
                },
            }
        }
        first.map_or(Ok(()), |stopped| Err(stopped.into()))
    }
}

impl From<Stopped> for Error {
    fn from(stopped: Stopped) -> Self {
        match stopped {
            Stopped::Failed(error) => error,
            Stopped::Cancelled | Stopped::Halted => Error::cancelled(),
        }
    }
}

/// Whether an error says that a service gave no answer, as without a network.
pub(crate) fn not_reached(error: &Error) -> bool {
    matches!(error.code, ErrorCode::Network | ErrorCode::Unavailable)
}

#[cfg(test)]
mod tests;
