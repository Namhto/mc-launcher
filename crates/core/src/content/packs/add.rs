//! Files of the player that become packs of an instance. Each is looked at before anything is copied. The
//! copies are made aside and go into the folder when all of them are there.

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use specta::Type;
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

use super::{ENDING, PackFault, PackKind, about, has_shaders, name_of, open};
use crate::busy::Begun;
use crate::content::about::seen;
use crate::error::{Error, ErrorCode, Result};
use crate::instance;
use crate::net::sha512_of;
use crate::store::aside::{Aside, PACKS};
use crate::store::patiently;
use crate::text::{Text, fill, say};

/// How much is copied between two looks whether the player has stopped it.
const PIECE: usize = 1024 * 1024;

/// How many names stand in a sentence.
const NAMED: usize = 3;

/// What came of the files that a player has chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct AddedPacks {
    /// What became of the good ones. Nothing when there are none.
    pub begun: Option<Begun>,
    /// Those that are no packs. Nothing was done with them.
    pub refused: Vec<RefusedPack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RefusedPack {
    /// The name of its file, for the player to read.
    pub name: String,
    pub why: PackFault,
}

/// Tells the packs among these files from the rest. It reads what is needed for that, and blocks.
pub(crate) fn sort_out(files: Vec<PathBuf>, kind: PackKind) -> (Vec<PathBuf>, Vec<RefusedPack>) {
    let mut refused = Vec::new();
    let mut packs = files;
    packs.retain(|file| match check(file, kind) {
        Ok(()) => true,
        Err(why) => {
            let name = file.file_name().unwrap_or(file.as_os_str());
            let name = seen(&name.to_string_lossy());
            refused.push(RefusedPack { name, why });
            false
        }
    });
    (packs, refused)
}

/// Whether a file is a pack that can be added.
fn check(file: &Path, kind: PackKind) -> std::result::Result<(), PackFault> {
    if name_for(file).is_none() || file.is_dir() {
        return Err(PackFault::NoZip);
    }
    check_content(file, kind)
}

/// Whether what is in a file is a pack that can be added, whatever its name is.
fn check_content(file: &Path, kind: PackKind) -> std::result::Result<(), PackFault> {
    let archive = open(file)?;
    let is_unsafe = archive.file_names_raw().any(leads_out)
        || has_a_name_that_leads_out(file, &archive).map_err(|_| PackFault::Damaged)?;
    if is_unsafe {
        return Err(PackFault::Unsafe);
    }
    if kind == PackKind::Shader {
        return has_shaders(file);
    }
    match about(file) {
        // The game may read it all the same. The list says so.
        Err(PackFault::Unclear) => Ok(()),
        about => about.map(drop),
    }
}

/// Whether one of the names in an archive leads out, looking at each as it stands there. A file has one in the list
/// of the archive and one in front of its content, and can have a third one that takes the place of both. Two files
/// can also have the same name. The archive as it was opened knows one name for each file, and another program may
/// go by any of them. An archive can be made to be a burden, so no name is kept.
fn has_a_name_that_leads_out<R: Read + Seek>(
    file: &Path,
    archive: &ZipArchive<R>,
) -> io::Result<bool> {
    let mut file = BufReader::new(File::open(file)?);
    let mut left = file.get_ref().metadata()?.len();
    let mut starts = Vec::new();
    let mut rest = Vec::new();
    file.seek(SeekFrom::Start(archive.central_directory_start()))?;
    loop {
        let mut head = [0; 46];
        // The list ends with something else, which can be shorter.
        if file.read_exact(&mut head).is_err() || !head.starts_with(b"PK\x01\x02") {
            break;
        }
        let (name, extra) = (number_at(&head, 28), number_at(&head, 30));
        rest.resize(name + extra + number_at(&head, 32), 0);
        file.read_exact(&mut rest)?;
        if leads_out(&rest[..name]) {
            return Ok(true);
        }
        let start = start_of(&head, &rest[name..name + extra]).ok_or(io::ErrorKind::InvalidData)?;
        starts.push(archive.offset().saturating_add(start));
    }
    for start in starts {
        let mut head = [0; 30];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut head)?;
        rest.resize(number_at(&head, 26), 0);
        // Each file has its own, so all of them are not longer than the archive.
        let long = (head.len() + rest.len()) as u64;
        left = left.checked_sub(long).ok_or(io::ErrorKind::InvalidData)?;
        file.read_exact(&mut rest)?;
        if leads_out(&rest) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Where a file begins in its archive, by its entry in the list and what stands behind its name there.
fn start_of(head: &[u8; 46], mut extra: &[u8]) -> Option<u64> {
    const ELSEWHERE: [u8; 4] = [0xff; 4];
    if head[42..46] != ELSEWHERE {
        let start = head[42..46].try_into().ok()?;
        return Some(u32::from_le_bytes(start).into());
    }
    // An archive of more than 4 GB has the large numbers in a field of its own: the two sizes and the place, each
    // only when it is missing above.
    while extra.len() >= 4 {
        let field = extra.get(4..4 + number_at(extra, 2))?;
        if number_at(extra, 0) == 1 {
            let before = [20, 24].iter().filter(|&&at| head[at..at + 4] == ELSEWHERE);
            let at = before.count() * 8;
            return Some(u64::from_le_bytes(field.get(at..at + 8)?.try_into().ok()?));
        }
        extra = &extra[4 + field.len()..];
    }
    None
}

/// The number of two bytes that stands there.
fn number_at(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]).into()
}

