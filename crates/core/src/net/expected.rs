//! What a file has to be before the launcher keeps it: its size and its hashes.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha1::{Digest, Sha1};
use sha2::Sha512;

use crate::error::{Error, ErrorCode, Result};
use crate::text::say;

/// The size and the hash of a file, as the metadata of its service gives them. There is always at
/// least one hash. With two, the file has to match both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    size: u64,
    sha1: Option<[u8; 20]>,
    sha512: Option<[u8; 64]>,
}

impl Expected {
    /// A file of this size with this SHA-1, written as 40 hexadecimal digits.
    pub fn sha1(size: u64, sha1: &str) -> Result<Self> {
        Ok(Self {
            size,
            sha1: Some(unhex(sha1)?),
            sha512: None,
        })
    }

    /// A file of this size with this SHA-512, written as 128 hexadecimal digits.
    pub fn sha512(size: u64, sha512: &str) -> Result<Self> {
        Ok(Self {
            size,
            sha1: None,
            sha512: Some(unhex(sha512)?),
        })
    }

    /// A file of this size that has to match both hashes.
    pub fn both(size: u64, sha1: &str, sha512: &str) -> Result<Self> {
        Ok(Self {
            size,
            sha1: Some(unhex(sha1)?),
            sha512: Some(unhex(sha512)?),
        })
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// The name of the file while it is not complete: the first 40 hexadecimal digits of the
    /// strongest hash there is. The whole of a SHA-512 would make a name of 128 characters, and
    /// paths on Windows are short.
    pub(super) fn name(&self) -> String {
        match (&self.sha512, &self.sha1) {
            (Some(sha512), _) => hex(&sha512[..20]),
            (None, Some(sha1)) => hex(sha1),
            (None, None) => unreachable!("every way to make one sets a hash"),
        }
    }

    /// Reads the file and says whether it is the expected one. `Ok(false)` when there is no such
    /// file.
    pub fn fits(&self, path: &Path) -> io::Result<bool> {
        match File::open(path) {
            Ok(mut file) => Ok(self.differs(&mut file)?.is_none()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Reads the file to its end. `None` when it is the expected one, otherwise what is different
    /// about it.
    pub(super) fn differs(&self, file: &mut File) -> io::Result<Option<String>> {
        let mut size = 0u64;
        let mut sha1 = self.sha1.map(|_| Sha1::new());
        let mut sha512 = self.sha512.map(|_| Sha512::new());
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let read = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            size += read as u64;
            if size > self.size {
                break;
            }
            if let Some(sha1) = &mut sha1 {
                sha1.update(&buffer[..read]);
            }
            if let Some(sha512) = &mut sha512 {
                sha512.update(&buffer[..read]);
            }
        }
        if size > self.size {
            return Ok(Some(format!(
                "it has more than the {} bytes that were expected",
                self.size
            )));
        }
        if size < self.size {
            return Ok(Some(format!(
                "it has {size} bytes, expected were {}",
                self.size
            )));
        }
        if let (Some(expected), Some(sha1)) = (&self.sha1, sha1) {
            let found = sha1.finalize();
            if found[..] != expected[..] {
                return Ok(Some(format!(
                    "its SHA-1 is {}, expected was {}",
                    hex(&found),
                    hex(expected)
                )));
            }
        }
        if let (Some(expected), Some(sha512)) = (&self.sha512, sha512) {
            let found = sha512.finalize();
            if found[..] != expected[..] {
                return Ok(Some(format!(
                    "its SHA-512 is {}, expected was {}",
                    hex(&found),
                    hex(expected)
                )));
            }
        }
        Ok(None)
    }
}

/// The SHA-512 of a file, in small hexadecimal digits. It reads all of it.
pub(crate) fn sha512_of(path: &Path) -> io::Result<String> {
    let mut hash = Sha512::new();
    let mut file = File::open(path)?;
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hex(&hash.finalize())),
            Ok(read) => hash.update(&buffer[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// The SHA-1 of a text, in small hexadecimal digits.
pub(crate) fn sha1_of(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// A SHA-1 that was written as 40 hexadecimal digits.
pub(super) fn sha1(text: &str) -> Result<[u8; 20]> {
    unhex(text)
}

fn unhex<const N: usize>(text: &str) -> Result<[u8; N]> {
    let wrong = || {
        // The text comes from a file or a server, so the log gets only its beginning.
        let shown: String = text.chars().take(2 * N + 8).collect();
        Error::new(
            ErrorCode::InvalidInput,
            say("download.faulty"),
            format!("{shown:?} is not {} hexadecimal digits", 2 * N),
        )
    };
    let digits = text.as_bytes();
    if digits.len() != 2 * N {
        return Err(wrong());
    }
    let mut bytes = [0; N];
    let (pairs, _) = digits.as_chunks::<2>();
    for (byte, [high, low]) in bytes.iter_mut().zip(pairs) {
        let digit = |digit: u8| (digit as char).to_digit(16);
        let (Some(high), Some(low)) = (digit(*high), digit(*low)) else {
            return Err(wrong());
        };
        *byte = (high * 16 + low) as u8;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    // The hashes of "hello\n", from sha1sum and sha512sum.
    const HELLO: &[u8] = b"hello\n";
    const HELLO_SHA1: &str = "f572d396fae9206628714fb2ce00f72e94f2258f";
    const HELLO_SHA512: &str = "e7c22b994c59d9cf2b48e549b1e24666636045930d3da7c1acb299d1c3b7f931\
                                    f94aae41edda2c2b207a36e10f8bcb8d45223e54878f5b316e7ce3b6bc019629";

    fn file(content: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("file");
        fs::write(&path, content).unwrap();
        (folder, path)
    }

    #[test]
    fn a_file_fits_when_its_size_and_its_hash_are_the_expected_ones() {
        let (_folder, path) = file(HELLO);

        assert!(Expected::sha1(6, HELLO_SHA1).unwrap().fits(&path).unwrap());
        assert!(
            Expected::sha512(6, HELLO_SHA512)
                .unwrap()
                .fits(&path)
                .unwrap()
        );
        assert!(
            Expected::both(6, HELLO_SHA1, HELLO_SHA512)
                .unwrap()
                .fits(&path)
                .unwrap()
        );
    }

    #[test]
    fn hexadecimal_digits_may_be_capitals() {
        let (_folder, path) = file(HELLO);
        let capitals = HELLO_SHA1.to_uppercase();

        assert!(Expected::sha1(6, &capitals).unwrap().fits(&path).unwrap());
    }

    #[test]
    fn another_content_of_the_same_size_does_not_fit() {
        let (_folder, path) = file(b"hallo\n");

        for expected in [
            Expected::sha1(6, HELLO_SHA1).unwrap(),
            Expected::sha512(6, HELLO_SHA512).unwrap(),
        ] {
            assert!(!expected.fits(&path).unwrap());
        }
    }

    #[test]
    fn with_two_hashes_one_that_is_wrong_is_enough_to_not_fit() {
        let (_folder, path) = file(HELLO);
        let other_sha1 = "0".repeat(40);
        let other_sha512 = "0".repeat(128);

        let wrong_sha1 = Expected::both(6, &other_sha1, HELLO_SHA512).unwrap();
        let wrong_sha512 = Expected::both(6, HELLO_SHA1, &other_sha512).unwrap();

        assert!(!wrong_sha1.fits(&path).unwrap());
        assert!(!wrong_sha512.fits(&path).unwrap());
    }

    #[test]
    fn another_size_does_not_fit_and_the_reason_says_so() {
        let (_folder, path) = file(HELLO);
        let shorter = Expected::sha1(5, HELLO_SHA1).unwrap();
        let longer = Expected::sha1(7, HELLO_SHA1).unwrap();

        assert!(!shorter.fits(&path).unwrap());
        assert!(!longer.fits(&path).unwrap());
        assert_eq!(
            longer.differs(&mut File::open(&path).unwrap()).unwrap(),
            Some("it has 6 bytes, expected were 7".to_owned())
        );
        assert_eq!(
            shorter.differs(&mut File::open(&path).unwrap()).unwrap(),
            Some("it has more than the 5 bytes that were expected".to_owned())
        );
    }

    #[test]
    fn the_reason_names_the_hash_that_is_different() {
        let (_folder, path) = file(HELLO);
        let expected = Expected::sha1(6, &"0".repeat(40)).unwrap();

        let reason = expected.differs(&mut File::open(&path).unwrap()).unwrap();

        assert_eq!(
            reason,
            Some(format!(
                "its SHA-1 is {HELLO_SHA1}, expected was {}",
                "0".repeat(40)
            ))
        );
    }

    #[test]
    fn a_file_that_is_not_there_does_not_fit() {
        let folder = tempfile::tempdir().unwrap();
        let expected = Expected::sha1(6, HELLO_SHA1).unwrap();

        assert!(!expected.fits(&folder.path().join("nothing")).unwrap());
    }

    #[test]
    fn a_hash_of_the_wrong_length_or_with_other_characters_is_refused() {
        for wrong in [
            "",
            "f572",
            &"g".repeat(40),
            &"é".repeat(20),
            &"0".repeat(41),
        ] {
            let error = Expected::sha1(6, wrong).unwrap_err();

            assert_eq!(error.code, ErrorCode::InvalidInput, "{wrong:?}");
        }
        assert!(Expected::sha512(6, HELLO_SHA1).is_err());
        assert!(Expected::both(6, HELLO_SHA512, HELLO_SHA1).is_err());
    }

    #[test]
    fn a_wrong_hash_is_cut_short_in_the_log() {
        let error = Expected::sha1(6, &"x".repeat(5000)).unwrap_err();

        assert!(error.detail.len() < 100, "{}", error.detail);
    }

    #[test]
    fn the_name_is_the_beginning_of_the_strongest_hash() {
        let sha1 = Expected::sha1(6, HELLO_SHA1).unwrap();
        let both = Expected::both(6, HELLO_SHA1, HELLO_SHA512).unwrap();

        assert_eq!(sha1.name(), HELLO_SHA1);
        assert_eq!(both.name(), HELLO_SHA512[..40]);
    }
}
