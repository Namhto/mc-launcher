//! JSON files that are whole at any moment and know which version of their format they have.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread::sleep;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::{Error, ErrorCode, Result};
use crate::text::fill;

/// The content of one kind of JSON file, without the `schema` number, which `read` and `write`
/// take care of.
pub trait Document: Serialize + DeserializeOwned {
    /// The version of the format. It goes up by one when older files no longer fit the type.
    const SCHEMA: u32;

    /// Changes the content of a file from format `from` to `from + 1`. `read` calls it as often as
    /// it takes. A format that can no longer be read gives an error that says why.
    fn migrate(from: u32, content: &mut Map<String, Value>) -> std::result::Result<(), String> {
        let _ = content;
        Err(format!("there is no migration from schema {from}"))
    }
}

/// Far more than any of these files has. A player can get a folder from somebody else, and what is in it
/// must not fill the memory.
const LARGEST: u64 = 16 * 1024 * 1024;

/// The content of a file, up to the first byte that is too much.
fn content_of(path: &Path) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    File::open(path)?
        .take(LARGEST + 1)
        .read_to_end(&mut content)?;
    Ok(content)
}

/// Reads a file, in whatever older format it is. `None` when there is no such file. The file itself
/// stays as it is until the next `write`.
pub fn read<T: Document>(path: &Path) -> Result<Option<T>> {
    let bytes = match patiently(|| content_of(path)) {
        Ok(bytes) if bytes.len() as u64 > LARGEST => {
            return Err(damaged(path, "it is too large"));
        }
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(path, error)),
    };
    let mut content: Map<String, Value> =
        serde_json::from_slice(&bytes).map_err(|error| damaged(path, error))?;
    let schema = content
        .remove("schema")
        .and_then(|schema| schema.as_u64())
        .and_then(|schema| u32::try_from(schema).ok())
        .ok_or_else(|| damaged(path, "it has no schema number"))?;
    if schema > T::SCHEMA {
        return Err(Error::new(
            ErrorCode::NewerFile,
            fill("file.newer", &[("file", &name(path))]),
            format!(
                "{}: schema {schema}, known is {}",
                path.display(),
                T::SCHEMA
            ),
        ));
    }
    for from in schema..T::SCHEMA {
        T::migrate(from, &mut content)
            .map_err(|reason| damaged(path, format!("migration from schema {from}: {reason}")))?;
    }
    serde_json::from_value(Value::Object(content))
        .map(Some)
        .map_err(|error| damaged(path, error))
}

/// Writes a file so that whoever reads it, now or after a crash, finds the old content or the new
/// one and never a part. The folder has to exist.
pub fn write<T: Document>(path: &Path, content: &T) -> Result<()> {
    #[derive(Serialize)]
    struct Numbered<'a, T> {
        schema: u32,
        #[serde(flatten)]
        content: &'a T,
    }
    let numbered = Numbered {
        schema: T::SCHEMA,
        content,
    };
    let mut bytes = serde_json::to_vec_pretty(&numbered).map_err(|error| {
        Error::new(
            ErrorCode::InvalidInput,
            fill("file.not-written", &[("file", &name(path))]),
            format!("{}: {error}", path.display()),
        )
    })?;
    bytes.push(b'\n');
    replace(path, &bytes)
}

/// Renames a damaged file, so that a new one can take its place and nothing is lost. The name says what
/// it is: `launcher.json.damaged`. One that was put aside earlier is replaced.
pub fn set_aside(path: &Path) -> Result<()> {
    patiently(|| fs::rename(path, beside(path, ".damaged"))).map_err(|error| not_saved(path, error))
}

/// Writes a temporary file beside the target and renames it over the target.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    // The temporary file has a fixed name, so what a crash leaves behind is overwritten by the next
    // write. That takes one writer at a time: this lock within the process, and the lock of the data
    // folder between processes.
    static ONE_WRITER: Mutex<()> = Mutex::new(());
    let _writer = ONE_WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    replace_alone(path, bytes)
}

