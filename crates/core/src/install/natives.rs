//! The native code of versions before 1.19. The game looks for it as files in one folder, and it comes as
//! archives, so it is unpacked for each launch, into the folder of the instance. Later versions unpack their
//! native code by themselves, into the same folder.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use super::{damaged, expected, fits, library_of, not_unpacked};
use crate::error::Result;
use crate::meta::description::{cut, is_path};
use crate::meta::{Native, Resolved, unreadable};
use crate::store::patiently;

/// Where the native code is, inside the folder of an instance. It can be deleted while its game does not
/// run.
pub(crate) const FOLDER: &str = "natives";

/// What an archive says about itself. No game looks for it, and not every description leaves it out.
const ABOUT_THE_ARCHIVE: &str = "META-INF/";

/// The most bytes that the native code of one version may unpack to. The most among the versions tried
/// is about 25 MB, in 1.8.9 and 1.7.10.
const LARGEST: u64 = 256 * 1024 * 1024;

/// Unpacks the native code of the version into the folder that the instance has for it. What an earlier
/// launch left there goes first, so an update of the game or a half finished launch leaves nothing behind.
/// The archives have to be in the store. After an error the folder is deleted, as far as that is possible.
/// The game of the instance must not run: what it has open stays, but other files of it would go. It blocks.
pub(crate) fn unpack(resolved: &Resolved, root: &Path, instance: &Path) -> Result<PathBuf> {
    let folder = instance.join(FOLDER);
    let unpacked = emptied(&folder)
        .map_err(|error| not_unpacked(&folder, &error))
        .and_then(|()| {
            let mut room = LARGEST;
            let mut natives = resolved.natives.iter();
            natives.try_for_each(|native| one(&resolved.id, native, root, &folder, &mut room))
        });
    if let Err(error) = unpacked {
        let _ = patiently(|| fs::remove_dir_all(&folder));
        return Err(error);
    }
    Ok(folder)
}

