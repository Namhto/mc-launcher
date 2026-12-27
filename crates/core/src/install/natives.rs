//! The native code of versions before 1.19. The game looks for it as files in one folder, and it comes as
//! archives, so it is unpacked for each launch, into a folder that belongs to this launch alone. Later
//! versions unpack their native code by themselves, into the same kind of folder.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use super::{expected, fits, library_of};
use crate::error::{Error, ErrorCode, Result};
use crate::meta::description::{cut, is_path};
use crate::meta::{Native, Resolved, unreadable};
use crate::store::patiently;
use crate::text::say;

/// Where the folders of the launches are, inside the data folder. They can be deleted once their game
/// has ended.
const FOLDER: &str = "cache/natives";

/// What an archive says about itself. No game looks for it, and not every description leaves it out.
const ABOUT_THE_ARCHIVE: &str = "META-INF/";

/// The most bytes that the native code of one version may unpack to. The most that Mojang has
/// is that of 1.7.10, with about 27 MB.
const LARGEST: u64 = 256 * 1024 * 1024;

/// Makes a new folder for one launch and unpacks the native code of the version into it. The archives
/// have to be in the store. After an error nothing is left of the folder. It blocks.
pub(crate) fn unpack(resolved: &Resolved, root: &Path) -> Result<PathBuf> {
    let folder = root
        .join(FOLDER)
        .join(format!("{:016x}", fastrand::u64(..)));
    let unpacked = fs::create_dir_all(&folder)
        .map_err(|error| not_unpacked(&folder, error))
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

/// Unpacks one archive, after a look whether it is still the one that the description names: what is in
/// it runs as a part of the game. `room` is how many bytes may still come.
fn one(id: &str, native: &Native, root: &Path, folder: &Path, room: &mut u64) -> Result<()> {
    let archive = library_of(root, &native.path);
    let faulty = |fault: String| unreadable(id, format!("{}: {fault}", native.path));
    let damaged = |why: String| {
        let detail = format!("{}: {why}", archive.display());
        Error::new(ErrorCode::DamagedFile, say("install.damaged"), detail)
    };
    if !fits(&expected(id, &native.file)?, &archive)? {
        return Err(damaged("it is not the file of the description".to_owned()));
    }
    let file = patiently(|| File::open(&archive)).map_err(|error| damaged(error.to_string()))?;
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
        .map_err(|error| not_unpacked(file, error))
}

fn not_unpacked(path: &Path, error: std::io::Error) -> Error {
    Error::new(
        ErrorCode::Storage,
        say("install.not-unpacked"),
        format!("{}: {error}", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use sha1::{Digest, Sha1};
    use tempfile::TempDir;
    use zip::CompressionMethod;
    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;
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

    /// The folders of the launches that are there.
    fn launches(root: &Path) -> usize {
        fs::read_dir(root.join(FOLDER)).map_or(0, Iterator::count)
    }

    fn refused(archives: &[&[u8]]) -> Error {
        let (root, resolved) = version(archives, &[]);
        let error = unpack(&resolved, root.path()).unwrap_err();
        assert_eq!(launches(root.path()), 0, "nothing is left");
        // Nothing got out of its folder either.
        assert_eq!(files(&root.path().join("cache")), [] as [&str; 0]);
        error
    }

    #[test]
    fn native_code_is_unpacked_into_a_folder_of_the_launch() {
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

        let one = unpack(&resolved, root.path()).unwrap();
        let other = unpack(&resolved, root.path()).unwrap();

        assert_ne!(one, other);
        for folder in [one, other] {
            assert_eq!(folder.parent().unwrap(), root.path().join(FOLDER));
            assert_eq!(
                files(&folder),
                ["OpenAL.dll", "lwjgl.dll", "windows/x64/glfw.dll"]
            );
            assert_eq!(fs::read(folder.join("lwjgl.dll")).unwrap(), b"native code");
            assert_eq!(fs::read(folder.join("OpenAL.dll")).unwrap(), b"sound");
        }
    }

    #[test]
    fn a_version_without_native_code_gets_an_empty_folder() {
        let (root, resolved) = version(&[], &[]);

        let folder = unpack(&resolved, root.path()).unwrap();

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
            let error = unpack(&resolved, root.path()).unwrap_err();
            assert_eq!(error.code, ErrorCode::DamagedFile);
            assert_eq!(
                error.message,
                "A part of the game on this computer is damaged. Start the game again, and \
                 MC Launcher downloads that part anew."
            );
            assert!(error.detail.contains("native-0.jar"), "{error}");
            assert_eq!(launches(root.path()), 0);
        };

        fs::write(&file, &other).unwrap();
        refused();
        fs::remove_file(&file).unwrap();
        refused();
        fs::write(&file, &named).unwrap();
        assert!(unpack(&resolved, root.path()).is_ok());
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
        fs::write(
            root.path().join("cache"),
            "a file in the place of the folder",
        )
        .unwrap();

        let error = unpack(&resolved, root.path()).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(
            error.message,
            "MC Launcher could not unpack a part of the game. Check that the disk is not full."
        );
    }
}