fn replace_alone(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = temporary(path);
    // A player can get a folder from somebody else. A link that lies there under this name would lead the
    // content into another file, so what is there goes first.
    let made = patiently(|| match fs::remove_file(&temporary) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => File::create_new(&temporary),
    });
    let written = made
        .and_then(|mut file| {
            file.write_all(bytes)?;
            // Without this, a power cut after the rename could leave an empty file.
            file.sync_all()
        })
        .and_then(|()| patiently(|| fs::rename(&temporary, path)));
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return Err(not_saved(path, error));
    }
    Ok(())
}

fn temporary(path: &Path) -> PathBuf {
    beside(path, ".tmp")
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// On Windows a virus scanner or a backup program that has a file open for a moment makes others fail
/// on it, so they get a few more chances.
pub(crate) fn patiently<T>(action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let mut pauses = [10, 30, 100, 300].into_iter();
    loop {
        match action() {
            Err(error) if in_use(&error) => match pauses.next() {
                Some(pause) => sleep(Duration::from_millis(pause)),
                None => return Err(error),
            },
            done => return done,
        }
    }
}

/// Whether another program, or the way the file is protected, keeps the launcher from it.
pub(crate) fn in_use(error: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION, for which Rust has no kind. Replacing a file
    // that is open is denied instead.
    const SHARING_VIOLATIONS: [i32; 2] = [32, 33];
    error.kind() == io::ErrorKind::PermissionDenied
        || cfg!(windows)
            && error
                .raw_os_error()
                .is_some_and(|code| SHARING_VIOLATIONS.contains(&code))
}

/// Windows does not replace a file that is marked as read-only. Whoever replaces a file of the shared store
/// takes the mark away first, because no player changes those files. It is not for the files of an instance:
/// they are the player's, and so is the mark. When it does not work, replacing the file says why.
#[cfg(windows)]
pub(crate) fn allow_to_replace(file: &Path) {
    let Ok(mut permissions) = fs::metadata(file).map(|found| found.permissions()) else {
        return;
    };
    if permissions.readonly() {
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "only Unix gives it to everyone"
        )]
        permissions.set_readonly(false);
        let _ = fs::set_permissions(file, permissions);
    }
}

#[cfg(not(windows))]
pub(crate) fn allow_to_replace(_file: &Path) {}

/// Makes the folder that a file goes into. It blocks.
pub(crate) fn make_room(path: &Path) -> Result<()> {
    let made = path.parent().map_or(Ok(()), fs::create_dir_all);
    made.map_err(|error| not_saved(path, error))
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

pub(crate) fn unreadable(path: &Path, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::Storage,
        fill("file.unreadable", &[("file", &name(path))]),
        format!("{}: {reason}", path.display()),
    )
}

/// The most characters of a reason that go into the log. It can quote what is in the file.
const LONGEST_REASON: usize = 300;

pub(crate) fn damaged(path: &Path, reason: impl std::fmt::Display) -> Error {
    let reason: String = reason.to_string().chars().take(LONGEST_REASON).collect();
    Error::new(
        ErrorCode::DamagedFile,
        fill("file.damaged", &[("file", &name(path))]),
        format!("{}: {reason}", path.display()),
    )
}