/// The name that a file gets as a pack, whose ending the game wants in small letters.
fn name_for(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_str()?;
    let at = name.len().checked_sub(ENDING.len())?;
    let (name, ending) = (name.get(..at)?, name.get(at..)?);
    let is_zip = !name.is_empty() && ending.eq_ignore_ascii_case(ENDING);
    is_zip.then(|| format!("{name}{ENDING}"))
}

/// Whether a path in an archive leads out of the folder that it is unpacked in, on any system.
fn leads_out(path: &[u8]) -> bool {
    let mut parts = path.split(|byte| matches!(byte, b'/' | b'\\'));
    let is_absolute = path.starts_with(b"/") || path.starts_with(b"\\");
    let is_on_a_drive = matches!(path, [drive, b':', ..] if drive.is_ascii_alphabetic());
    is_absolute || is_on_a_drive || path.contains(&0) || parts.any(|part| part == b"..")
}

/// What came of packs that were copied into an instance.
#[derive(Debug)]
pub(crate) struct Copied {
    /// The names of the files that are new there.
    pub files: Vec<String>,
    pub said: Text,
}

/// Copies these packs into an instance, and says what came of it. `percent` hears how far it is. It blocks.
pub(crate) fn add(
    root: &Path,
    id: &str,
    kind: PackKind,
    packs: &[PathBuf],
    percent: impl Fn(u8),
    stop: &CancellationToken,
) -> Result<Copied> {
    // An instance that is gone does not come back.
    instance::game_of(root, id)?;
    let folder = instance::packs_of(root, id, kind)?;
    let aside = Aside::new(root, PACKS);
    fs::create_dir_all(aside.path()).map_err(|error| not_added(aside.path(), &error))?;
    let sizes = packs
        .iter()
        .map(|pack| pack.metadata().map_or(0, |about| about.len()));
    let total: u64 = sizes.sum();
    let mut done = 0;
    let mut copies = Vec::new();
    for (at, pack) in packs.iter().enumerate() {
        let copy = aside.path().join(at.to_string());
        copy_to(&copy, pack, stop, |more| {
            done += more;
            // The rest is for the end.
            percent((done * 99).checked_div(total).unwrap_or(99).min(99) as u8);
        })?;
        // The file can be another one by now, above all when the player tries again later.
        check_content(&copy, kind).map_err(|why| has_changed(pack, kind, why))?;
        copies.push((copy, name_for(pack).unwrap_or_default()));
    }
    fs::create_dir_all(&folder).map_err(|error| not_added(&folder, &error))?;
    let (mut added, mut there) = (Vec::new(), Vec::new());
    let (mut placed, mut files) = (Vec::new(), Vec::new());
    for (copy, name) in copies {
        let settled = settle(&copy, &folder, &name).inspect_err(|_| {
            // All of them or none, as the message says.
            for (path, copy) in &placed {
                let _ = patiently(|| fs::rename(path, copy));
            }
        });
        let (name, is_new) = settled?;
        if is_new {
            placed.push((folder.join(&name), copy));
            files.push(name.clone());
        }
        if is_new { &mut added } else { &mut there }.push(name_of(&name));
    }
    let (added, there) = (some_of(&added), some_of(&there));
    let said = match (added.as_str(), there.as_str()) {
        (added, "") => fill("packs.added", &[("names", added)]),
        ("", there) => fill("packs.there", &[("names", there)]),
        (added, there) => fill("packs.added-but", &[("names", added), ("others", there)]),
    };
    Ok(Copied { files, said })
}

