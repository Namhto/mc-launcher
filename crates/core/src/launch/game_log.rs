//! What a game writes while it runs, for the Logs screen: read from the process, cleaned of the token and
//! kept in memory. The game writes it into a file as well, and that is where the log of a game comes from
//! that another launcher started.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::mem::take;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use regex::Regex;
use serde::Serialize;
use specta::Type;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::time::sleep;

use crate::Outlet;
use crate::event::{Event, LogLevel};
use crate::instance::GAME;
use crate::secret::Secret;

/// Where the game keeps its log, in its own folder, and the file of the last start.
pub(crate) const FOLDER: &str = "logs";
const LATEST: &str = "latest.log";

/// How many lines of a log are kept, and how many bytes of them. The oldest ones go first.
const MOST_LINES: usize = 20_000;
const MOST_BYTES: usize = 16 * 1024 * 1024;
/// The longest text of a line, in characters. The rest is cut off.
const LONGEST: usize = 8000;
/// The same for the name of the thread, which a mod can choose.
const LONGEST_THREAD: usize = 200;
/// The longest piece that is waited for before it is taken for a line.
const LONGEST_PIECE: usize = 256 * 1024;
/// How much of the end of a file is read.
const MOST_OF_A_FILE: u64 = 4 * 1024 * 1024;

/// How often the UI is told that there is more. A game can write thousands of lines in a second.
const TELL: Duration = Duration::from_millis(100);

/// What stands in the place of the token.
const REMOVED: &str = "[removed]";

/// One entry of the log of a game. With the trace of an error it has more than one line of text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GameLogLine {
    /// Goes up by one from line to line, also over the logs of several games of the instance.
    pub number: u32,
    /// When it was written, in seconds since 1970.
    pub at: Option<i64>,
    /// The time of day, from a file that says no more than that: "12:01:07".
    pub clock: Option<String>,
    /// Which part of the game wrote it: "Render thread".
    pub thread: Option<String>,
    pub level: LogLevel,
    pub text: String,
}

impl GameLogLine {
    /// How much of the room for a log it takes.
    fn bytes(&self) -> usize {
        self.text.len() + self.thread.as_ref().map_or(0, String::len)
    }
}

/// The lines of a log after the ones that somebody has already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GameLog {
    pub lines: Vec<GameLogLine>,
    /// The number of the oldest line that is kept. What came before it is gone.
    pub first: u32,
    /// The number of the line that comes next.
    pub next: u32,
}

/// The log of one instance.
#[derive(Default)]
struct Kept {
    lines: VecDeque<GameLogLine>,
    next: u32,
    bytes: usize,
    /// Whether the UI has not heard of the last lines yet.
    is_news: bool,
    token: Option<Secret>,
    /// How far the file has been read, when the log comes from there. Whoever reads on holds this one and not
    /// all the logs.
    file: Option<Arc<Mutex<InTheFile>>>,
}

#[derive(Default)]
struct InTheFile {
    position: u64,
    pieces: Pieces,
}

pub(crate) struct GameLogs {
    out: Arc<Outlet>,
    all: Mutex<HashMap<String, Kept>>,
}

impl GameLogs {
    pub fn new(out: Arc<Outlet>) -> Self {
        Self {
            out,
            all: Mutex::default(),
        }
    }

    /// Begins the log of a game that starts now. The token of its player is taken out of every line.
    pub fn begin(&self, instance: &str, token: Option<Secret>) {
        let mut all = self.all();
        let kept = all.entry(instance.to_owned()).or_default();
        *kept = Kept {
            next: kept.next,
            is_news: true,
            token,
            ..Kept::default()
        };
    }

    pub fn forget(&self, instance: &str) {
        self.all().remove(instance);
    }

