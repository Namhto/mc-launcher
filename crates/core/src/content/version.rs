//! Versions as mods for Fabric write them, and which of two is newer.

use std::fmt::{self, Display, Formatter};

use serde_json::Value;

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

    fn number(&self, at: usize) -> u64 {
        self.numbers.get(at).copied().unwrap_or_default()
    }

    /// The oldest one that is newer. For one that comes before a version it is the version itself, which can be
    /// too much: nobody writes that they need more than a beta, and the player gets a version that is there.
    fn next(self) -> Self {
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

/// Whether a version is one of those that a mod asks for. A list has several ways to fit, and one of them is
/// enough. Nothing when that is written in a way nobody knows.
pub(crate) fn allows(asked: &Value, version: &Version) -> Option<bool> {
    let ways = match asked {
        Value::String(way) => return allows_all(way, version),
        Value::Array(ways) if !ways.is_empty() => ways,
        _ => return None,
    };
    let mut is_known = true;
    for way in ways {
        match way.as_str().and_then(|way| allows_all(way, version)) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => is_known = false,
        }
    }
    is_known.then_some(false)
}

/// The same for conditions that have to hold together: ">=0.15.0 <0.17.0".
fn allows_all(asked: &str, version: &Version) -> Option<bool> {
    let mut is_known = true;
    for condition in asked.split_whitespace() {
        match allows_one(condition, version) {
            Some(true) => {}
            Some(false) => return Some(false),
            None => is_known = false,
        }
    }
    is_known.then_some(true)
}

fn allows_one(condition: &str, version: &Version) -> Option<bool> {
    let signs = [">=", "<=", ">", "<", "=", "^", "~"];
    let sign = signs.into_iter().find(|sign| condition.starts_with(sign));
    let text = &condition[sign.unwrap_or_default().len()..];
    let asked = Version::read(text)?;
    let same = |parts: usize| (0..parts).all(|at| version.number(at) == asked.number(at));
    Some(match sign {
        Some(">=") => *version >= asked,
        Some("<=") => *version <= asked,
        Some(">") => *version > asked,
        Some("<") => *version < asked,
        Some("^") => *version >= asked && same(1),
        Some("~") => *version >= asked && same(2),
        // "1.21.x" is every one that begins like it.
        _ => match text
            .split('.')
            .position(|part| ["x", "X", "*"].contains(&part))
        {
            Some(parts) => same(parts),
            None => *version == asked,
        },
    })
}

/// The oldest version that a mod can run with, when it says one. A list has several ways to fit, and one of
/// them is enough.
pub(crate) fn least(asked: &Value) -> Option<Version> {
    match asked {
        Value::String(asked) => least_of_all(asked),
        Value::Array(ways) => {
            let ways: Option<Vec<Version>> = ways
                .iter()
                .map(|way| way.as_str().and_then(least_of_all))
                .collect();
            ways?.into_iter().min()
        }
        _ => None,
    }
}

/// The same for conditions that have to hold together: ">=0.15.0 <0.17.0".
fn least_of_all(asked: &str) -> Option<Version> {
    asked.split_whitespace().filter_map(least_of_one).max()
}

fn least_of_one(condition: &str) -> Option<Version> {
    if condition.starts_with('<') {
        return None;
    }
    let version = Version::read(condition.trim_start_matches(['>', '=', '^', '~']))?;
    let is_above = condition.starts_with('>') && !condition.starts_with(">=");
    Some(if is_above { version.next() } else { version })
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
    use serde_json::json;

    use super::*;

    #[test]
    fn a_version_is_one_that_is_asked_for_or_not() {
        for (asked, fits, does_not) in [
            (json!("*"), "1.21.1", ""),
            (json!(""), "1.21.1", ""),
            (json!("1.21"), "1.21.0", "1.21.1"),
            (json!("=1.21.1"), "1.21.1", "1.21"),
            (json!("1.21.x"), "1.21.11", "1.20.6"),
            (json!("1.*"), "1.8.9", "26.4"),
            (json!(">=1.21"), "26.4.1", "1.20.6"),
            (json!(">1.21"), "1.21.1", "1.21"),
            (json!("<=1.21"), "1.21", "1.21.1"),
            (json!("<1.21-"), "1.20.6", "1.21-beta.1"),
            (json!("~1.21.4"), "1.21.11", "1.22"),
            (json!("~1.21.4"), "1.21.4", "1.21.3"),
            (json!("^1.20"), "1.21.11", "26.1"),
            (json!(">=1.20 <1.21"), "1.20.6", "1.21"),
            (json!(["1.20.1", ">=26.1"]), "26.4.1", "1.21"),
            // One way that nobody knows does not matter when another one fits.
            (json!(["a word", "1.21"]), "1.21", ""),
        ] {
            let allows = |version: &str| allows(&asked, &Version::read(version).unwrap());
            assert_eq!(allows(fits), Some(true), "{asked} {fits}");
            if !does_not.is_empty() {
                assert_eq!(allows(does_not), Some(false), "{asked} {does_not}");
            }
        }
        for asked in [
            json!(7),
            json!([]),
            json!("a word"),
            json!([">2", "a word"]),
        ] {
            assert_eq!(
                allows(&asked, &Version::read("1").unwrap()),
                None,
                "{asked}"
            );
        }
    }

    #[test]
    fn every_way_to_ask_is_understood() {
        for (asked, needed) in [
            (json!(">=0.15.0"), Some("0.15.0")),
            (json!("0.15"), Some("0.15.0")),
            (json!("=0.15.2+build.7"), Some("0.15.2")),
            (json!("~0.15.1"), Some("0.15.1")),
            (json!("^0.15.1"), Some("0.15.1")),
            (json!("0.15.x"), Some("0.15.0")),
            (json!(">0.15"), Some("0.15.1")),
            (json!(">0.15.9-beta.2"), Some("0.15.9")),
            (json!(">=0.15.0-beta.2"), Some("0.15.0-beta.2")),
            (json!(">=0.14.0 >=0.15.3 <0.17.0"), Some("0.15.3")),
            (json!([">=0.16.0", "0.15.7"]), Some("0.15.7")),
            // Either way is enough, and one of them takes every version.
            (json!([">=0.16.0", "<0.12.0"]), None),
            (json!("<=0.15.0"), None),
            (json!("latest"), None),
            (json!(">=0.17.0-\u{202e}beta"), None),
            (
                json!(format!(">=0.17.0-{}", "x".repeat(LONGEST_VERSION))),
                None,
            ),
            (json!([]), None),
            (json!(null), None),
        ] {
            let least = least(&asked).map(|version| version.to_string());
            assert_eq!(least.as_deref(), needed, "{asked}");
        }
        assert_eq!(least(&json!("*")), Version::read("0"));
    }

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