pub(crate) fn not_saved(path: &Path, reason: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::Storage,
        fill("file.not-saved", &[("file", &name(path))]),
        format!("{}: {reason}", path.display()),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    /// A file in its third format. The first had `ram` as a text in gigabytes, the second as a
    /// number, the third has it in megabytes under another name.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Settings {
        name: String,
        memory_mb: u32,
    }

    impl Document for Settings {
        const SCHEMA: u32 = 3;

        fn migrate(from: u32, content: &mut Map<String, Value>) -> std::result::Result<(), String> {
            let ram = content.remove("ram").ok_or("ram is missing")?;
            match from {
                1 => {
                    let ram: u32 = ram
                        .as_str()
                        .and_then(|ram| ram.parse().ok())
                        .ok_or("bad ram")?;
                    content.insert("ram".into(), ram.into());
                }
                2 => {
                    let ram = ram.as_u64().ok_or("bad ram")?;
                    content.insert("memory_mb".into(), (ram * 1024).into());
                }
                _ => return Err("it is too old".into()),
            }
            Ok(())
        }
    }

    fn settings(name: &str) -> Settings {
        Settings {
            name: name.into(),
            memory_mb: 4096,
        }
    }

    fn file(content: &str) -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("launcher.json");
        fs::write(&path, content).unwrap();
        (temp, path)
    }

    fn files_in(folder: &Path) -> Vec<String> {
        let files = fs::read_dir(folder).unwrap();
        files.map(|file| name(&file.unwrap().path())).collect()
    }

    #[test]
    fn a_file_of_any_size_is_not_taken_into_the_memory() {
        let (_temp, path) = file("");
        let whole = r#"{ "schema": 3, "name": "a", "memory_mb": 4096 }"#;
        let with_room = |size: u64| format!("{whole}{}", " ".repeat(size as usize - whole.len()));

        fs::write(&path, with_room(LARGEST)).unwrap();
        assert_eq!(read::<Settings>(&path).unwrap(), Some(settings("a")));
        fs::write(&path, with_room(LARGEST + 1)).unwrap();
        let refused = read::<Settings>(&path).unwrap_err();
        assert_eq!(refused.code, ErrorCode::DamagedFile);
    }

    #[test]
    fn what_is_written_is_read_again() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("launcher.json");

        write(&path, &settings("first")).unwrap();
        write(&path, &settings("second")).unwrap();

        assert_eq!(read(&path).unwrap(), Some(settings("second")));
        assert_eq!(files_in(temp.path()), ["launcher.json"]);
    }

    #[test]
    fn a_file_is_made_for_people_and_starts_with_its_schema() {
        let (_temp, path) = file("");

        write(&path, &settings("one")).unwrap();

        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "{\n  \"schema\": 3,\n  \"name\": \"one\",\n  \"memory_mb\": 4096\n}\n"
        );
    }

    #[test]
    fn a_file_that_does_not_exist_is_no_error() {
        let temp = tempfile::tempdir().unwrap();

        assert_eq!(
            read::<Settings>(&temp.path().join("no.json")).unwrap(),
            None
        );
    }

    #[test]
    fn older_formats_are_migrated_step_by_step_and_the_file_stays() {
        for (schema, ram) in [(1, json!("4")), (2, json!(4))] {
            let old = json!({ "schema": schema, "name": "old", "ram": ram }).to_string();
            let (_temp, path) = file(&old);

            assert_eq!(read(&path).unwrap(), Some(settings("old")));
            assert_eq!(fs::read_to_string(path).unwrap(), old);
        }
    }

    #[test]
    fn a_newer_format_is_refused_as_such() {
        let (_temp, path) = file(r#"{ "schema": 4, "name": "x", "memory_mb": 1 }"#);

        let error = read::<Settings>(&path).unwrap_err();

        assert_eq!(error.code, ErrorCode::NewerFile);
        assert!(error.message.contains("launcher.json"));
    }

    #[test]
    fn a_damaged_file_is_refused_and_stays() {
        for content in [
            "",
            "{ \"schema\": 3, \"na",
            "[]",
            r#"{ "name": "x", "memory_mb": 1 }"#,
            r#"{ "schema": -1, "name": "x", "memory_mb": 1 }"#,
            r#"{ "schema": 3, "name": 5, "memory_mb": 1 }"#,
            r#"{ "schema": 0, "name": "x", "ram": "4" }"#,
            r#"{ "schema": 1, "name": "x" }"#,
        ] {
            let (_temp, path) = file(content);

            let error = read::<Settings>(&path).unwrap_err();

            assert_eq!(error.code, ErrorCode::DamagedFile, "{content}");
            assert_eq!(fs::read_to_string(path).unwrap(), content);
        }
    }

    #[test]
    fn what_a_damaged_file_says_does_not_fill_the_log() {
        let number = format!(
            r#"{{ "schema": 3, "name": "x", "memory_mb": "{}" }}"#,
            "a".repeat(5000)
        );
        let (_temp, path) = file(&number);

        let error = read::<Settings>(&path).unwrap_err();

        assert!(error.detail.contains("invalid type: string"), "{error}");
        assert!(error.detail.len() < 1000, "{} bytes", error.detail.len());
    }

    #[test]
    fn a_file_that_is_put_aside_keeps_its_content_and_replaces_an_earlier_one() {
        let (temp, path) = file("first");
        set_aside(&path).unwrap();
        fs::write(&path, "second").unwrap();

        set_aside(&path).unwrap();

        assert_eq!(files_in(temp.path()), ["launcher.json.damaged"]);
        let aside = temp.path().join("launcher.json.damaged");
        assert_eq!(fs::read_to_string(aside).unwrap(), "second");
        assert_eq!(set_aside(&path).unwrap_err().code, ErrorCode::Storage);
    }

    #[test]
    fn what_a_crash_left_behind_is_not_in_the_way() {
        let (temp, path) = file("");
        fs::write(temporary(&path), "half a fi").unwrap();

        write(&path, &settings("one")).unwrap();

        assert_eq!(read(&path).unwrap(), Some(settings("one")));
        assert_eq!(files_in(temp.path()), ["launcher.json"]);
    }

    #[test]
    fn a_link_in_the_place_of_the_temporary_file_leads_nowhere() {
        let (folder, path) = file("{}");
        let other = folder.path().join("other.txt");
        fs::write(&other, "of the player").unwrap();
        fs::hard_link(&other, temporary(&path)).unwrap();

        write(&path, &settings("new")).unwrap();

        assert_eq!(fs::read_to_string(&other).unwrap(), "of the player");
        assert_eq!(read::<Settings>(&path).unwrap(), Some(settings("new")));
        assert!(!temporary(&path).exists());
    }

    #[test]
    fn a_write_that_fails_leaves_the_target_and_no_temporary_file() {
        let temp = tempfile::tempdir().unwrap();
        // A folder that is not empty cannot be replaced by a file.
        let path = temp.path().join("launcher.json");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), "").unwrap();

        let error = write(&path, &settings("one")).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(files_in(temp.path()), ["launcher.json"]);
        assert_eq!(files_in(&path), ["inside"]);
    }

    /// Opens a file for a moment in a way that lets nobody else use it. A test that writes meanwhile
    /// calls `replace_alone`, because waiting for the writers of other tests could take that moment.
    pub(crate) fn hold(path: &Path) -> std::thread::JoinHandle<()> {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
        let open = options.open(path).unwrap();
        std::thread::spawn(move || {
            sleep(Duration::from_millis(60));
            drop(open);
        })
    }

    #[test]
    fn a_target_that_is_open_elsewhere_for_a_moment_is_still_replaced() {
        let (_temp, path) = file("old");
        let holder = hold(&path);

        replace_alone(&path, b"new").unwrap();

        holder.join().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "new");
    }

    #[test]
    fn a_temporary_file_that_is_open_elsewhere_for_a_moment_is_no_problem() {
        let (_temp, path) = file("old");
        fs::write(temporary(&path), "").unwrap();
        let holder = hold(&temporary(&path));

        replace_alone(&path, b"new").unwrap();

        holder.join().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "new");
    }

    #[test]
    fn a_file_that_is_open_elsewhere_for_a_moment_is_still_read() {
        let (_temp, path) = file("");
        write(&path, &settings("one")).unwrap();
        let holder = hold(&path);

        assert_eq!(read(&path).unwrap(), Some(settings("one")));

        holder.join().unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_does_not_count_as_missing() {
        let temp = tempfile::tempdir().unwrap();

        let error = read::<Settings>(temp.path()).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
    }

    #[test]
    fn content_that_is_no_json_is_refused_before_the_file_is_touched() {
        /// JSON has only texts as keys.
        #[derive(Serialize, Deserialize)]
        struct Pairs {
            pairs: std::collections::BTreeMap<(u8, u8), u8>,
        }
        impl Document for Pairs {
            const SCHEMA: u32 = 1;
        }
        let (_temp, path) = file("old");
        let pairs = [((1, 2), 3)].into();

        let error = write(&path, &Pairs { pairs }).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(!error.message.contains("disk"), "{}", error.message);
        assert_eq!(fs::read_to_string(path).unwrap(), "old");
    }

    #[test]
    fn writers_at_the_same_time_do_not_mix() {
        let (_temp, path) = file("");

        std::thread::scope(|scope| {
            for writer in 0..8 {
                let path = &path;
                scope.spawn(move || {
                    for _ in 0..10 {
                        write(path, &settings(&writer.to_string().repeat(500))).unwrap();
                    }
                });
            }
        });

        let name = read::<Settings>(&path).unwrap().unwrap().name;
        assert_eq!(name, name[..1].repeat(500));
    }
}