    /// The lines from the number `after` on. Without a game that was started from here they come from the
    /// file that the game in `folder`, the one of the instance, wrote last.
    pub fn read(&self, instance: &str, folder: &Path, after: u32) -> GameLog {
        self.all()
            .entry(instance.to_owned())
            .or_insert_with(|| Kept {
                file: Some(Default::default()),
                ..Kept::default()
            });
        self.look_into_the_file(instance, folder);
        let all = self.all();
        // The instance may be deleted meanwhile. Then nothing is kept of it.
        let gone = Kept::default();
        let kept = all.get(instance).unwrap_or(&gone);
        let first = kept.lines.front().map_or(kept.next, |line| line.number);
        let wanted = usize::try_from(after.saturating_sub(first)).unwrap_or(usize::MAX);
        GameLog {
            lines: kept.lines.iter().skip(wanted).cloned().collect(),
            first,
            next: kept.next,
        }
    }

    /// Takes what was added to the file since the last look, when the log of the instance comes from there.
    pub fn look_into_the_file(&self, instance: &str, folder: &Path) {
        let file = self.all().get(instance).and_then(|kept| kept.file.clone());
        let Some(file) = file else {
            return;
        };
        // Another one who looks waits here, and then goes on from where this one ends.
        let mut read_so_far = file.lock().unwrap_or_else(PoisonError::into_inner);
        let path = folder.join(GAME).join(FOLDER).join(LATEST);
        let lines = match read_on(&path, read_so_far.position) {
            Ok(read) => {
                if !read.goes_on {
                    // What is left of a line belongs to what was there before.
                    read_so_far.pieces = Pieces::default();
                }
                read_so_far.position = read.end;
                read_so_far.pieces.take_in(&read.bytes)
            }
            // It was not written yet, or it is being replaced.
            Err(error) if error.kind() == ErrorKind::NotFound => {
                *read_so_far = InTheFile::default();
                Vec::new()
            }
            Err(error) => {
                let line = format!("the log of {instance:?} cannot be read: {error}");
                self.out.log(LogLevel::Warning, line);
                Vec::new()
            }
        };
        let mut all = self.all();
        // A game may have started from here meanwhile, or the instance is gone.
        let is_this_one = |kept: &&mut Kept| {
            kept.file
                .as_ref()
                .is_some_and(|now| Arc::ptr_eq(now, &file))
        };
        if let Some(kept) = all.get_mut(instance).filter(is_this_one) {
            for line in lines {
                self.add(kept, line);
            }
            self.tell(instance, kept);
        }
    }

    /// Takes in everything that a game writes, until it closes both. The UI hears of it now and then.
    pub async fn follow(
        &self,
        instance: &str,
        said: impl AsyncRead + Unpin,
        complained: impl AsyncRead + Unpin,
    ) {
        let read = async {
            tokio::join!(
                self.take_in(instance, said, LogLevel::Info),
                self.take_in(instance, complained, LogLevel::Warning),
            );
        };
        let tell = async {
            loop {
                sleep(TELL).await;
                self.tell_of(instance);
            }
        };
        tokio::select! {
            () = read => {}
            () = tell => {}
        }
    }

    /// Tells the UI of the last lines, when it has not heard of them.
    pub fn tell_of(&self, instance: &str) {
        if let Some(kept) = self.all().get_mut(instance) {
            self.tell(instance, kept);
        }
    }

    async fn take_in(&self, instance: &str, mut from: impl AsyncRead + Unpin, usual: LogLevel) {
        let mut pieces = Pieces::with(usual);
        let mut buffer = vec![0; 16 * 1024];
        // An error means that the game closed it, as its end does.
        while let Ok(count @ 1..) = from.read(&mut buffer).await {
            self.add_all(instance, pieces.take_in(&buffer[..count]));
        }
        self.add_all(instance, pieces.end());
    }

    fn add_all(&self, instance: &str, lines: Vec<Line>) {
        if lines.is_empty() {
            return;
        }
        // The instance may be deleted meanwhile.
        if let Some(kept) = self.all().get_mut(instance) {
            for line in lines {
                self.add(kept, line);
            }
        }
    }

