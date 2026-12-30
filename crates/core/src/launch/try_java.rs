//! Starts Java without a game, to hear whether it starts at all and with the options that it would get. Each launch
//! does it before the game, and the player with Test.

use std::future::Future;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::Command as Program;
use tokio::time::sleep;

#[cfg(windows)]
use super::launcher::NO_WINDOW;
use super::launcher::{AsSet, Launcher};
use super::owned;
use crate::error::{Error, ErrorCode, Result};
use crate::event::LogLevel;
use crate::instance;
use crate::java::JavaTest;
use crate::java::answer::{self, Reason};
use crate::meta::Resolved;
use crate::net::CancellationToken;
use crate::store::{apart, on_the_disk};
use crate::text::{Text, fill, say};

/// How long Java may take to say its version. The first time a virus scanner reads all of it.
const PATIENCE_WITH_JAVA: Duration = Duration::from_secs(60);

/// How much of what Java says goes into the log.
const MOST_OF_JAVA: usize = 1000;

/// What came of one start.
enum Started {
    /// With all that Java said.
    Yes(String),
    /// It ended with an error, and this is what it said.
    No(String),
    /// It never ended.
    NoAnswer(String),
    /// It did not come so far, and this is what the system said.
    NotAtAll(String),
}

/// When Java itself crashes, as without enough memory, it writes a file with the folders and the name of the player in
/// it, into the folder of the game. Nobody needs the one of a test.
const NO_CRASH_FILE: &str = if cfg!(windows) {
    "-XX:ErrorFile=NUL"
} else {
    "-XX:ErrorFile=/dev/null"
};

/// What Java makes of the options of an instance.
pub(super) enum Tried {
    /// It starts. Perhaps with an option that it has no use for.
    Starts(Option<String>),
    Refuses {
        why: Reason,
        /// For the log.
        detail: String,
        /// Whether it starts when the further options are left out.
        starts_without: bool,
    },
}

/// Test, for the player who has changed the options.
impl Launcher {
    /// With `stop` the player waits for it no longer. No Java of it is left then.
    pub async fn test_java_options(&self, id: &str, stop: &CancellationToken) -> Result<JavaTest> {
        let set = self.as_set(id).await?;
        if !set.instance.installed {
            let detail = format!("{id:?} is not installed, and so is its Java");
            let message = say("java.test.not-installed");
            return Err(Error::new(ErrorCode::InvalidInput, message, detail));
        }
        let resolved = self.resolved_in_the_store(&set).await?;
        let java = self.installer.java_of(&resolved).await?;
        let version = resolved.java.major.to_string();
        let tried = self.try_options(id, &set, &resolved, &java, false, stop);
        Ok(match tried.await? {
            Tried::Starts(passed_over) => JavaTest {
                accepts: true,
                text: match passed_over {
                    Some(name) => fill(
                        "java.test.passed-over",
                        &[("version", &version), ("name", &name)],
                    ),
                    None => fill("java.test.accepts", &[("version", &version)]),
                },
                starts_without: true,
                is_memory: false,
            },
            Tried::Refuses {
                why,
                detail,
                starts_without,
            } => {
                let line = format!("the test of the Java options of {id:?}: {detail}");
                self.installer.out.log(LogLevel::Warning, line);
                JavaTest {
                    accepts: false,
                    // What Java says can stand in it.
                    text: self.installer.out.clean_text(&why.text),
                    starts_without,
                    is_memory: why.is_memory,
                }
            }
        })
    }

    /// Lets Java start with the options that the game would get. That also finds what no look at its files can: a
    /// program that something keeps from running, and a folder that Java cannot find its own files in. With
    /// `is_enough_once` options that Java has started with are not tried again. It fails when Java does not start with
    /// no options at all. When it answers, and also when it was stopped, every Java that it started has ended.
    pub(super) async fn try_options(
        &self,
        id: &str,
        set: &AsSet,
        resolved: &Resolved,
        java: &Path,
        is_enough_once: bool,
        stop: &CancellationToken,
    ) -> Result<Tried> {
        let owned = owned(resolved);
        let fixed = without_places(&owned);
        let options = |java: crate::java::ResolvedJava| {
            let mut options = java.options(&resolved.default_user_jvm);
            options.retain(|one| !needs_no_test(one));
            options.extend(fixed.iter().cloned());
            options
        };
        let settings = self.java_settings(set, &owned, Some(resolved));
        let without = options(settings.clone().without_the_further_ones());
        let with = options(settings);
        // Where the game runs, because an option can name a file from there. When that folder cannot be used, the start
        // of the game says so.
        let this = id.to_owned();
        let place = move |root: &Path| {
            instance::game_of(root, &this).or_else(|_| instance::folder_of(root, &this))
        };
        let game = on_the_disk(&self.installer.root, place).await?;
        let start =
            |options: Vec<String>| start(java, options, &game, sleep(PATIENCE_WITH_JAVA), stop);

        let launches = &self.launches;
        if is_enough_once && launches.has_started_with(id, java, &with) {
            return match start(Vec::new()).await? {
                Started::Yes(_) => Ok(Tried::Starts(None)),
                Started::No(said) | Started::NoAnswer(said) | Started::NotAtAll(said) => {
                    Err(does_not_start(java, &said))
                }
            };
        }
        let version = resolved.java.major.to_string();
        let (said, why) = match start(with.clone()).await? {
            Started::Yes(said) => {
                launches.starts_with(id, java, &with);
                let passed_over = answer::passed_over(&said, &with).map(str::to_owned);
                return Ok(Tried::Starts(passed_over));
            }
            Started::No(said) => {
                let why = answer::why_not(&said, &with, &version);
                (said, why)
            }
            Started::NoAnswer(said) => (said, unclear(say("java.test.no-answer"))),
            Started::NotAtAll(said) => (said, unclear(say("java.test.no-reason"))),
        };
        let starts_without = with != without && matches!(start(without).await?, Started::Yes(_));
        if !starts_without
            && let Started::No(said) | Started::NoAnswer(said) | Started::NotAtAll(said) =
                start(Vec::new()).await?
        {
            return Err(does_not_start(java, &said));
        }
        Ok(Tried::Refuses {
            why,
            detail: format!(
                "{} with {}: {}",
                java.display(),
                in_short(&with.join(" ")),
                in_short(&said)
            ),
            starts_without,
        })
    }
}

