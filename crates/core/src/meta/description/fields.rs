//! Reading a JSON file member by member, so that a member nobody asked for is noticed.

use std::cell::{Cell, RefCell};

use serde_json::{Map, Value};

use super::rules::Patterns;
use super::safe;

/// How much of a text from the file is shown in a fault or a note.
const MOST_SHOWN: usize = 200;
/// How many places of what was not understood are kept for one file. A file of Mojang has none, and
/// of one that has more the rest is counted.
const MOST_NOTES: usize = 100;

/// Why a file cannot be read: the place in it and what is wrong there. It is for the log.
pub(super) type Fault = String;

/// What goes along while one file is read.
pub(super) struct Reading<'a> {
    /// The servers that the files of the game may come from.
    hosts: &'a [String],
    /// The places of what was not understood.
    notes: RefCell<Vec<String>>,
    /// How many more there were.
    not_kept: Cell<usize>,
    patterns: Patterns,
}

impl<'a> Reading<'a> {
    pub fn new(hosts: &'a [String]) -> Self {
        Self {
            hosts,
            notes: RefCell::default(),
            not_kept: Cell::new(0),
            patterns: Patterns::default(),
        }
    }

    /// Something in the file is not understood. The file is read on without it. The name of a member
    /// and a value are the file's own words, so a note has an end.
    pub fn note(&self, place: impl AsRef<str>) {
        let mut notes = self.notes.borrow_mut();
        if notes.len() < MOST_NOTES {
            notes.push(cut(place.as_ref()));
        } else {
            self.not_kept.set(self.not_kept.get() + 1);
        }
    }

    /// The patterns that the rules of the file have for the version of the system.
    pub fn patterns(&self) -> &Patterns {
        &self.patterns
    }

    /// How many places more were not understood than the notes name.
    pub fn not_kept(&self) -> usize {
        self.not_kept.get()
    }

    /// The places of what was not understood, in the order of the alphabet.
    pub fn into_notes(self) -> Vec<String> {
        let mut notes = self.notes.into_inner();
        notes.sort();
        notes
    }

    /// An address in the file, when it is on a server that such files come from.
    pub fn address(&self, address: String, at: &str) -> Result<String, Fault> {
        if safe::comes_from(&address, self.hosts) {
            Ok(address)
        } else {
            Err(format!(
                "{at}: {:?} is not on a server that game files come from",
                cut(&address)
            ))
        }
    }
}

/// The members of one object of the file. Whoever knows a member takes it out. What is still there when
/// the object is let go was not understood, and is noted.
pub(super) struct Fields<'a> {
    at: String,
    members: Map<String, Value>,
    reading: &'a Reading<'a>,
}

impl<'a> Fields<'a> {
    /// `at` is the place of the object in the file, and empty for the file itself.
    pub fn of(value: Value, at: &str, reading: &'a Reading<'a>) -> Result<Self, Fault> {
        match value {
            Value::Object(members) => Ok(Self {
                at: at.to_owned(),
                members,
                reading,
            }),
            _ => Err(format!("{} is no object", shown(at))),
        }
    }

    /// The place of a member in the file. The name is one of the file's own words, so the place has the
    /// beginning of a long one.
    pub fn at(&self, key: &str) -> String {
        let key = cut(key);
        if self.at.is_empty() {
            key
        } else {
            format!("{}.{key}", self.at)
        }
    }

    /// A member, unless it is missing or null.
    pub fn take(&mut self, key: &str) -> Option<Value> {
        self.members.remove(key).filter(|value| !value.is_null())
    }