/// Makes a folder that has nothing in it.
fn emptied(folder: &Path) -> io::Result<()> {
    match patiently(|| fs::remove_dir_all(folder)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    // Only the folder itself: without its instance there is nothing to launch.
    patiently(|| fs::create_dir(folder))
}

/// Unpacks one archive, after a look whether it is still the one that the description names: what is in
/// it runs as a part of the game. `room` is how many bytes may still come.
fn one(id: &str, native: &Native, root: &Path, folder: &Path, room: &mut u64) -> Result<()> {
    let archive = library_of(root, &native.path);
    let faulty = |fault: String| unreadable(id, format!("{}: {fault}", native.path));
    if !fits(&expected(id, &native.file)?, &archive)? {
        return Err(damaged(&archive, "it is not the file of the description"));
    }
    let file = patiently(|| File::open(&archive))
        .map_err(|error| damaged(&archive, &error.to_string()))?;
    let mut entries = ZipArchive::new(file).map_err(|error| faulty(error.to_string()))?;
    for at in 0..entries.len() {
        let mut entry = entries
            .by_index(at)
            .map_err(|error| faulty(error.to_string()))?;
        let name = entry.name().map_err(|error| faulty(error.to_string()))?;
        let name = name.into_owned();
        let mut left_out = native.exclude.iter().map(String::as_str);
        if name.starts_with(ABOUT_THE_ARCHIVE)
            || left_out.any(|beginning| name.starts_with(beginning))
            || entry.is_dir()
        {
            continue;
        }
        // The name comes from the archive, and must not lead out of the folder.
        if !is_path(&name) {
            return Err(faulty(format!(
                "{:?} is no path below a folder",
                cut(&name)
            )));
        }
        let mut content = Vec::new();
        let read = (&mut entry).take(*room + 1).read_to_end(&mut content);
        read.map_err(|error| faulty(format!("{name}: {error}")))?;
        *room = room
            .checked_sub(content.len() as u64)
            .ok_or_else(|| faulty(format!("it unpacks to more than {LARGEST} bytes")))?;
        write(&folder.join(&name), &content)?;
    }
    Ok(())
}

fn write(file: &Path, content: &[u8]) -> Result<()> {
    let parent = file.parent().expect("the file is below a folder");
    fs::create_dir_all(parent)
        .and_then(|()| patiently(|| fs::write(file, content)))
        .map_err(|error| not_unpacked(file, &error))
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use sha1::{Digest, Sha1};
    use tempfile::TempDir;
    use zip::CompressionMethod;
    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;
    use crate::error::{Error, ErrorCode};
    use crate::meta::Remote;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        // The archives of Mojang have both kinds.
        let kinds = [CompressionMethod::Deflated, CompressionMethod::Stored];
        for ((name, content), kind) in entries.iter().zip(kinds.into_iter().cycle()) {
            let options = SimpleFileOptions::default().compression_method(kind);
            if name.ends_with('/') {
                archive.add_directory(*name, options).unwrap();
            } else {
                archive.start_file(*name, options).unwrap();
                archive.write_all(content).unwrap();
            }
        }
        archive.finish().unwrap().into_inner()
    }

    /// The folder of the instance that is launched.
    fn instance(root: &Path) -> PathBuf {
        root.join("instances").join("survival")
    }

    fn unpacked(resolved: &Resolved, root: &TempDir) -> Result<PathBuf> {
        fs::create_dir_all(instance(root.path())).unwrap();
        unpack(resolved, root.path(), &instance(root.path()))
    }

    /// A version with this native code in the store of a new data folder.
    fn version(archives: &[&[u8]], exclude: &[&str]) -> (TempDir, Resolved) {
        let root = tempfile::tempdir().unwrap();
        let mut natives = Vec::new();
        for (at, content) in archives.iter().enumerate() {
            let path = format!("org/lwjgl/native-{at}.jar");
            let file = library_of(root.path(), &path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
            let sha1 = Sha1::digest(content);
            natives.push(Native {
                name: format!("org.lwjgl:native:{at}"),
                path,
                file: Remote {
                    url: String::new(),
                    sha1: Some(sha1.iter().map(|byte| format!("{byte:02x}")).collect()),
                    size: Some(content.len() as u64),
                },
                exclude: exclude.iter().map(|&beginning| beginning.into()).collect(),
            });
        }
        (root, with(natives))
    }

    fn with(natives: Vec<Native>) -> Resolved {
        let file = include_bytes!("../../tests/fixtures/mojang/versions/1.16.5.json");
        let hosts = crate::meta::Services::default().hosts;
        let (description, _) = crate::meta::description::read(file, &hosts).unwrap();
        let computer = crate::meta::Computer::this();
        Resolved {
            natives,
            ..description.resolve(&computer, &[]).unwrap()
        }
    }

    fn files(folder: &Path) -> Vec<String> {
        let found = super::super::tests::files_below(folder);
        found.into_keys().collect()
    }

    /// Whether nothing is in the folder of the instance.
    fn nothing_is_left(root: &Path) -> bool {
        fs::read_dir(instance(root)).unwrap().count() == 0
    }

    fn refused(archives: &[&[u8]]) -> Error {
        let (root, resolved) = version(archives, &[]);
        let error = unpacked(&resolved, &root).unwrap_err();
        assert!(nothing_is_left(root.path()));
        // Nothing got out of its folder either.
        assert_eq!(files(&root.path().join("instances")), [] as [&str; 0]);
        error
    }

    #[test]
    fn native_code_is_unpacked_into_the_folder_of_the_instance() {
        let lwjgl = archive(&[
            ("META-INF/", b""),
            ("META-INF/MANIFEST.MF", b"about the archive"),
            ("lwjgl.dll", b"native code"),
            ("lwjgl.dll.sha1", b"its hash"),
            ("windows/x64/", b""),
            ("windows/x64/glfw.dll", b"more of it"),
        ]);
        let openal = archive(&[("OpenAL.dll", b"sound")]);
        let (root, resolved) = version(&[&lwjgl, &openal], &["lwjgl.dll."]);

        for _ in 0..2 {
            let folder = unpacked(&resolved, &root).unwrap();

            assert_eq!(folder, instance(root.path()).join("natives"));
            assert_eq!(
                files(&folder),
                ["OpenAL.dll", "lwjgl.dll", "windows/x64/glfw.dll"]
            );
            assert_eq!(fs::read(folder.join("lwjgl.dll")).unwrap(), b"native code");
            assert_eq!(fs::read(folder.join("OpenAL.dll")).unwrap(), b"sound");
            // The next launch, maybe of another version, does not find what this one leaves.
            fs::write(folder.join("lwjgl.dll"), b"older").unwrap();
            fs::write(folder.join("jna-1.dll"), b"unpacked by the game").unwrap();
        }
    }

    /// A folder in which nothing can be changed, as while its game runs.
    #[cfg(windows)]
    #[test]
    fn what_a_running_game_has_open_stays_and_is_said() {
        use std::os::windows::fs::OpenOptionsExt;

        let (root, resolved) = version(&[&archive(&[("lwjgl.dll", b"native code")])], &[]);
        let library = unpacked(&resolved, &root).unwrap().join("lwjgl.dll");
        let running = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&library);

        let error = unpacked(&resolved, &root).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(fs::read(&library).unwrap(), b"native code");
        drop(running);
        assert!(unpacked(&resolved, &root).is_ok());
    }

    #[test]
    fn without_its_instance_nothing_is_unpacked() {
        let (root, resolved) = version(&[], &[]);

        let error = unpack(&resolved, root.path(), &instance(root.path())).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert!(!root.path().join("instances").exists());
    }

    #[test]
    fn a_version_without_native_code_gets_an_empty_folder() {
        let (root, resolved) = version(&[], &[]);

        let folder = unpacked(&resolved, &root).unwrap();

        assert!(folder.is_dir());
        assert_eq!(files(&folder), [] as [&str; 0]);
    }

    #[test]
    fn a_name_that_leads_out_of_the_folder_is_refused() {
        for name in [
            "../evil.dll",
            "a/../../evil.dll",
            "/evil.dll",
            "C:/evil.dll",
            "C:evil.dll",
            "..\\evil.dll",
            "a.dll:stream",
            "nul.dll",
        ] {
            let evil = archive(&[("good.dll", b"good"), (name, b"evil")]);

            let error = refused(&[&evil]);

            assert_eq!(error.code, ErrorCode::WrongContent, "{name}");
            assert!(
                error.detail.contains("is no path below a folder"),
                "{name}: {error}"
            );
        }
    }

    #[test]
    fn what_is_no_archive_or_a_broken_one_is_refused() {
        let good = archive(&[("lwjgl.dll", &[7; 5000]), ("glfw.dll", b"stored as it is")]);
        let mut changed = good.clone();
        let at = changed.windows(6).position(|part| part == b"stored");
        changed[at.unwrap()] = b'S';

        for damaged in [&b"no archive"[..], &good[..good.len() - 30], &changed] {
            let error = refused(&[&good, damaged]);

            assert_eq!(error.code, ErrorCode::WrongContent, "{error}");
            assert!(error.detail.contains("org/lwjgl/native-1.jar"), "{error}");
        }
    }

    #[test]
    fn an_archive_that_is_gone_or_another_one_is_not_unpacked() {
        let (named, other) = (archive(&[("a.dll", b"a")]), archive(&[("a.dll", b"b")]));
        let (root, resolved) = version(&[&named], &[]);
        let file = library_of(root.path(), "org/lwjgl/native-0.jar");
        let refused = || {
            let error = unpacked(&resolved, &root).unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile);
            assert_eq!(
                error.message,
                "A part of the game on this computer is damaged. Start the game again, and \
                 MC Launcher downloads that part anew."
            );
            assert!(error.detail.contains("native-0.jar"), "{error}");
            assert!(nothing_is_left(root.path()));
        };

        fs::write(&file, &other).unwrap();
        refused();
        fs::remove_file(&file).unwrap();
        refused();
        fs::write(&file, &named).unwrap();
        assert!(unpacked(&resolved, &root).is_ok());
    }

    #[test]
    fn a_long_name_is_cut_for_the_log() {
        let name = format!("../{}", "a".repeat(5000));

        let error = refused(&[&archive(&[(&name, b"evil")])]);

        assert!(error.detail.len() < 500, "{} bytes", error.detail.len());
    }

    #[test]
    fn native_code_has_a_largest_size_over_all_archives() {
        let half = archive(&[("a.dll", &[0; 600])]);
        let (root, resolved) = version(&[&half, &half], &[]);
        let folder = root.path().join("folder");
        let unpack = |room: u64| {
            let mut room = room;
            let mut natives = resolved.natives.iter();
            natives.try_for_each(|native| one("1.16.5", native, root.path(), &folder, &mut room))
        };

        assert_eq!(unpack(1200), Ok(()));
        let error = unpack(1199).unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent);
        assert!(error.detail.contains("unpacks to more than"), "{error}");
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_a_problem_of_the_disk() {
        let (root, resolved) = version(&[], &[]);
        fs::create_dir_all(instance(root.path())).unwrap();
        let place = instance(root.path()).join(FOLDER);
        fs::write(place, "a file in the place of the folder").unwrap();

        let error = unpacked(&resolved, &root).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(
            error.message,
            "MC Launcher could not unpack a part of the game. Check that the disk is not full."
        );
    }
}
