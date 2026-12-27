//! What a check of the game files says at its end: which files were not there or not as they should be,
//! and were fetched anew.

use std::path::{Path, PathBuf};

use super::{LIBRARIES, assets, java};
use crate::meta::description::kept;
use crate::text::{Text, fill, say};

type Words = fn(&str) -> Text;

/// The parts of a game: the folder of each in the store, and its words for the player.
const PARTS: [(&str, Words); 4] = [
    (kept::FOLDER, |count| {
        fill("verify.game", &[("count", count)])
    }),
    (LIBRARIES, |count| {
        fill("verify.libraries", &[("count", count)])
    }),
    (assets::FOLDER, |count| {
        fill("verify.assets", &[("count", count)])
    }),
    (java::FOLDER, |count| {
        fill("verify.java", &[("count", count)])
    }),
];

/// How many files go into the line of the log.
const MOST_NAMED: usize = 10;

/// For the player: how many files of each part were fetched. No file is named, because its name means
/// nothing to a player.
pub fn report(fetched: &[PathBuf], root: &Path) -> Text {
    if fetched.is_empty() {
        return say("verify.fine");
    }
    let parts = PARTS.iter().filter_map(|(folder, words)| {
        let folder = root.join(folder);
        let count = fetched.iter().filter(|file| file.starts_with(&folder));
        match count.count() {
            0 => None,
            count => Some(words(&count.to_string()).to_string()),
        }
    });
    let parts: Vec<String> = parts.collect();
    fill("verify.repaired", &[("parts", &parts.join(", "))])
}