    pub fn text(&mut self, key: &str) -> Result<Option<String>, Fault> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(format!("{} is no text", self.at(key))),
        }
    }

    pub fn needed_text(&mut self, key: &str) -> Result<String, Fault> {
        self.text(key)?.ok_or_else(|| self.missing(key))
    }

    /// A whole number that is not negative.
    pub fn number(&mut self, key: &str) -> Result<Option<u64>, Fault> {
        match self.take(key) {
            None => Ok(None),
            Some(value) => match value.as_u64() {
                Some(number) => Ok(Some(number)),
                None => Err(format!("{} is no whole number from 0 on", self.at(key))),
            },
        }
    }

    pub fn needed_number(&mut self, key: &str) -> Result<u64, Fault> {
        self.number(key)?.ok_or_else(|| self.missing(key))
    }

    pub fn object(&mut self, key: &str) -> Result<Option<Fields<'a>>, Fault> {
        let at = self.at(key);
        let value = self.take(key);
        value
            .map(|value| Fields::of(value, &at, self.reading))
            .transpose()
    }

    pub fn needed_object(&mut self, key: &str) -> Result<Fields<'a>, Fault> {
        self.object(key)?.ok_or_else(|| self.missing(key))
    }

    /// The entries of a list, each with its place. A list that is missing has none.
    pub fn list(&mut self, key: &str) -> Result<Vec<(String, Value)>, Fault> {
        Ok(self.list_if_there(key)?.unwrap_or_default())
    }

    /// The entries of a list, each with its place, for whoever has to tell an empty list from none.
    pub fn list_if_there(&mut self, key: &str) -> Result<Option<Vec<(String, Value)>>, Fault> {
        let at = self.at(key);
        match self.take(key) {
            None => Ok(None),
            Some(Value::Array(entries)) => Ok(Some(
                entries
                    .into_iter()
                    .enumerate()
                    .map(|(number, entry)| (format!("{at}[{number}]"), entry))
                    .collect(),
            )),
            Some(_) => Err(format!("{at} is no list")),
        }
    }

    pub fn texts(&mut self, key: &str) -> Result<Vec<String>, Fault> {
        let entries = self.list(key)?.into_iter();
        entries.map(|(at, entry)| text(entry, &at)).collect()
    }

    /// An address on a server that game files come from.
    pub fn needed_address(&mut self, key: &str) -> Result<String, Fault> {
        let address = self.needed_text(key)?;
        self.reading.address(address, &self.at(key))
    }

    /// These members are understood, and the launcher has no use for them.
    pub fn aside(&mut self, keys: &[&str]) {
        for key in keys {
            self.members.remove(*key);
        }
    }

    /// Every member that is left, with its name and its place, in the order of the names: for an object
    /// whose names are not fixed.
    pub fn rest(mut self) -> Vec<(String, String, Value)> {
        let members = std::mem::take(&mut self.members);
        let mut rest: Vec<_> = members
            .into_iter()
            .map(|(key, value)| (self.at(&key), key, value))
            .map(|(at, key, value)| (key, at, value))
            .collect();
        rest.sort_by(|one, other| one.0.cmp(&other.0));
        rest
    }

    pub fn reading(&self) -> &'a Reading<'a> {
        self.reading
    }

    fn missing(&self, key: &str) -> Fault {
        format!("{} is missing", self.at(key))
    }
}

impl Drop for Fields<'_> {
    fn drop(&mut self) {
        for key in self.members.keys() {
            self.reading.note(self.at(key));
        }
    }
}

pub(super) fn text(value: Value, at: &str) -> Result<String, Fault> {
    match value {
        Value::String(text) => Ok(text),
        _ => Err(format!("{} is no text", shown(at))),
    }
}

/// The beginning of a text from the file, for a fault or a note.
pub(super) fn cut(text: &str) -> String {
    text.chars().take(MOST_SHOWN).collect()
}