/// What a version gives Java by itself, but for what has a place in it that only a launch knows. A value can stand in
/// a word of its own, and goes with its option.
fn without_places(owned: &[String]) -> Vec<String> {
    let mut options: Vec<&[String]> = Vec::new();
    let mut from = 0;
    for at in 1..=owned.len() {
        if owned.get(at).is_none_or(|one| one.starts_with('-')) {
            options.push(&owned[from..at]);
            from = at;
        }
    }
    options.retain(|words| !words.iter().any(|word| word.contains("${")));
    options.concat()
}

/// One that Java knows and that only costs time here. The first two wait for somebody who looks for errors in the
/// game, and the last one fills all the memory.
fn needs_no_test(option: &str) -> bool {
    option.starts_with("-agentlib:jdwp")
        || option.starts_with("-Xrunjdwp")
        || option == "-XX:+AlwaysPreTouch"
}

/// Lets Java say its version, with these options, until `is_too_long` is over. It runs in the folder of the instance, which cannot be deleted
/// meanwhile, so it has ended when this answers, whatever came of it.
async fn start(
    java: &Path,
    options: Vec<String>,
    folder: &Path,
    is_too_long: impl Future<Output = ()>,
    stop: &CancellationToken,
) -> Result<Started> {
    let mut program = Program::new(java);
    program
        .args(options)
        .arg(NO_CRASH_FILE)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir(folder)
        .kill_on_drop(true);
    #[cfg(windows)]
    program.creation_flags(NO_WINDOW);
    // The start itself blocks, and only what comes after it can be waited for.
    let mut child = match apart(move || program.spawn()).await? {
        Ok(child) => child,
        Err(error) => return Ok(Started::NotAtAll(error.to_string())),
    };
    let mut complains = child.stderr.take().expect("it is piped");
    let mut says = child.stdout.take().expect("it is piped");
    // An old Java says some of it where a program says what is right.
    let (mut said, mut more) = (Vec::new(), Vec::new());
    let answer = async {
        tokio::try_join!(
            complains.read_to_end(&mut said),
            says.read_to_end(&mut more),
            child.wait()
        )
    };
    let answer = tokio::select! {
        biased;
        () = stop.cancelled() => None,
        answer = answer => Some(answer.map(Some)),
        () = is_too_long => Some(Ok(None)),
    };
    if !matches!(answer, Some(Ok(Some(_)))) {
        // One that has ended meanwhile cannot be killed, and that is as good.
        let _ = child.kill().await;
    }
    Ok(match answer {
        None => return Err(Error::cancelled()),
        Some(Ok(None)) => Started::NoAnswer("it did not answer in time".to_owned()),
        Some(Err(error)) => Started::NotAtAll(error.to_string()),
        Some(Ok(Some((_, _, status)))) => {
            said.push(b'\n');
            said.append(&mut more);
            let said = String::from_utf8_lossy(&said).trim().to_owned();
            match status.success() {
                true => Started::Yes(said),
                false => Started::No(said),
            }
        }
    })
}

fn unclear(text: Text) -> Reason {
    Reason {
        text,
        is_memory: false,
    }
}

fn in_short(said: &str) -> String {
    said.chars().take(MOST_OF_JAVA).collect()
}

fn does_not_start(java: &Path, said: &str) -> Error {
    super::launcher::does_not_start(java, &format!("-version: {}", in_short(said)))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// The stand-in waits for two minutes.
    #[tokio::test]
    async fn a_java_that_does_not_answer_is_ended() {
        let folder = tempfile::tempdir().unwrap();
        let hangs = vec!["-Dstand-in.hang=hang.txt".to_owned()];
        let java = folder.path().join("java.exe");
        std::fs::write(&java, mc_launcher_test_server::STAND_IN_JAVA).unwrap();
        let process = Cell::new(0);
        let hangs_now = async {
            while process.get() == 0 {
                sleep(Duration::from_millis(5)).await;
                let said = std::fs::read_to_string(folder.path().join("hang.txt"));
                process.set(said.unwrap_or_default().parse().unwrap_or(0));
            }
        };

        let stop = CancellationToken::new();
        let started = start(&java, hangs, folder.path(), hangs_now, &stop).await;

        assert!(matches!(started, Ok(Started::NoAnswer(_))));
        assert_eq!(crate::launch::running::Running::look(process.get()), None);
    }

    #[test]
    fn an_option_of_the_version_is_tried_with_its_value_and_without_a_place_of_the_launch() {
        let words = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
        let owned = "-XX:A=1 --add-exports a/b=c -Djna=${natives}/jna -cp ${classpath} -Db=2";
        let tried = "-XX:A=1 --add-exports a/b=c -Db=2";
        assert_eq!(without_places(&words(owned)), words(tried));
        assert_eq!(without_places(&words("-cp ${classpath}")), [""; 0]);
        assert_eq!(without_places(&[]), [""; 0]);
    }
}
