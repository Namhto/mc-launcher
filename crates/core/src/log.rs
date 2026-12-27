//! The file of the launcher log.
//!
//! One line per entry: the moment in UTC, the level, the text. When the file is full it becomes
//! `launcher.1.log`, and the ones before it move up by one.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use time::OffsetDateTime;

use crate::event::{LogLevel, LogLine};

/// The folder of the log inside the data folder.
pub(crate) const FOLDER: &str = "logs";

/// How large the file gets before the next one begins.
const LARGEST: u64 = 1024 * 1024;
/// How many full files are kept beside the one that is written.
const KEPT: u32 = 3;
/// The longest text of a line, in characters. The rest is cut off.
const LONGEST: usize = 8000;

#[derive(Debug)]
pub(crate) struct LogFile {
    folder: PathBuf,
    largest: u64,
    /// Held while the files are used: two threads that found the file full would each move it up.
    turn: Mutex<()>,
}

impl LogFile {
    pub fn in_folder(folder: PathBuf) -> Self {
        Self {
            folder,
            largest: LARGEST,
            turn: Mutex::new(()),
        }
    }

    /// The file that is written, or a full one: 1 is the latest of those.
    fn path(&self, number: u32) -> PathBuf {
        self.folder.join(match number {
            0 => "launcher.log".to_owned(),
            _ => format!("launcher.{number}.log"),
        })
    }

    /// Adds a line. A line that cannot be written is lost: there is no other place to say so, and
    /// the launcher works without its log. The file is opened for each line, so a player can move
    /// or delete it at any time.
    pub fn write(&self, line: &LogLine) {
        let _ = self.try_to_write(&as_written(line, OffsetDateTime::now_utc()));
    }

    fn try_to_write(&self, line: &str) -> io::Result<()> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let mut file = self.open()?;
        let written = file.metadata()?.len();
        if written > 0 && written + line.len() as u64 > self.largest {
            drop(file);
            self.begin_the_next();
            file = self.open()?;
        }
        // In one piece, so that a line is never half there.
        file.write_all(line.as_bytes())
    }

    fn open(&self) -> io::Result<File> {
        let open = || File::options().create(true).append(true).open(self.path(0));
        match open() {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                fs::create_dir_all(&self.folder)?;
                open()
            }
            opened => opened,
        }
    }

    /// Makes room for a new file. When another program holds the full one, it goes on being written,
    /// the older ones stay where they are, and the next line tries again.
    fn begin_the_next(&self) {
        let aside = self.folder.join("launcher.full.log");
        if fs::rename(self.path(0), &aside).is_err() {
            return;
        }
        for number in (1..KEPT).rev() {
            let _ = fs::rename(self.path(number), self.path(number + 1));
        }
        if fs::rename(&aside, self.path(1)).is_err() {
            let _ = fs::rename(&aside, self.path(0));
        }
    }

    /// The last lines with an error, the newest last, without the word for their level. An error that came
    /// again and again is there once, with the last time, or it would push out all others.
    pub fn errors(&self, most: usize) -> io::Result<Vec<String>> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found: Vec<String> = Vec::new();
        let mut known = HashSet::new();
        for number in 0..=KEPT {
            let content = match fs::read(self.path(number)) {
                Ok(content) => content,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            let content = String::from_utf8_lossy(&content);
            let errors = content.lines().rev().filter_map(|line| {
                let (moment, rest) = line.split_once(' ')?;
                let text = rest
                    .strip_prefix(word(LogLevel::Error))?
                    .strip_prefix(' ')?;
                known
                    .insert(text.to_owned())
                    .then(|| format!("{moment} {text}"))
            });
            found.extend(errors.take(most - found.len()));
            if found.len() == most {
                break;
            }
        }
        found.reverse();
        Ok(found)
    }
}

fn word(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Info => "INFO",
        LogLevel::Warning => "WARNING",
        LogLevel::Error => "ERROR",
    }
}

