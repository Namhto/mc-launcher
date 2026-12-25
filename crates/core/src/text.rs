//! What the core says to the player. The texts are in `text/en/core.json`, and the code names them by
//! their keys, so that the launcher can speak another language later.
//!
//! Only `say` and `fill` make a [`Text`], and only a [`Text`] becomes the message of an error or the
//! title or stage of a task. The log, the details of errors and the diagnostics are for whoever looks
//! into a problem: they stay English and in the code.

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

static ENGLISH: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../text/en/core.json"))
        .expect("a test reads the file of texts")
});

/// Words for the player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text(String);

/// The text with this key.
pub fn say(key: &str) -> Text {
    fill(key, &[])
}

/// The text with this key, with a value for each name that it has in braces. A value is put in as it
/// is, also when it has braces of its own.
pub fn fill(key: &str, values: &[(&str, &str)]) -> Text {
    let Some(text) = ENGLISH.get(key) else {
        debug_assert!(false, "there is no text {key}");
        return Text(key.to_owned());
    };
    let (filled, fits) = put_in(text, values);
    debug_assert!(fits, "the text {key} has other names than the code");
    Text(filled)
}

/// The text with the values in it, and whether their names are the ones the text has.
fn put_in(text: &str, values: &[(&str, &str)]) -> (String, bool) {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    let mut fits = values
        .iter()
        .all(|(name, _)| text.contains(&format!("{{{name}}}")));
    while let Some((before, name, after)) = rest
        .split_once('{')
        .and_then(|(before, inside)| Some((before, inside.split_once('}')?)))
        .map(|(before, (name, after))| (before, name, after))
    {
        filled.push_str(before);
        match values.iter().find(|(known, _)| *known == name) {
            Some((_, value)) => filled.push_str(value),
            None => {
                fits = false;
                filled.push_str(&format!("{{{name}}}"));
            }
        }
        rest = after;
    }
    filled.push_str(rest);
    (filled, fits)
}

impl Text {
    /// A text that no player reads: of a test, or of the command-line test binary. A test fails when
    /// the core or the app uses it.
    pub fn unlisted(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.0
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The tests of the core write their texts out.
#[cfg(test)]
impl<T: AsRef<str>> From<T> for Text {
    fn from(text: T) -> Self {
        Self::unlisted(text.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    use regex::Regex;

    use super::*;

    #[test]
    fn a_text_comes_from_the_file_with_its_values_in_it() {
        assert_eq!(
            say("folder.already-running").as_str(),
            "MC Launcher is already running."
        );
        assert_eq!(
            fill("file.damaged", &[("file", "a.json")]).as_str(),
            "The file a.json is damaged."
        );
    }

    #[test]
    fn a_value_is_put_in_as_it_is() {
        let values = [("a", "{b}"), ("b", "2")];

        assert_eq!(put_in("{a} and {b}", &values), ("{b} and 2".into(), true));
        assert_eq!(put_in("{b}{b}, {", &values[1..]), ("22, {".into(), true));
    }

    #[test]
    fn names_that_do_not_fit_are_noticed() {
        assert_eq!(put_in("{a}!", &[]), ("{a}!".into(), false));
        assert_eq!(put_in("none", &[("a", "1")]), ("none".into(), false));
    }

    /// The code of the core and of the app that is not a test: of each file, what comes before its
    /// tests.
    fn code() -> Vec<(PathBuf, String)> {
        fn read(folder: &Path, found: &mut Vec<(PathBuf, String)>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    read(&path, found);
                } else if path.extension().is_some_and(|end| end == "rs")
                    && path.file_stem().is_some_and(|name| name != "tests")
                {
                    let text = fs::read_to_string(&path).unwrap();
                    let end = text.find("\n#[cfg(test)]\nmod ").unwrap_or(text.len());
                    found.push((path, text[..end].to_owned()));
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        for folder in ["crates/core/src", "src-tauri/src"] {
            read(&root.join(folder), &mut found);
        }
        assert!(found.len() > 15, "{found:?}");
        found
    }

    #[test]
    fn the_code_and_the_file_have_the_same_keys() {
        // Every call names its key in place. One that does not would hide a key from this test.
        let call = Regex::new(r#"\b(?:say|fill)\(\s*(?:"([^"]*)")?"#).unwrap();
        let mut used = BTreeSet::new();
        for (path, text) in code() {
            if path.ends_with("core/src/text.rs") {
                continue;
            }
            for found in call.captures_iter(&text) {
                let key = found.get(1);
                assert!(key.is_some(), "{}: {}", path.display(), &found[0]);
                used.extend(key.map(|key| key.as_str().to_owned()));
            }
        }

        assert_eq!(used, ENGLISH.keys().cloned().collect());
    }

    #[test]
    fn no_text_of_the_core_or_the_app_goes_round_the_file() {
        for (path, text) in code() {
            let its_own = path.ends_with("core/src/text.rs");
            assert!(its_own || !text.contains("unlisted("), "{}", path.display());
        }
    }
}
