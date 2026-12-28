//! Versions as mods for Fabric write them, and which of two is newer.

use std::fmt::{self, Display, Formatter};

/// The most signs that a version has. What is longer is none.
pub(crate) const LONGEST_VERSION: usize = 60;

/// A version as Fabric writes them: numbers with points between them, "-beta.1" for one that comes before
/// the version, and "+build.3" for a build, which says nothing about what is newer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version {
    /// Without the zeros at the end: 0.15 and 0.15.0 are the same.
    numbers: Vec<u64>,
    /// The version itself is newer than all that come before it.
    is_out: bool,
    before: Vec<Part>,
}

/// A part of what stands behind the hyphen. A number is older than a word.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

impl Version {
    /// Anything else than a version is none: the player reads it, and anybody can have written it.
    pub fn read(text: &str) -> Option<Self> {
        let fits = |sign: char| sign.is_ascii_alphanumeric() || ".-+_*".contains(sign);
        if text.len() > LONGEST_VERSION || !text.chars().all(fits) {
            return None;
        }
        let text = text.split('+').next()?;
        let (numbers, before) = match text.split_once('-') {
            Some((numbers, before)) => (numbers, Some(before)),
            None => (text, None),
        };
        let number = |part: &str| match part {
            // Any number will do.
            "x" | "X" | "*" => Some(0),
            _ => part.parse().ok(),
        };
        let numbers: Vec<u64> = numbers.split('.').map(number).collect::<Option<_>>()?;
        let parts = before.unwrap_or_default().split('.');
        let part = |part: &str| match part.parse() {
            Ok(number) => Part::Number(number),
            Err(_) => Part::Word(part.to_owned()),
        };
        Some(Self::of(
            numbers,
            before.is_none(),
            parts.filter(|part| !part.is_empty()).map(part).collect(),
        ))
    }

    fn of(mut numbers: Vec<u64>, is_out: bool, before: Vec<Part>) -> Self {
        while numbers.last() == Some(&0) {
            numbers.pop();
        }
        Self {
            numbers,
            is_out,
            before,
        }
    }

    /// The oldest one that is newer. For one that comes before a version it is the version itself, which can be
    /// too much: nobody writes that they need more than a beta, and the player gets a version that is there.
    pub fn next(self) -> Self {
        let mut numbers = self.numbers;
        numbers.resize(numbers.len().max(3), 0);
        if self.is_out
            && let Some(last) = numbers.last_mut()
        {
            *last = last.saturating_add(1);
        }
        Self::of(numbers, true, Vec::new())
    }
}

impl Display for Version {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let mut numbers = self.numbers.clone();
        numbers.resize(numbers.len().max(3), 0);
        let numbers: Vec<String> = numbers.iter().map(u64::to_string).collect();
        write!(out, "{}", numbers.join("."))?;
        for (at, part) in self.before.iter().enumerate() {
            let sign = if at == 0 { '-' } else { '.' };
            match part {
                Part::Number(number) => write!(out, "{sign}{number}")?,
                Part::Word(word) => write!(out, "{sign}{word}")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_have_an_order() {
        let order = [
            "0.4.0+build.121",
            "0.9.3",
            "0.15.0-",
            "0.15.0-1",
            "0.15.0-beta.2",
            "0.15.0-beta.10",
            "0.15.0",
            "0.15.0.1",
            "0.15.1",
            "1",
        ];
        let read: Vec<Version> = order.iter().filter_map(|one| Version::read(one)).collect();
        assert_eq!(read.len(), order.len());
        assert!(read.is_sorted_by(|one, next| one < next));
        assert_eq!(Version::read("0.15"), Version::read("0.15.0+build.1"));
    }
}