/// "Fancy, Plain, Shiny and 4 more", as `src/parts/someOf.ts` has it. The list of the packs has them all.
fn some_of(names: &[String]) -> String {
    match names.len().checked_sub(NAMED) {
        None | Some(0 | 1) => names.join(", "),
        Some(more) => {
            let (names, more) = (names[..NAMED].join(", "), more.to_string());
            fill("packs.and-more", &[("names", &names), ("count", &more)]).to_string()
        }
    }
}

/// Copies a file piece by piece, and tells how many bytes each piece had.
fn copy_to(
    copy: &Path,
    pack: &Path,
    stop: &CancellationToken,
    mut more: impl FnMut(u64),
) -> Result<()> {
    let mut from = patiently(|| File::open(pack)).map_err(|error| not_added(pack, &error))?;
    let mut to = File::create(copy).map_err(|error| not_added(copy, &error))?;
    let mut piece = vec![0; PIECE];
    loop {
        if stop.is_cancelled() {
            return Err(Error::cancelled());
        }
        let read = from
            .read(&mut piece)
            .map_err(|error| not_added(pack, &error))?;
        if read == 0 {
            return Ok(());
        }
        to.write_all(&piece[..read])
            .map_err(|error| not_added(copy, &error))?;
        more(read as u64);
    }
}

/// Gives a copy its place, below the first name that is free. Nothing of the player is replaced. The answer is its
/// name and whether it is new: the same pack does not come twice.
pub(super) fn settle(copy: &Path, folder: &Path, name: &str) -> Result<(String, bool)> {
    // Two that come at the same time would find the same name free.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let stem = name.strip_suffix(ENDING).unwrap_or(name);
    let others = (1..).map(|number| format!("{stem} ({number}){ENDING}"));
    for name in std::iter::once(name.to_owned()).chain(others) {
        let path = folder.join(&name);
        if fs::symlink_metadata(&path).is_err() {
            patiently(|| fs::rename(copy, &path)).map_err(|error| not_added(&path, &error))?;
            return Ok((name, true));
        }
        if is_same(copy, &path).unwrap_or(false) {
            return Ok((name, false));
        }
    }
    unreachable!("there is a free name after every other one")
}

/// Whether two files have the same content.
pub(super) fn is_same(one: &Path, other: &Path) -> io::Result<bool> {
    let is_as_long = fs::metadata(one)?.len() == fs::metadata(other)?.len();
    Ok(is_as_long && sha512_of(one)? == sha512_of(other)?)
}

fn has_changed(pack: &Path, kind: PackKind, why: PackFault) -> Error {
    let name = pack.file_name().unwrap_or_default().to_string_lossy();
    let detail = format!("{}: {why:?}", pack.display());
    let name = seen(&name);
    let message = kind.pick(
        fill("packs.changed", &[("name", &name)]),
        fill("shaders.changed", &[("name", &name)]),
    );
    Error::new(ErrorCode::InvalidInput, message, detail)
}