fn as_written(line: &LogLine, now: OffsetDateTime) -> String {
    let (date, time) = (now.date(), now.time());
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z {} {}\n",
        date.year(),
        u8::from(date.month()),
        date.day(),
        time.hour(),
        time.minute(),
        time.second(),
        word(line.level),
        on_one_line(&line.text)
    )
}

/// A text as one line that shows all it holds. What would begin a new line, steer a terminal or turn
/// the reading direction is written as its code, so nothing in a text can pass for another entry.
fn on_one_line(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let text = text.trim_end();
    for sign in text.chars().take(LONGEST) {
        if is_unseen(sign) {
            shown.extend(sign.escape_default());
        } else {
            shown.push(sign);
        }
    }
    if text.chars().nth(LONGEST).is_some() {
        shown.push_str("...");
    }
    shown
}

pub(crate) fn is_unseen(sign: char) -> bool {
    sign.is_control()
        || matches!(sign, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn error(text: &str) -> LogLine {
        LogLine {
            level: LogLevel::Error,
            text: text.to_owned(),
        }
    }

    fn log(largest: u64) -> (LogFile, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let log = LogFile {
            folder: folder.path().join("logs"),
            largest,
            turn: Mutex::new(()),
        };
        (log, folder)
    }

    /// The texts of a file, without the moment and the level.
    fn texts(log: &LogFile, number: u32) -> Vec<String> {
        fs::read_to_string(log.path(number))
            .unwrap_or_default()
            .lines()
            .map(|line| line.splitn(3, ' ').nth(2).unwrap().to_owned())
            .collect()
    }

    #[test]
    fn a_line_has_the_moment_the_level_and_the_text() {
        let moment = OffsetDateTime::from_unix_timestamp(1_798_207_923).unwrap();
        let line = |level| LogLine {
            level,
            text: "é is fine\n".to_owned(),
        };

        assert_eq!(
            as_written(&line(LogLevel::Info), moment),
            "2026-12-25T14:12:03Z INFO é is fine\n"
        );
        assert_eq!(
            as_written(&line(LogLevel::Warning), moment),
            "2026-12-25T14:12:03Z WARNING é is fine\n"
        );
    }

    #[test]
    fn a_text_cannot_pass_for_another_line_or_steer_what_shows_it() {
        let text =
            "one\r\n2026-12-25T14:12:03Z ERROR two\0\u{1b}[2J\u{85}\u{2028}\u{202e}three\u{200b}";

        assert_eq!(
            on_one_line(text),
            r"one\r\n2026-12-25T14:12:03Z ERROR two\u{0}\u{1b}[2J\u{85}\u{2028}\u{202e}three\u{200b}"
        );
    }

    #[test]
    fn a_long_text_is_cut_between_characters() {
        assert_eq!(on_one_line(&"é".repeat(LONGEST)), "é".repeat(LONGEST));
        assert_eq!(
            on_one_line(&"é".repeat(LONGEST + 1)),
            "é".repeat(LONGEST) + "..."
        );
    }

    #[test]
    fn the_file_goes_on_where_an_earlier_run_ended() {
        let (log, _folder) = log(LARGEST);
        log.write(&error("one"));
        LogFile::in_folder(log.folder.clone()).write(&error("two"));

        assert_eq!(texts(&log, 0), ["one", "two"]);
    }

    #[test]
    fn a_full_file_moves_up_and_the_oldest_goes() {
        // Two lines of this length fit, a third does not.
        let (log, _folder) = log(65);
        for number in 1..=11 {
            log.write(&error(&format!("n{number:02}")));
        }

        assert_eq!(texts(&log, 0), ["n11"]);
        assert_eq!(texts(&log, 1), ["n09", "n10"]);
        assert_eq!(texts(&log, 2), ["n07", "n08"]);
        assert_eq!(texts(&log, 3), ["n05", "n06"]);
        assert_eq!(fs::read_dir(&log.folder).unwrap().count(), 4);
        assert!(fs::metadata(log.path(1)).unwrap().len() <= 65);
    }

    #[test]
    fn a_line_longer_than_a_file_is_written_all_the_same() {
        let (log, _folder) = log(10);
        log.write(&error("one"));
        log.write(&error("two"));

        assert_eq!(texts(&log, 0), ["two"]);
        assert_eq!(texts(&log, 1), ["one"]);
    }

    #[test]
    fn a_full_file_that_cannot_move_up_goes_on_being_written() {
        let (log, _folder) = log(10);
        log.write(&error("one"));
        fs::create_dir_all(log.path(1).join("in the way")).unwrap();
        fs::create_dir_all(log.path(2).join("in the way")).unwrap();
        fs::create_dir_all(log.path(3).join("in the way")).unwrap();

        log.write(&error("two"));

        assert_eq!(texts(&log, 0), ["one", "two"]);
    }

    /// As a program does that shows the file while it grows.
    #[cfg(windows)]
    #[test]
    fn a_full_file_that_another_program_holds_costs_no_older_one() {
        use std::os::windows::fs::OpenOptionsExt;
        const READ_AND_WRITE_BUT_NOT_DELETE: u32 = 3;
        let (log, _folder) = log(65);
        for number in 1..=8 {
            log.write(&error(&format!("n{number:02}")));
        }
        let held = File::options()
            .read(true)
            .share_mode(READ_AND_WRITE_BUT_NOT_DELETE)
            .open(log.path(0))
            .unwrap();

        log.write(&error("n09"));
        log.write(&error("n10"));

        assert_eq!(texts(&log, 0), ["n07", "n08", "n09", "n10"]);
        assert_eq!(texts(&log, 1), ["n05", "n06"]);
        assert_eq!(texts(&log, 2), ["n03", "n04"]);
        assert_eq!(texts(&log, 3), ["n01", "n02"]);

        drop(held);
        log.write(&error("n11"));

        assert_eq!(texts(&log, 0), ["n11"]);
        assert_eq!(texts(&log, 1), ["n07", "n08", "n09", "n10"]);
        assert_eq!(texts(&log, 3), ["n03", "n04"]);
    }

    #[test]
    fn many_threads_lose_no_line_when_a_file_is_full() {
        // A line has 33 bytes, so all of them fit into the four files.
        let (log, _folder) = log(33 * 210);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let log = &log;
                scope.spawn(move || {
                    for number in 0..100 {
                        log.write(&error(&format!("n{thread}-{number:02}")));
                    }
                });
            }
        });

        let kept: Vec<usize> = (0..=KEPT).map(|number| texts(&log, number).len()).collect();
        assert_eq!(kept.iter().sum::<usize>(), 800, "{kept:?}");
    }

    #[test]
    fn a_log_that_cannot_be_written_disturbs_nobody() {
        let (log, _folder) = log(LARGEST);
        fs::create_dir_all(log.path(0)).unwrap();

        log.write(&error("lost"));

        assert!(log.errors(5).is_err());
    }

    #[test]
    fn the_last_errors_are_found_across_the_files() {
        let (log, _folder) = log(65);
        assert_eq!(log.errors(5).unwrap(), [] as [&str; 0]);
        for number in 1..=6 {
            log.write(&error(&format!("n{number:02}")));
        }
        log.write(&LogLine {
            level: LogLevel::Warning,
            text: "ERROR is only a word here".to_owned(),
        });

        let last = |most| -> Vec<String> {
            let found = log.errors(most).unwrap();
            found
                .iter()
                .map(|line| line.split_once("Z ").unwrap().1.to_owned())
                .collect()
        };
        assert_eq!(last(3), ["n04", "n05", "n06"]);
        assert_eq!(last(50), ["n01", "n02", "n03", "n04", "n05", "n06"]);
        assert_eq!(last(0), [] as [&str; 0]);

        // One that came again is there once, where it came last.
        for text in ["n02", "again", "again"] {
            log.write(&error(text));
        }
        assert_eq!(last(3), ["n06", "n02", "again"]);
    }
}