    fn add(&self, kept: &mut Kept, line: Line) {
        // The whole of it, before it is cut: the end of a token alone has no shape.
        let cleaned = |mut text: String, longest: usize| -> String {
            if let Some(token) = &kept.token {
                text = text.replace(token.expose(), REMOVED);
            }
            self.out.clean(&text).chars().take(longest).collect()
        };
        let line = GameLogLine {
            number: kept.next,
            at: line.at,
            clock: line.clock,
            thread: line.thread.map(|thread| cleaned(thread, LONGEST_THREAD)),
            level: line.level,
            text: cleaned(line.text, LONGEST),
        };
        kept.bytes += line.bytes();
        kept.lines.push_back(line);
        kept.next += 1;
        kept.is_news = true;
        while kept.lines.len() > MOST_LINES || kept.bytes > MOST_BYTES {
            let gone = kept.lines.pop_front().expect("there is a line");
            kept.bytes -= gone.bytes();
        }
    }

    fn tell(&self, instance: &str, kept: &mut Kept) {
        if take(&mut kept.is_news) {
            self.out.send(Event::GameLog(instance.to_owned()));
        }
    }

    fn all(&self) -> MutexGuard<'_, HashMap<String, Kept>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The folder with the logs of the game of an instance, or the one of the game while it has no logs yet.
pub(crate) fn folder_of_the_logs(game: &Path) -> PathBuf {
    let logs = game.join(FOLDER);
    match logs.is_dir() {
        true => logs,
        false => game.to_owned(),
    }
}

/// What was read of a file.
struct Added {
    bytes: Vec<u8>,
    /// Where the file ends now.
    end: u64,
    /// Whether it begins where the reading before it has ended.
    goes_on: bool,
}

/// What was added to a file after `position`. A file that is shorter than that is another one, and of a long
/// one only the end is read, from the first whole line on.
fn read_on(path: &Path, position: u64) -> std::io::Result<Added> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let begin = if length < position { 0 } else { position };
    let from = begin.max(length.saturating_sub(MOST_OF_A_FILE));
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(length - from).read_to_end(&mut bytes)?;
    let end = from + bytes.len() as u64;
    if from > begin {
        let line_end = bytes.iter().position(|byte| *byte == b'\n');
        bytes.drain(..line_end.map_or(0, |at| at + 1));
    }
    Ok(Added {
        bytes,
        end,
        goes_on: from == position,
    })
}

/// A line as the game wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    at: Option<i64>,
    clock: Option<String>,
    thread: Option<String>,
    level: LogLevel,
    text: String,
}

/// Makes lines out of what comes in pieces. The game writes its log as events in XML, because Mojang's
/// configuration says so. What Java itself says, and all that comes before the log begins, is plain text.
#[derive(Debug)]
struct Pieces {
    /// What a plain line is that does not say its level.
    usual: LogLevel,
    /// The level of the line before.
    last: LogLevel,
    rest: Vec<u8>,
    /// An event that has begun.
    event: Option<String>,
}

impl Default for Pieces {
    fn default() -> Self {
        Self::with(LogLevel::Info)
    }
}

impl Pieces {
    fn with(usual: LogLevel) -> Self {
        Self {
            usual,
            last: usual,
            rest: Vec::new(),
            event: None,
        }
    }

    fn take_in(&mut self, bytes: &[u8]) -> Vec<Line> {
        let mut lines = Vec::new();
        for piece in bytes.split_inclusive(|byte| *byte == b'\n') {
            self.rest.extend_from_slice(piece);
            if piece.ends_with(b"\n") || self.rest.len() > LONGEST_PIECE {
                lines.extend(self.next());
            }
        }
        lines
    }

    /// What is left when nothing more comes.
    fn end(&mut self) -> Vec<Line> {
        let mut lines: Vec<Line> = self.next().into_iter().collect();
        // It broke off in the middle.
        lines.extend(self.event.take().map(|event| self.plain(event)));
        lines
    }