/// For the log: the files themselves.
pub fn names(fetched: &[PathBuf], root: &Path) -> String {
    let names = fetched.iter().take(MOST_NAMED).map(|file| {
        let below = file.strip_prefix(root).unwrap_or(file);
        below.display().to_string()
    });
    let named = names.collect::<Vec<_>>().join(", ");
    match fetched.len().saturating_sub(MOST_NAMED) {
        0 => named,
        more => format!("{named} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mc_launcher_test_server::Answer;

    use super::super::tests::{
        ASM, ASM_PATH, Bench, CLIENT, NAME, OLD_BUILD, OLD_JAVA, SOUND, failure, files_below,
        java_files, object,
    };
    use super::*;
    use crate::error::ErrorCode;
    use crate::task::{Task, TaskState};

    const ALL_FINE: &str = "Every file is as it should be";

    impl Bench {
        fn installed() -> Self {
            let bench = Self::with_a_version();
            assert_eq!(bench.install("1.18.2").state, TaskState::Finished);
            bench
        }

        fn verify(&self) -> Task {
            let id = self.core.verify_files("1.18.2", NAME).unwrap();
            self.ended(id)
        }

        /// What the server is asked for while the files are checked.
        fn asked_by(&self, check: impl FnOnce()) -> Vec<String> {
            let before = self.server.requests().len();
            check();
            let since = self.server.requests().split_off(before).into_iter();
            let mut paths: Vec<String> = since.map(|request| request.path).collect();
            paths.sort();
            paths
        }
    }

    #[test]
    fn whole_files_are_left_alone_and_nobody_is_asked() {
        let bench = Bench::installed();
        let before = files_below(&bench.in_the_store(""));

        let asked = bench.asked_by(|| {
            let done = bench.verify();
            assert_eq!(done.state, TaskState::Finished);
            assert_eq!(done.title, "Snapshot testing: checking the game files");
            assert_eq!(done.stage, ALL_FINE);
            assert_eq!(done.total_bytes, None);
        });

        assert_eq!(asked, [""; 0]);
        assert_eq!(files_below(&bench.in_the_store("")), before);
    }

    #[test]
    fn only_what_is_missing_or_wrong_is_fetched_and_reported() {
        let bench = Bench::installed();
        let before = files_below(&bench.in_the_store(""));
        let picture = &java_files(OLD_BUILD)[1].0;
        fs::remove_file(bench.in_the_store("versions/1.18.2/1.18.2.jar")).unwrap();
        // As long as the right one, so that only the hash tells.
        fs::write(bench.in_the_store("libraries").join(ASM_PATH), b"A library").unwrap();
        let sound = bench.in_the_store("assets/objects").join(object(SOUND));
        fs::write(sound, b"").unwrap();
        fs::remove_file(bench.java_home(OLD_JAVA, OLD_BUILD).join(picture)).unwrap();
        bench.log();

        let asked = bench.asked_by(|| {
            let done = bench.verify();
            assert_eq!(done.state, TaskState::Finished);
            assert_eq!(
                done.stage,
                "Downloaded again: game files (1), libraries (1), sounds and images (1), Java files (1)"
            );
        });

        let asset = format!("/assets/{}", object(SOUND));
        let picture = format!("/java/{OLD_BUILD}/{}", picture.replace('@', ""));
        let library = format!("/libraries/{ASM_PATH}");
        assert_eq!(asked, [asset, "/client.jar".to_owned(), picture, library]);
        assert_eq!(files_below(&bench.in_the_store("")), before);
        let log = bench.log();
        let line = log.iter().find(|line| line.contains("fetched again"));
        let line = line.unwrap_or_else(|| panic!("{log:?}"));
        assert!(line.contains("asm-9.6.jar"), "{line}");
        // Everything is right now.
        assert_eq!(bench.verify().stage, ALL_FINE);
    }

    #[test]
    fn damaged_lists_are_fetched_and_reported_as_well() {
        let bench = Bench::installed();
        let before = files_below(&bench.in_the_store(""));
        let list_of_java = bench.java_home(OLD_JAVA, &format!("{OLD_BUILD}.json"));
        for list in [
            bench.in_the_store("versions/1.18.2/1.18.2.json"),
            bench.in_the_store("assets/indexes/5.json"),
            list_of_java,
        ] {
            fs::write(list, b"{").unwrap();
        }

        let done = bench.verify();

        assert_eq!(
            done.stage,
            "Downloaded again: game files (1), sounds and images (1), Java files (1)"
        );
        assert_eq!(files_below(&bench.in_the_store("")), before);
    }

    #[test]
    fn the_java_that_is_in_use_is_checked_and_no_newer_one_is_fetched() {
        let bench = Bench::installed();
        bench.mojang_has_java(&[(OLD_JAVA, "8u999-new")]);
        fs::remove_file(bench.folder.path().join("data/cache/java-runtimes.json")).unwrap();

        let asked = bench.asked_by(|| assert_eq!(bench.verify().stage, ALL_FINE));

        assert_eq!(asked, [""; 0]);
        assert!(!bench.java_home(OLD_JAVA, "8u999-new").exists());
    }

    #[test]
    fn a_version_that_is_not_there_is_fetched_as_a_whole() {
        let bench = Bench::with_a_version();

        let done = bench.verify();

        assert_eq!(done.state, TaskState::Finished);
        assert_eq!(
            done.stage,
            "Downloaded again: game files (2), libraries (3), sounds and images (3), Java files (3)"
        );
        assert_eq!(bench.verify().stage, ALL_FINE);
    }

    #[test]
    fn what_cannot_be_fetched_is_no_repair() {
        let bench = Bench::installed();
        let game = bench.in_the_store("versions/1.18.2/1.18.2.jar");
        fs::write(&game, b"damaged").unwrap();
        bench.server.serve("/client.jar", [Answer::status(404)]);

        let failed = bench.verify();

        assert_eq!(failure(&failed).code, ErrorCode::Unavailable);
        assert_eq!(fs::read(game).unwrap(), b"damaged");
    }

    #[test]
    fn damaged_files_that_are_marked_as_read_only_are_replaced() {
        let bench = Bench::installed();
        let game = bench.in_the_store("versions/1.18.2/1.18.2.jar");
        let description = bench.in_the_store("versions/1.18.2/1.18.2.json");
        let whole = fs::read(&description).unwrap();
        for file in [&game, &description] {
            fs::write(file, b"damaged").unwrap();
            let mut permissions = fs::metadata(file).unwrap().permissions();
            permissions.set_readonly(true);
            fs::set_permissions(file, permissions).unwrap();
        }

        let done = bench.verify();

        assert_eq!(done.stage, "Downloaded again: game files (2)");
        assert_eq!(fs::read(game).unwrap(), CLIENT);
        assert_eq!(fs::read(description).unwrap(), whole);
    }

    /// Only Windows keeps a file that is open from being replaced.
    #[cfg(windows)]
    #[test]
    fn a_damaged_file_that_is_in_use_says_so() {
        use std::os::windows::fs::OpenOptionsExt;

        let bench = Bench::installed();
        let library = bench.in_the_store("libraries").join(ASM_PATH);
        fs::write(&library, b"A library").unwrap();
        // Others may read it, as with a game that runs.
        let open = fs::File::options().read(true).share_mode(1).open(&library);

        let failed = bench.verify();

        let error = failure(&failed);
        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(
            error.message,
            "MC Launcher could not replace a file. Another program uses it, or it is protected. If \
             the game is running, close it, then try again. The other files that arrived are kept for the next try."
        );
        drop(open);
        assert_eq!(bench.verify().stage, "Downloaded again: libraries (1)");
        assert_eq!(fs::read(library).unwrap(), ASM);
    }

    /// As above, for the file that says what the version is made of. The game would start with what was
    /// read, but the file is still damaged.
    #[cfg(windows)]
    #[test]
    fn a_damaged_description_that_is_in_use_is_no_repair() {
        use std::os::windows::fs::OpenOptionsExt;

        let bench = Bench::installed();
        let description = bench.in_the_store("versions/1.18.2/1.18.2.json");
        let library = bench.in_the_store("libraries").join(ASM_PATH);
        fs::write(&description, b"damaged").unwrap();
        fs::write(&library, b"A library").unwrap();
        let open = fs::File::options()
            .read(true)
            .share_mode(1)
            .open(&description);

        let failed = bench.verify();

        let error = failure(&failed);
        assert_eq!(error.code, ErrorCode::Storage);
        assert_eq!(
            error.message,
            "MC Launcher could not save the file 1.18.2.json. Check that the disk is not full and that no \
             other program uses the file. Every other file is as it should be now."
        );
        // Everything else was put right, and the log says so.
        assert_eq!(fs::read(library).unwrap(), ASM);
        let log = bench.log();
        let line = log.iter().find(|line| line.contains("fetched again"));
        assert!(
            line.is_some_and(|line| !line.contains("1.18.2.json")),
            "{log:?}"
        );
        drop(open);
        assert_eq!(bench.verify().stage, "Downloaded again: game files (1)");
    }

    #[test]
    fn a_file_that_nobody_could_check_is_not_called_right() {
        let bench = Bench::installed();
        let description = bench.in_the_store("versions/1.18.2/1.18.2.json");
        // It still reads as a whole, and is no longer Mojang's.
        let mut changed = fs::read(&description).unwrap();
        changed.push(b' ');
        fs::write(&description, &changed).unwrap();
        let away = || Answer::status(503);
        bench.server.serve("/v/1.18.2.json", [away(), away()]);

        let failed = bench.verify();

        let error = failure(&failed);
        assert_eq!(error.code, ErrorCode::Network);
        assert!(
            error
                .message
                .ends_with(" Every other file is as it should be now."),
            "{}",
            error.message
        );
        assert_eq!(fs::read(description).unwrap(), changed);
    }

    fn files(paths: &[&str]) -> Vec<PathBuf> {
        paths
            .iter()
            .map(|path| Path::new("data").join(path))
            .collect()
    }

    #[test]
    fn the_report_counts_the_files_of_each_part() {
        let root = Path::new("data");
        let some = files(&[
            "shared/libraries/org/ow2/asm.jar",
            "shared/versions/1.18.2/1.18.2.jar",
            "shared/libraries/com/mojang/brigadier.jar",
        ]);
        let of_every_part = files(&[
            "shared/versions/1.18.2/1.18.2.json",
            "shared/libraries/org/ow2/asm.jar",
            "shared/assets/indexes/5.json",
            "shared/java/jre-legacy/windows-x64/8u51/bin/java.exe",
        ]);

        assert_eq!(report(&[], root), "Every file is as it should be");
        assert_eq!(
            report(&some, root),
            "Downloaded again: game files (1), libraries (2)"
        );
        assert_eq!(
            report(&of_every_part, root),
            "Downloaded again: game files (1), libraries (1), sounds and images (1), Java files (1)"
        );
    }

    #[test]
    fn the_log_names_the_first_files_only() {
        let root = Path::new("data");
        let many: Vec<String> = (0..12).map(|at| format!("file-{at}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();

        assert_eq!(names(&files(&["one", "two"]), root), "one, two");
        let named = names(&files(&many), root);
        assert!(named.ends_with("file-9 and 2 more"), "{named}");
    }
}