fn shown(at: &str) -> &str {
    if at.is_empty() { "the file" } else { at }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NO_HOSTS: &[String] = &[];

    #[test]
    fn what_nobody_took_is_noted_with_its_place() {
        let reading = Reading::new(NO_HOSTS);
        {
            let file = json!({ "id": "26.4.1", "new": 1, "inner": { "known": "a", "other": [] } });
            let mut file = Fields::of(file, "", &reading).unwrap();
            assert_eq!(file.needed_text("id").unwrap(), "26.4.1");
            let mut inner = file.needed_object("inner").unwrap();
            assert_eq!(inner.text("known").unwrap().as_deref(), Some("a"));
        }

        assert_eq!(reading.into_notes(), ["inner.other", "new"]);
    }

    #[test]
    fn a_note_has_an_end_however_long_the_words_of_the_file_are() {
        let reading = Reading::new(NO_HOSTS);
        let long = "é".repeat(5000);
        {
            let mut file = Fields::of(json!({ "inner": { &long: 1 } }), "", &reading).unwrap();
            file.needed_object("inner").unwrap();
        }
        reading.note(format!("value: {long}"));

        let notes = reading.into_notes();
        let cut = |start: &str| format!("{start}{}", "é".repeat(200 - start.len()));
        assert_eq!(notes, [cut("inner."), cut("value: ")]);
    }

    #[test]
    fn a_file_with_many_places_that_are_not_understood_is_told_by_their_number() {
        let members = |count: usize| -> Value {
            let members = (0..count).map(|number| (format!("new-{number:03}"), json!(1)));
            Value::Object(members.collect())
        };
        let notes_of = |count: usize| {
            let reading = Reading::new(NO_HOSTS);
            drop(Fields::of(members(count), "", &reading).unwrap());
            let not_kept = reading.not_kept();
            (reading.into_notes(), not_kept)
        };

        let (all, not_kept) = notes_of(100);
        assert_eq!((all.len(), not_kept), (100, 0));
        assert_eq!(all[99], "new-099");

        let (kept, not_kept) = notes_of(250);
        assert_eq!(kept, all);
        assert_eq!(not_kept, 150);
    }

    #[test]
    fn a_place_has_the_beginning_of_a_long_name() {
        let reading = Reading::new(NO_HOSTS);
        let long = "k".repeat(5000);
        let file = json!({ &long: { &long: 1, "list": 2 } });
        let mut file = Fields::of(file, "", &reading).unwrap();
        let mut inner = file.needed_object(&long).unwrap();

        let shown = "k".repeat(200);
        assert_eq!(inner.at("list"), format!("{shown}.list"));
        assert_eq!(
            inner.list("list").unwrap_err(),
            format!("{shown}.list is no list")
        );
        let rest = inner.rest();
        // The name itself is whole: whoever knows it compares it.
        assert_eq!(rest[0].0, long);
        assert_eq!(rest[0].1, format!("{shown}.{shown}"));
    }

    #[test]
    fn a_list_that_is_missing_or_null_is_told_from_an_empty_one() {
        let reading = Reading::new(NO_HOSTS);
        {
            let file = json!({ "empty": [], "null": null, "one": ["a"] });
            let mut file = Fields::of(file, "", &reading).unwrap();
            assert_eq!(file.list_if_there("empty").unwrap(), Some(vec![]));
            assert_eq!(file.list_if_there("null").unwrap(), None);
            assert_eq!(file.list_if_there("missing").unwrap(), None);
            let one = file.list_if_there("one").unwrap().unwrap();
            assert_eq!(one, [("one[0]".to_owned(), json!("a"))]);
        }

        // Null is as good as missing, so nothing was left over.
        assert_eq!(reading.into_notes(), [""; 0]);
    }

    #[test]
    fn an_address_on_another_server_is_shown_by_its_beginning() {
        let reading = Reading::new(NO_HOSTS);
        let long = format!("https://example.org/{}", "a".repeat(5000));

        let fault = reading.address(long.clone(), "url").unwrap_err();

        assert_eq!(
            fault,
            format!(
                "url: {:?} is not on a server that game files come from",
                &long[..200]
            )
        );
    }

    #[test]
    fn what_is_put_aside_is_understood_and_null_is_missing() {
        let reading = Reading::new(NO_HOSTS);
        {
            let file = json!({ "time": "now", "type": null, "size": null, "list": null });
            let mut file = Fields::of(file, "", &reading).unwrap();
            file.aside(&["time", "never there"]);
            assert_eq!(file.text("type").unwrap(), None);
            assert_eq!(file.number("size").unwrap(), None);
            assert!(file.list("list").unwrap().is_empty());
            assert!(file.object("object").unwrap().is_none());
        }

        assert!(reading.into_notes().is_empty());
    }

    #[test]
    fn a_member_of_another_kind_than_expected_is_a_fault_that_names_its_place() {
        let reading = Reading::new(NO_HOSTS);
        let file = || {
            let file = json!({ "at": { "text": 1, "number": -1, "half": 0.5, "object": [],
                "list": {}, "texts": ["a", 2] } });
            Fields::of(file, "", &reading)
                .unwrap()
                .needed_object("at")
                .unwrap()
        };

        assert_eq!(file().text("text").unwrap_err(), "at.text is no text");
        assert_eq!(
            file().number("number").unwrap_err(),
            "at.number is no whole number from 0 on"
        );
        assert!(file().number("half").is_err());
        assert_eq!(
            file().object("object").err().unwrap(),
            "at.object is no object"
        );
        assert_eq!(file().list("list").unwrap_err(), "at.list is no list");
        assert_eq!(file().texts("texts").unwrap_err(), "at.texts[1] is no text");
        assert_eq!(
            file().needed_text("gone").unwrap_err(),
            "at.gone is missing"
        );
        assert_eq!(
            file().needed_number("gone").unwrap_err(),
            "at.gone is missing"
        );
        assert_eq!(
            file().needed_object("gone").err().unwrap(),
            "at.gone is missing"
        );
        assert_eq!(
            Fields::of(json!([]), "", &reading).err().unwrap(),
            "the file is no object"
        );
    }

    #[test]
    fn the_rest_of_an_object_comes_with_names_and_places_and_is_not_noted() {
        let reading = Reading::new(NO_HOSTS);
        let file = json!({ "natives": { "windows": "natives-windows", "osx": "natives-osx" } });
        let mut file = Fields::of(file, "", &reading).unwrap();

        let rest = file.needed_object("natives").unwrap().rest();
        drop(file);

        let names: Vec<_> = rest.iter().map(|(key, at, _)| (&**key, &**at)).collect();
        assert_eq!(
            names,
            [("osx", "natives.osx"), ("windows", "natives.windows")]
        );
        assert!(reading.into_notes().is_empty());
    }

    #[test]
    fn an_address_on_another_server_is_a_fault() {
        let hosts = ["piston-data.mojang.com".to_owned()];
        let reading = Reading::new(&hosts);
        let file =
            json!({ "url": "https://piston-data.mojang.com/a", "other": "https://example.org/a" });
        let mut file = Fields::of(file, "client", &reading).unwrap();

        assert_eq!(
            file.needed_address("url").unwrap(),
            "https://piston-data.mojang.com/a"
        );
        assert_eq!(
            file.needed_address("other").unwrap_err(),
            "client.other: \"https://example.org/a\" is not on a server that game files come from"
        );
    }
}