    fn next(&mut self) -> Option<Line> {
        let text = decoded(take(&mut self.rest));
        let text = text.trim_end_matches(['\r', '\n']);
        if let Some(event) = &mut self.event {
            event.push_str(text);
            event.push('\n');
            let is_whole = text.trim() == "</log4j:Event>";
            if !is_whole && event.len() < LONGEST_PIECE {
                return None;
            }
            let event = self.event.take()?;
            let read = is_whole.then(|| event_in(&event)).flatten();
            return Some(match read {
                Some(line) => {
                    self.last = line.level;
                    line
                }
                None => self.plain(event),
            });
        }
        if text.trim_start().starts_with("<log4j:Event ") {
            self.event = Some(format!("{text}\n"));
            return None;
        }
        (!text.trim().is_empty()).then(|| self.plain(text.to_owned()))
    }

    fn plain(&mut self, text: String) -> Line {
        let line = plain(&text).unwrap_or_else(|| {
            let trimmed = text.trim_start();
            let goes_on = trimmed.len() < text.len() || trimmed.starts_with("Caused by: ");
            Line {
                at: None,
                clock: None,
                thread: None,
                level: if goes_on { self.last } else { self.usual },
                text,
            }
        });
        self.last = line.level;
        line
    }
}

/// UTF-8, or else the one of Windows for western languages, which Java uses for what it says itself.
fn decoded(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().into_iter().map(char::from).collect())
}

/// Reads an event of log4j:
///
/// ```xml
/// <log4j:Event logger="net.minecraft.client.Minecraft" timestamp="1798354310000" level="INFO" thread="main">
///   <log4j:Message><![CDATA[Setting user: Steve]]></log4j:Message>
///   <log4j:Throwable><![CDATA[java.io.IOException: ...]]></log4j:Throwable>
/// </log4j:Event>
/// ```
fn event_in(xml: &str) -> Option<Line> {
    let (head, rest) = xml.split_once('>')?;
    let attribute = |name: &str| {
        let (_, value) = head.split_once(&format!(" {name}=\""))?;
        Some(unescaped(value.split_once('"')?.0))
    };
    let inside = |name: &str| {
        let (_, content) = rest.split_once(&format!("<log4j:{name}><![CDATA["))?;
        let (content, _) = content.split_once(&format!("]]></log4j:{name}>"))?;
        // How an event writes the end of a CDATA that is part of the text.
        Some(content.replace("]]>]]&gt;<![CDATA[", "]]>"))
    };
    let mut text = inside("Message")?;
    if let Some(trace) = inside("Throwable") {
        text = format!("{text}\n{trace}");
    }
    let milliseconds: Option<i64> = attribute("timestamp").and_then(|at| at.parse().ok());
    Some(Line {
        at: milliseconds.map(|at| at / 1000),
        clock: None,
        thread: attribute("thread"),
        level: attribute("level")
            .and_then(|word| level(&word))
            .unwrap_or(LogLevel::Info),
        text: text.trim_end().to_owned(),
    })
}

fn unescaped(text: &str) -> String {
    let pairs = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ];
    let replace = |text: String, (from, to): (&str, &str)| text.replace(from, to);
    pairs.into_iter().fold(text.to_owned(), replace)
}

/// The words of log4j and of the older versions, which use the log of Java.
fn level(word: &str) -> Option<LogLevel> {
    Some(match word {
        "TRACE" | "DEBUG" | "INFO" | "CONFIG" | "FINE" | "FINER" | "FINEST" => LogLevel::Info,
        "WARN" | "WARNING" => LogLevel::Warning,
        "ERROR" | "FATAL" | "SEVERE" => LogLevel::Error,
        _ => return None,
    })
}