pub(super) fn not_added(path: &Path, error: &io::Error) -> Error {
    let detail = format!("{}: {error}", path.display());
    Error::new(ErrorCode::Storage, say("packs.not-added"), detail)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use tempfile::TempDir;
    use zip::CompressionMethod;
    use zip::write::{FullFileOptions, SimpleFileOptions, ZipWriter};

    use super::super::tests::{a_pack, a_shader_pack, zip};
    use super::*;
    use crate::content::packs::PackKind::{Resource, Shader};

    /// A data folder with one instance, and the folder that the player has files in.
    struct Trial {
        root: TempDir,
        own: TempDir,
    }

    impl Trial {
        fn new() -> Self {
            let (root, own) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            fs::create_dir_all(root.path().join("instances/pvp")).unwrap();
            Self { root, own }
        }

        /// A file of the player.
        fn file(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.own.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            path
        }

        fn add(&self, packs: &[PathBuf]) -> Result<Text> {
            let stop = CancellationToken::new();
            add(self.root.path(), "pvp", Resource, packs, |_| {}, &stop).map(|copied| copied.said)
        }

        fn folder(&self) -> PathBuf {
            instance::packs_of(self.root.path(), "pvp", Resource).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(self.folder()).into_iter().flatten().flatten();
            let names = entries.map(|entry| entry.file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        }

        fn nothing_aside(&self) -> bool {
            let aside = fs::read_dir(self.root.path().join(PACKS));
            aside.map_or(true, |mut left| left.next().is_none())
        }
    }

    #[test]
    fn a_shader_pack_goes_into_its_own_folder_and_a_resource_pack_does_not() {
        let trial = Trial::new();
        let files = vec![
            trial.file("Mist.ZIP", &a_shader_pack("fog")),
            trial.file("Bricks.zip", &a_pack("Bricks", 15)),
            trial.file("up.zip", &zip(&[("shaders/../../evil.dll", b"")])),
            trial.file("text.zip", b"no archive"),
        ];

        let (packs, refused) = sort_out(files.clone(), Shader);

        assert_eq!(packs, files[..1]);
        let why: Vec<_> = refused.iter().map(|one| one.why).collect();
        let expected = [PackFault::NoPack, PackFault::Unsafe, PackFault::Damaged];
        assert_eq!(why, expected);
        let stop = CancellationToken::new();
        let copied = add(trial.root.path(), "pvp", Shader, &packs, |_| {}, &stop).unwrap();
        assert_eq!(
            (&*copied.said, copied.files),
            ("Added: Mist", vec!["Mist.zip".into()])
        );
        let there = trial
            .root
            .path()
            .join("instances/pvp/.minecraft/shaderpacks/Mist.zip");
        assert_eq!(fs::read(there).unwrap(), a_shader_pack("fog"));
        assert!(trial.names().is_empty());

        // The file can be another one by the time it is copied.
        fs::write(&packs[0], a_pack("Bricks", 15)).unwrap();
        let error = add(trial.root.path(), "pvp", Shader, &packs, |_| {}, &stop).unwrap_err();
        assert!(error.message.contains("no shader pack"), "{error}");
    }

    #[test]
    fn what_is_no_pack_is_refused_with_the_reason() {
        let trial = Trial::new();
        let about: (&str, &[u8]) = ("pack.mcmeta", b"{}");
        let with = |path: &str| zip(&[about, (path, b"")]);
        trial.file("Folder/pack.mcmeta", b"{}");
        let files = vec![
            trial.file("Good.zip", &a_pack("Good", 15)),
            trial.file("Large.ZIP", &a_pack("Good", 15)),
            // The game may read it.
            trial.file("Odd.zip", &zip(&[("pack.mcmeta", b"{ // a comment")])),
            // Such names stay where they belong.
            trial.file("Dots.zip", &with("assets/a..b/..c/a:b.png")),
            trial.file("a.rar", b"Rar!"),
            trial.file(".zip", &a_pack("No name", 15)),
            trial.own.path().join("Folder"),
            trial.own.path().join("gone.zip"),
            trial.file("text.zip", b"no archive"),
            trial.file("nested.zip", &zip(&[("Pack/pack.mcmeta", b"{}")])),
            trial.file("up.zip", &with("assets/../../../evil.dll")),
            trial.file("back.zip", &with(r"assets\..\..\evil.dll")),
            trial.file("root.zip", &with("/evil.dll")),
            trial.file("share.zip", &with(r"\\server\evil.dll")),
            trial.file("drive.zip", &with("C:/evil.dll")),
            trial.file("bare.zip", &with("c:evil.dll")),
        ];

        let (packs, refused) = sort_out(files.clone(), Resource);

        assert_eq!(packs, files[..4]);
        let refused: Vec<_> = refused
            .iter()
            .map(|one| (one.name.as_str(), one.why))
            .collect();
        assert_eq!(
            refused,
            [
                ("a.rar", PackFault::NoZip),
                (".zip", PackFault::NoZip),
                ("Folder", PackFault::NoZip),
                ("gone.zip", PackFault::Damaged),
                ("text.zip", PackFault::Damaged),
                ("nested.zip", PackFault::NoPack),
                ("up.zip", PackFault::Unsafe),
                ("back.zip", PackFault::Unsafe),
                ("root.zip", PackFault::Unsafe),
                ("share.zip", PackFault::Unsafe),
                ("drive.zip", PackFault::Unsafe),
                ("bare.zip", PackFault::Unsafe),
            ]
        );
    }

    #[test]
    fn packs_are_copied_and_the_files_of_the_player_stay() {
        let trial = Trial::new();
        let (good, large) = (a_pack("Good", 15), a_pack("Large", 15));
        let files = [
            trial.file("Good.zip", &good),
            trial.file("§6Large.ZIP", &large),
        ];

        let said = trial.add(&files).unwrap();

        assert_eq!(said, "Added: Good, Large");
        assert_eq!(trial.names(), ["Good.zip", "§6Large.zip"]);
        assert_eq!(fs::read(trial.folder().join("Good.zip")).unwrap(), good);
        assert!(files.iter().all(|file| file.is_file()));
        assert!(trial.nothing_aside());
    }

    #[test]
    fn a_sentence_names_a_few_packs_and_counts_the_rest() {
        let trial = Trial::new();
        let files: Vec<_> = ["A", "B", "C", "D", "E"]
            .map(|name| trial.file(&format!("{name}.zip"), &a_pack(name, 15)))
            .into();

        assert_eq!(trial.add(&files[..4]).unwrap(), "Added: A, B, C, D");
        let said = trial.add(&files).unwrap();
        assert_eq!(said, "Added: E. In this instance already: A, B, C, D");
        let said = trial.add(&files).unwrap();
        assert_eq!(said, "In this instance already: A, B, C and 2 more");
    }

    #[test]
    fn no_pack_is_replaced_and_the_same_one_does_not_come_twice() {
        let trial = Trial::new();
        let first = trial.file("Good.zip", &a_pack("First", 15));
        let second = trial.file("other/Good.zip", &a_pack("Second", 15));

        // Also when they come together.
        let said = trial.add(&[first.clone(), second.clone()]).unwrap();
        assert_eq!(said, "Added: Good, Good (1)");
        let there = trial.add(std::slice::from_ref(&second)).unwrap();
        assert_eq!(there, "In this instance already: Good (1)");
        // One that is dragged out of the folder of the instance itself.
        let own = trial.add(&[trial.folder().join("Good.zip")]).unwrap();
        assert_eq!(own, "In this instance already: Good");
        let new = trial.file("New.zip", &a_pack("New", 15));
        let both = trial.add(&[first, new]).unwrap();
        assert_eq!(both, "Added: New. In this instance already: Good");

        assert_eq!(trial.names(), ["Good (1).zip", "Good.zip", "New.zip"]);
        let read = |name: &str| fs::read(trial.folder().join(name)).unwrap();
        assert_eq!(read("Good.zip"), a_pack("First", 15));
        assert_eq!(read("Good (1).zip"), a_pack("Second", 15));
    }

    #[test]
    fn when_the_player_stops_it_or_a_file_is_gone_nothing_is_added() {
        let trial = Trial::new();
        let good = trial.file("Good.zip", &a_pack("Good", 15));
        let large = trial.file("Large.zip", &vec![7; 3 * PIECE]);
        let stop = CancellationToken::new();
        let heard = RefCell::new(Vec::new());
        let percent = |percent| {
            heard.borrow_mut().push(percent);
            // The first pack is there, and a part of the second one.
            if heard.borrow().len() == 2 {
                stop.cancel();
            }
        };

        let files = [good.clone(), large];
        let error = add(trial.root.path(), "pvp", Resource, &files, percent, &stop).unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
        assert_eq!(*heard.borrow(), [0, 33]);

        let gone = trial.own.path().join("gone.zip");
        let error = trial.add(&[good, gone]).unwrap_err();
        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(trial.names(), [] as [&str; 0]);
        assert!(trial.nothing_aside());
    }

    /// The archive with another name in place of `from`, which is as long, where it stands for the time `at`.
    fn renamed(archive: &[u8], from: &str, to: &str, at: usize) -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let mut found = (0..archive.len()).filter(|&at| archive[at..].starts_with(from.as_bytes()));
        let at = found.nth(at).unwrap();
        let mut archive = archive.to_vec();
        archive[at..at + to.len()].copy_from_slice(to.as_bytes());
        archive
    }

    #[test]
    fn a_path_that_leads_out_is_found_wherever_the_archive_has_it() {
        let trial = Trial::new();
        let good = zip(&[("pack.mcmeta", b"{}"), ("assets/evil.dll", b"")]);
        let (inside, out) = ("assets/evil.dll", "../../.evil.dll");
        let twice = zip(&[
            ("pack.mcmeta", b"{}"),
            ("assets/a.png", b""),
            ("assets/b.png", b""),
        ]);
        let twice = renamed(&twice, "assets/b.png", "assets/a.png", 1);
        // The archive can stand behind something else.
        let behind = |archive: &[u8]| [b"something else", archive].concat();

        let of = |archive: &[u8]| check(&trial.file("Good.zip", archive), Resource);
        assert_eq!(of(&good), Ok(()));
        assert_eq!(of(&behind(&good)), Ok(()));
        // In front of the content, then in the list.
        for at in [0, 1] {
            let bad = renamed(&good, inside, out, at);
            assert_eq!(of(&bad), Err(PackFault::Unsafe), "{at}");
            assert_eq!(of(&behind(&bad)), Err(PackFault::Unsafe), "{at}");
        }
        // Two files have the same name in the list, and one of them has another one in front of it.
        let bad = renamed(&twice, "assets/b.png", "../../b.png0", 0);
        assert_eq!(of(&bad), Err(PackFault::Unsafe));
    }

    #[test]
    fn a_name_that_takes_the_place_of_another_hides_nothing() {
        let trial = Trial::new();
        let mut archive = ZipWriter::new(io::Cursor::new(Vec::new()));
        archive
            .start_file("pack.mcmeta", SimpleFileOptions::default())
            .unwrap();
        archive.write_all(b"{}").unwrap();
        // The field of Info-ZIP for a name in Unicode: a version, a sum of the other name, and the name.
        let other = "../../evil.dll";
        let sum = crc_of(other.as_bytes()).to_le_bytes();
        let field = [&[1], &sum[..], b"assets/a.png"].concat();
        let mut options = FullFileOptions::default();
        options.add_extra_field(0x7075, field, false).unwrap();
        let started = archive.start_file(other, options);
        started.unwrap();
        let archive = archive.finish().unwrap().into_inner();
        // In the second one the name leads out in the list alone.
        let in_the_list = renamed(&archive, other, "assets/oth.dll", 0);
        for archive in [archive, in_the_list] {
            let file = trial.file("Good.zip", &archive);
            let opened = open(&file).unwrap();
            let mut names = opened.file_names_raw();
            assert!(names.any(|name| name == b"assets/a.png"));

            assert_eq!(check(&file, Resource), Err(PackFault::Unsafe));
        }
    }

    /// Where these bytes stand last.
    fn last(archive: &[u8], bytes: &[u8]) -> usize {
        let mut places = (0..archive.len()).rev();
        places.find(|&at| archive[at..].starts_with(bytes)).unwrap()
    }

    /// Adds to a number of two bytes.
    fn add_to(archive: &mut [u8], at: usize, more: usize) {
        let sum = u16::try_from(number_at(archive, at) + more).unwrap();
        archive[at..at + 2].copy_from_slice(&sum.to_le_bytes());
    }

    const LISTED: &[u8] = b"PK\x01\x02";
    const END: &[u8] = b"PK\x05\x06";

    #[test]
    fn an_archive_with_large_numbers_is_looked_at_in_the_right_place() {
        let trial = Trial::new();
        let good = zip(&[("pack.mcmeta", b"{}"), ("assets/evil.dll", b"content")]);
        // As in an archive of more than 4 GB, with one of the sizes and without.
        let large = |has_size: bool| {
            let mut large = good.clone();
            let at = last(&large, LISTED);
            let start = u32::from_le_bytes(large[at + 42..at + 46].try_into().unwrap());
            large[at + 42..at + 46].fill(0xff);
            let mut field = Vec::new();
            if has_size {
                let size = u32::from_le_bytes(large[at + 24..at + 28].try_into().unwrap());
                large[at + 24..at + 28].fill(0xff);
                field.extend(u64::from(size).to_le_bytes());
            }
            field.extend(u64::from(start).to_le_bytes());
            // Another field stands before it.
            let mut fields = vec![
                0x99,
                0x99,
                1,
                0,
                7,
                1,
                0,
                u8::try_from(field.len()).unwrap(),
                0,
            ];
            fields.extend(field);
            add_to(&mut large, at + 30, fields.len());
            let end = last(&large, END);
            add_to(&mut large, end + 12, fields.len());
            let behind_the_name = at + 46 + number_at(&large, at + 28);
            large.splice(behind_the_name..behind_the_name, fields);
            large
        };

        for has_size in [false, true] {
            let large = large(has_size);
            assert_eq!(check(&trial.file("Large.zip", &large), Resource), Ok(()));
            let bad = renamed(&large, "assets/evil.dll", "../../.evil.dll", 0);
            let bad = trial.file("Large.zip", &bad);
            assert_eq!(check(&bad, Resource), Err(PackFault::Unsafe));
        }
    }

    #[test]
    fn an_archive_that_says_the_same_long_name_again_and_again_is_refused() {
        let trial = Trial::new();
        let mut archive = ZipWriter::new(io::Cursor::new(Vec::new()));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        archive.start_file("pack.mcmeta", stored).unwrap();
        archive.write_all(b"{}").unwrap();
        archive.start_file("a.png", stored).unwrap();
        archive.write_all(&[b'a'; 70_000]).unwrap();
        let mut archive = archive.finish().unwrap().into_inner();
        // The name in front of the content goes on into the content.
        let name = (0..archive.len()).find(|&at| archive[at..].starts_with(b"a.png"));
        let at = name.unwrap() - 4;
        archive[at..at + 2].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(check(&trial.file("One.zip", &archive), Resource), Ok(()));

        let (entry, end) = (last(&archive, LISTED), last(&archive, END));
        let again = archive[entry..end].repeat(100);
        for (at, more) in [(8, 100), (10, 100), (12, again.len())] {
            add_to(&mut archive, end + at, more);
        }
        archive.splice(end..end, again);
        let file = trial.file("Many.zip", &archive);
        assert!(open(&file).is_ok());

        assert_eq!(check(&file, Resource), Err(PackFault::Damaged));
    }

    /// The sum that archives have of their content.
    fn crc_of(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
            })
        })
    }

    #[test]
    fn a_file_that_changed_after_it_was_chosen_is_not_added() {
        let trial = Trial::new();
        let good = trial.file("Good.zip", &a_pack("Good", 15));
        let other = trial.file("Other.zip", &a_pack("Other", 15));
        let files = vec![good, other];
        assert_eq!(sort_out(files.clone(), Resource), (files.clone(), vec![]));

        trial.file(
            "Other.zip",
            &zip(&[("pack.mcmeta", b"{}"), ("../../evil.dll", b"")]),
        );
        let error = trial.add(&files).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.message,
            "Nothing was added. Other.zip has changed since you chose it, and it is no resource pack that can be added."
        );
        assert_eq!(trial.names(), [] as [&str; 0]);
        assert!(trial.nothing_aside());
    }

    #[test]
    fn when_one_of_them_finds_no_place_none_is_added() {
        let trial = Trial::new();
        // The next free name after this one is too long for a file.
        let long = format!("{}.zip", "a".repeat(251));
        trial
            .add(&[trial.file(&long, &a_pack("First", 15))])
            .unwrap();
        let good = trial.file("Good.zip", &a_pack("Good", 15));
        let second = trial.file(&long, &a_pack("Second", 15));

        let error = trial.add(&[good, second]).unwrap_err();

        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(trial.names(), [long]);
        assert!(trial.nothing_aside());
    }

    #[test]
    fn an_instance_that_is_gone_does_not_come_back() {
        let trial = Trial::new();
        let good = trial.file("Good.zip", &a_pack("Good", 15));
        let stop = CancellationToken::new();

        let error = add(trial.root.path(), "gone", Resource, &[good], |_| {}, &stop).unwrap_err();

        assert_eq!(error.message, "This instance is not there any more.");
        assert!(!trial.root.path().join("instances/gone").exists());
    }
}