/// Reads a line of `latest.log`, `[12:01:07] [Render thread/INFO]: Setting user: Steve`, with the date and
/// the names that mod loaders add, or one of a version before 1.7, `2026-12-27 12:01:07 [INFO] ...`.
fn plain(text: &str) -> Option<Line> {
    static NEW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^\[(?:\S+ )?(\d\d:\d\d:\d\d)(?:\.\d+)?\] \[([^\]]*)/([A-Z]+)\](?: \[[^\]]*\])?: ?(.*)$",
        )
        .expect("the pattern is valid")
    });
    static OLD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\d{4}-\d\d-\d\d (\d\d:\d\d:\d\d) (?:\[([^\]]*)\] )?\[([A-Z]+)\] ?(.*)$")
            .expect("the pattern is valid")
    });
    let found = NEW.captures(text).or_else(|| OLD.captures(text))?;
    Some(Line {
        at: None,
        clock: Some(found[1].to_owned()),
        thread: found.get(2).map(|thread| thread.as_str().to_owned()),
        level: level(&found[3])?,
        text: found[4].to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const EVENT: &str = "<log4j:Event logger=\"net.minecraft.client.Minecraft\" \
        timestamp=\"1798354310999\" level=\"WARN\" thread=\"Render &quot;thread&quot;\">\r\n\
        \t<log4j:Message><![CDATA[Setting user: <Steve>\nand ]]>]]&gt;<![CDATA[ more]]></log4j:Message>\r\n\
        \t<log4j:Throwable><![CDATA[java.io.IOException: gone\n\tat a.B.c(B.java:1)\n]]></log4j:Throwable>\r\n\
        </log4j:Event>\r\n";

    fn read(text: &str) -> Vec<Line> {
        let mut pieces = Pieces::default();
        let mut lines = pieces.take_in(text.as_bytes());
        lines.extend(pieces.end());
        lines
    }

    fn logs() -> GameLogs {
        GameLogs::new(Arc::new(Outlet::to(|_| {})))
    }

    fn texts(log: &GameLog) -> Vec<&str> {
        log.lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn an_event_of_the_game_is_read_wherever_it_is_cut() {
        let expected = Line {
            at: Some(1_798_354_310),
            clock: None,
            thread: Some("Render \"thread\"".into()),
            level: LogLevel::Warning,
            text: "Setting user: <Steve>\nand ]]> more\njava.io.IOException: gone\n\tat a.B.c(B.java:1)"
                .into(),
        };

        assert_eq!(read(EVENT), std::slice::from_ref(&expected));
        let mut pieces = Pieces::default();
        let cut: Vec<Line> = EVENT
            .as_bytes()
            .chunks(7)
            .flat_map(|chunk| pieces.take_in(chunk))
            .collect();
        assert_eq!(cut, [expected]);
    }

    #[test]
    fn plain_lines_say_their_level_or_get_the_one_before_or_the_usual_one() {
        let text = "[12:01:07] [Render thread/WARN]: Pack was made for another version\n\
            [27Dec2026 12:01:08.123] [main/ERROR] [net.minecraftforge/]: It broke\n\
            \tat a.B.c(B.java:1)\n\
            Caused by: java.io.IOException\n\
            2026-12-27 12:01:09 [CLIENT] [INFO] Setting user: Steve\n\
            2026-12-27 12:01:10 [SEVERE] It broke too\n\
            \n\
            Picked up something\n\
            [not a level/AT ALL]: text";

        let lines = read(text);

        let seen: Vec<_> = lines
            .iter()
            .map(|line| {
                let clock = line.clock.as_deref().unwrap_or("-");
                let thread = line.thread.as_deref().unwrap_or("-");
                (clock, thread, line.level, line.text.as_str())
            })
            .collect();
        use LogLevel::{Error, Info, Warning};
        assert_eq!(
            seen,
            [
                (
                    "12:01:07",
                    "Render thread",
                    Warning,
                    "Pack was made for another version"
                ),
                ("12:01:08", "main", Error, "It broke"),
                ("-", "-", Error, "\tat a.B.c(B.java:1)"),
                ("-", "-", Error, "Caused by: java.io.IOException"),
                ("12:01:09", "CLIENT", Info, "Setting user: Steve"),
                ("12:01:10", "-", Error, "It broke too"),
                ("-", "-", Info, "Picked up something"),
                ("-", "-", Info, "[not a level/AT ALL]: text"),
            ]
        );
    }

    #[test]
    fn an_event_that_breaks_off_is_there_as_text() {
        let lines = read("<log4j:Event level=\"INFO\">\n<log4j:Mess");

        assert_eq!(lines.len(), 1);
        assert!(lines[0].text.contains("<log4j:Mess"));
        // One that holds no message, too.
        let lines = read("<log4j:Event level=\"INFO\">\n</log4j:Event>\nnext\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "next");
    }

    #[test]
    fn what_java_says_in_the_letters_of_windows_can_be_read() {
        let lines = Pieces::default().take_in(b"acc\xe8s refus\xe9\n");

        assert_eq!(lines[0].text, "accès refusé");
    }

    #[test]
    fn a_line_without_an_end_does_not_grow_without_limit() {
        let mut pieces = Pieces::default();
        let lines = pieces.take_in(&vec![b'a'; LONGEST_PIECE]);
        assert_eq!(lines, []);

        assert_eq!(pieces.take_in(b"b").len(), 1);
        // Nor does an event.
        let mut lines = pieces.take_in(b"<log4j:Event >\n");
        for _ in 0..LONGEST_PIECE / 1000 + 1 {
            lines.extend(pieces.take_in(&[&[b'a'; 1000][..], b"\n"].concat()));
        }
        assert!(!lines.is_empty());
    }

    #[test]
    fn the_token_is_in_no_line() {
        let logs = logs();
        // It looks like nothing, so only the one who knows it can take it out.
        logs.begin("first", Some(Secret::new("plain-words-token")));

        let long = "x".repeat(LONGEST - 5);
        let text = format!(
            "[main/INFO]: Session is plain-words-token:abc\n--accessToken 12345\n{long}plain-words-token\n"
        );
        logs.add_all("first", read(&text));

        let log = logs.read("first", Path::new("nowhere"), 0);
        let all = texts(&log).join("\n");
        assert!(
            all.starts_with("[main/INFO]: Session is [removed]:abc\n--accessToken [removed]\nx")
        );
        assert!(!all.contains("plain"), "a part of the token is left");
    }

    #[test]
    fn the_name_of_a_thread_is_cleaned_cut_and_counted_like_the_text() {
        let logs = logs();
        logs.begin("first", Some(Secret::new("plain-words-token")));

        let long = "y".repeat(LONGEST_THREAD);
        logs.add_all(
            "first",
            read(&format!(
                "[12:01:07] [plain-words-token {long}/INFO]: one\n"
            )),
        );

        let all = logs.all();
        let kept = &all["first"];
        let thread = kept.lines[0].thread.as_deref().unwrap();
        assert!(thread.starts_with("[removed] yy"), "{thread}");
        assert_eq!(thread.len(), LONGEST_THREAD);
        assert_eq!(kept.bytes, LONGEST_THREAD + "one".len());
    }

    #[test]
    fn the_ui_is_told_once_that_there_is_more() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&told);
        let logs = GameLogs::new(Arc::new(Outlet::to(move |event| {
            heard.lock().unwrap().push(event);
        })));
        logs.begin("first", None);
        logs.tell_of("first");
        told.lock().unwrap().clear();

        logs.tell_of("first");
        assert!(told.lock().unwrap().is_empty());
        logs.add_all("first", read("one\ntwo\n"));
        logs.tell_of("first");
        logs.tell_of("first");
        let told = told.lock().unwrap();
        assert!(matches!(&told[..], [Event::GameLog(id)] if id == "first"));
    }

    #[test]
    fn of_a_long_file_the_end_is_shown_from_a_whole_line_on() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join(GAME).join(FOLDER);
        fs::create_dir_all(&place).unwrap();
        let line = "[12:01:07] [main/ERROR]: some words\n";
        let count = usize::try_from(MOST_OF_A_FILE).unwrap() / line.len();
        fs::write(place.join(LATEST), line.repeat(count + 100)).unwrap();

        let logs = logs();
        logs.read("first", folder.path(), 0);

        let all = logs.all();
        // One is cut and left out, and the others are whole.
        assert_eq!(all["first"].next as usize, count);
        assert!(
            all["first"]
                .lines
                .iter()
                .all(|line| line.text == "some words")
        );
    }

    #[test]
    fn whoever_reads_gets_what_is_new_and_learns_what_is_gone() {
        let logs = logs();
        logs.begin("first", None);
        let write = |count: usize| logs.add_all("first", read(&"line\n".repeat(count)));

        write(3);
        let log = logs.read("first", Path::new("nowhere"), 0);
        assert_eq!((log.lines.len(), log.first, log.next), (3, 0, 3));
        write(2);
        let log = logs.read("first", Path::new("nowhere"), 3);
        assert_eq!(log.lines[0].number, 3);
        assert_eq!((log.lines.len(), log.first, log.next), (2, 0, 5));
        write(MOST_LINES);
        let log = logs.read("first", Path::new("nowhere"), 3);
        assert_eq!(log.lines.len(), MOST_LINES);
        assert_eq!((log.first, log.lines[0].number), (5, 5));
        // The next game goes on with the numbers.
        logs.begin("first", None);
        let log = logs.read("first", Path::new("nowhere"), log.next);
        assert_eq!((log.lines.len(), log.first, log.next), (0, 20_005, 20_005));

        let long = format!("{}\n", "a".repeat(LONGEST));
        logs.add_all("first", read(&long.repeat(MOST_BYTES / LONGEST + 10)));
        let log = logs.read("first", Path::new("nowhere"), 0);
        assert!(log.lines.len() <= MOST_BYTES / LONGEST);
    }

    #[test]
    fn without_a_game_from_here_the_log_is_the_file_of_the_last_one() {
        let folder = tempfile::tempdir().unwrap();
        let logs = logs();
        assert_eq!(logs.read("first", folder.path(), 0).lines, []);

        let of_the_game = folder.path().join(GAME);
        assert_eq!(folder_of_the_logs(&of_the_game), of_the_game);
        let place = of_the_game.join(FOLDER);
        fs::create_dir_all(&place).unwrap();
        assert_eq!(folder_of_the_logs(&of_the_game), place);
        let file = place.join(LATEST);
        fs::write(&file, "[12:01:07] [main/INFO]: one\n[12:01:08] [main/IN").unwrap();
        logs.look_into_the_file("first", folder.path());
        assert_eq!(texts(&logs.read("first", folder.path(), 0)), ["one"]);
        let now = "[12:01:07] [main/INFO]: one\n[12:01:08] [main/INFO]: two\n";
        fs::write(&file, now).unwrap();
        logs.look_into_the_file("first", folder.path());
        assert_eq!(texts(&logs.read("first", folder.path(), 1)), ["two"]);

        // A new game begins the file anew.
        fs::write(&file, format!("{now}[12:01:09] [main/IN")).unwrap();
        logs.look_into_the_file("first", folder.path());
        fs::write(&file, "three\n").unwrap();
        logs.look_into_the_file("first", folder.path());
        assert_eq!(texts(&logs.read("first", folder.path(), 2)), ["three"]);

        // Once a game was started from here, its log comes from the process.
        logs.begin("first", None);
        logs.look_into_the_file("first", folder.path());
        assert_eq!(logs.read("first", folder.path(), 0).lines, []);
    }

    /// The file can be long, and a virus scanner can have it.
    #[test]
    fn whoever_reads_a_file_holds_up_no_other_log() {
        let folder = tempfile::tempdir().unwrap();
        let logs = logs();
        logs.read("first", folder.path(), 0);
        let file = logs.all()["first"].file.clone().unwrap();
        // Somebody reads it, and the next one has to wait.
        let reads = file.lock().unwrap();

        std::thread::scope(|scope| {
            let waits = scope.spawn(|| logs.read("first", folder.path(), 0));
            let began = std::time::Instant::now();
            let mut is_free = false;
            // This test, the log and the one who waits have it.
            while !is_free && began.elapsed() < Duration::from_secs(5) {
                is_free = Arc::strong_count(&file) == 3 && logs.all.try_lock().is_ok();
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(!waits.is_finished());
            // Meanwhile the instance is deleted, and nothing of it comes back.
            if is_free {
                logs.forget("first");
            }
            drop(reads);
            assert_eq!(waits.join().unwrap().lines, []);
            assert!(is_free);
        });
        assert!(logs.all().is_empty());
    }
}
