//! The rules of a description: which library or option counts on which computer, and with which
//! features of a launch.

use std::cell::RefCell;
use std::collections::HashMap;

use regex::RegexBuilder;
use serde::Serialize;
use serde_json::Value;

use super::fields::{Fault, Fields, Reading};

/// A pattern for the version of the system is a few signs long in Mojang's files.
const LONGEST_PATTERN: usize = 100;
/// And small when it is made ready.
const LARGEST_PATTERN: usize = 1 << 16;
/// How many patterns one file may have. Mojang's have two.
const MOST_PATTERNS: usize = 16;

/// The system as Mojang's descriptions tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Os {
    Windows,
    /// "osx" in the descriptions.
    MacOs,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Arch {
    /// 32 bits.
    X86,
    X64,
    Arm64,
}

impl Arch {
    /// What stands for `${arch}` in the name of old native code.
    pub(super) fn bits(self) -> &'static str {
        match self {
            Self::X86 => "32",
            Self::X64 | Self::Arm64 => "64",
        }
    }
}

/// The computer that a description is resolved for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer {
    pub os: Os,
    pub arch: Arch,
    /// The version of the system in numbers with dots, such as "10.0.26100" on Windows 11.
    pub os_version: String,
}

impl Computer {
    /// The computer the launcher runs on. The architecture is the one the launcher was built for.
    pub fn this() -> Self {
        Self {
            os: if cfg!(windows) {
                Os::Windows
            } else if cfg!(target_os = "macos") {
                Os::MacOs
            } else {
                Os::Linux
            },
            arch: if cfg!(target_arch = "x86") {
                Arch::X86
            } else if cfg!(target_arch = "aarch64") {
                Arch::Arm64
            } else {
                Arch::X64
            },
            os_version: os_info::get().version().to_string(),
        }
    }
}

/// What a launch can ask for, which a rule can depend on. A launch names the ones it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// The demo of the game, for an account that does not own it.
    DemoUser,
    /// The window gets a size of the player's choosing.
    CustomResolution,
    /// The game writes what was played through quick play into a file.
    QuickPlaysSupport,
    /// The game goes straight into a world, a server or a realm.
    QuickPlaySingleplayer,
    QuickPlayMultiplayer,
    QuickPlayRealms,
}

impl Feature {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "is_demo_user" => Self::DemoUser,
            "has_custom_resolution" => Self::CustomResolution,
            "has_quick_plays_support" => Self::QuickPlaysSupport,
            "is_quick_play_singleplayer" => Self::QuickPlaySingleplayer,
            "is_quick_play_multiplayer" => Self::QuickPlayMultiplayer,
            "is_quick_play_realms" => Self::QuickPlayRealms,
            _ => return None,
        })
    }
}

/// One rule: it allows or forbids, and it counts when all of its conditions hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Rule {
    allows: bool,
    conditions: Vec<Condition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Condition {
    Os(Os),
    Arch(Arch),
    /// A pattern that the version of the system has to match somewhere.
    Version(Pattern),
    /// From the lower end on, and below the upper end. Each is a version in numbers.
    VersionRange {
        min: Option<Vec<u64>>,
        max: Option<Vec<u64>>,
    },
    Feature(Feature, bool),
    /// Something this launcher does not know. It holds on no computer.
    Never,
}

/// Whether something with these rules counts. Without rules it does. With rules, the last one that
/// counts decides, and when none counts it does not.
pub(super) fn allow(rules: &[Rule], on: &Computer, features: &[Feature]) -> bool {
    let mut counting = rules.iter().rev().filter(|rule| rule.counts(on, features));
    rules.is_empty() || counting.next().is_some_and(|rule| rule.allows)
}

pub(super) fn read(entries: Vec<(String, Value)>, reading: &Reading) -> Result<Vec<Rule>, Fault> {
    let entries = entries.into_iter();
    entries
        .map(|(at, entry)| Rule::read(entry, &at, reading))
        .collect()
}

impl Rule {
    /// A rule of the launcher's own, for the options that old descriptions do not spell out.
    pub fn on(os: Os) -> Self {
        Self::allowing(Condition::Os(os))
    }

    pub fn on_32_bits() -> Self {
        Self::allowing(Condition::Arch(Arch::X86))
    }

    pub fn with(feature: Feature) -> Self {
        Self::allowing(Condition::Feature(feature, true))
    }

    /// The same rule, which also needs a version of the system that matches this pattern.
    pub fn of_version(mut self, pattern: &str) -> Self {
        let pattern = Pattern::of(pattern).expect("a pattern of the launcher's own");
        self.conditions.push(Condition::Version(pattern));
        self
    }

    fn allowing(condition: Condition) -> Self {
        Self {
            allows: true,
            conditions: vec![condition],
        }
    }

    fn counts(&self, on: &Computer, features: &[Feature]) -> bool {
        self.conditions.iter().all(|condition| match condition {
            Condition::Os(os) => *os == on.os,
            Condition::Arch(arch) => *arch == on.arch,
            Condition::Version(pattern) => pattern.0.is_match(&on.os_version),
            Condition::VersionRange { min, max } => {
                numbers(&on.os_version).is_some_and(|version| {
                    let from = min.as_ref().is_none_or(|min| !is_below(&version, min));
                    let below = max.as_ref().is_none_or(|max| is_below(&version, max));
                    from && below
                })
            }
            Condition::Feature(feature, wanted) => features.contains(feature) == *wanted,
            Condition::Never => false,
        })
    }

    fn read(entry: Value, at: &str, reading: &Reading) -> Result<Self, Fault> {
        let mut rule = Fields::of(entry, at, reading)?;
        let mut conditions = Vec::new();
        // What is not understood is noted with its value, and the rule then counts nowhere.
        let unknown = |place: String, value: &str| {
            reading.note(format!("{place}: {value:?}"));
            Condition::Never
        };

        let action = rule.needed_text("action")?;
        let allows = match &*action {
            "allow" => true,
            "disallow" => false,
            _ => {
                conditions.push(unknown(rule.at("action"), &action));
                false
            }
        };
        if let Some(mut os) = rule.object("os")? {
            if let Some(name) = os.text("name")? {
                conditions.push(match &*name {
                    "windows" => Condition::Os(Os::Windows),
                    "osx" => Condition::Os(Os::MacOs),
                    "linux" => Condition::Os(Os::Linux),
                    _ => unknown(os.at("name"), &name),
                });
            }
            if let Some(arch) = os.text("arch")? {
                conditions.push(match &*arch {
                    "x86" => Condition::Arch(Arch::X86),
                    "x86_64" | "amd64" => Condition::Arch(Arch::X64),
                    "arm64" | "aarch64" => Condition::Arch(Arch::Arm64),
                    _ => unknown(os.at("arch"), &arch),
                });
            }
            if let Some(pattern) = os.text("version")? {
                let ready = reading.patterns().of(&pattern);
                let ready = ready.map_err(|fault| format!("{}: {fault}", os.at("version")))?;
                conditions.push(match ready {
                    Some(ready) => Condition::Version(ready),
                    None => unknown(os.at("version"), &pattern),
                });
            }
            if let Some(mut range) = os.object("versionRange")? {
                let mut end = |key: &str| -> Result<Result<Option<Vec<u64>>, Condition>, Fault> {
                    let Some(text) = range.text(key)? else {
                        return Ok(Ok(None));
                    };
                    Ok(match numbers(&text) {
                        Some(version) => Ok(Some(version)),
                        None => Err(unknown(range.at(key), &text)),
                    })
                };
                conditions.push(match (end("min")?, end("max")?) {
                    (Ok(min), Ok(max)) => Condition::VersionRange { min, max },
                    (Err(never), _) | (_, Err(never)) => never,
                });
            }
        }
        if let Some(features) = rule.object("features")? {
            for (name, place, wanted) in features.rest() {
                let Value::Bool(wanted) = wanted else {
                    return Err(format!("{place} is neither true nor false"));
                };
                match Feature::named(&name) {
                    Some(feature) => conditions.push(Condition::Feature(feature, wanted)),
                    // No launch of this launcher has it.
                    None => {
                        let never = unknown(place, &name);
                        if wanted {
                            conditions.push(never);
                        }
                    }
                }
            }
        }
        Ok(Self { allows, conditions })
    }
}

/// A pattern for the version of the system, ready to be tried. Two are the same when their texts are.
#[derive(Debug, Clone)]
struct Pattern(regex::Regex);

impl Pattern {
    /// The pattern as Java reads it: it matches when any part of the text fits. The patterns of Mojang
    /// are as simple as `^10\.`. `None` for one that this launcher does not read.
    fn of(pattern: &str) -> Option<Self> {
        if pattern.len() > LONGEST_PATTERN {
            return None;
        }
        let builder = RegexBuilder::new(pattern)
            .size_limit(LARGEST_PATTERN)
            .build();
        builder.ok().map(Self)
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Eq for Pattern {}

/// The patterns of one file. Each is made ready once, however often the file has it, because that is
/// the costly part, and a file with many of them is refused.
#[derive(Default)]
pub(super) struct Patterns(RefCell<HashMap<String, Option<Pattern>>>);

impl Patterns {
    fn of(&self, pattern: &str) -> Result<Option<Pattern>, Fault> {
        let mut known = self.0.borrow_mut();
        if let Some(ready) = known.get(pattern) {
            return Ok(ready.clone());
        }
        if known.len() == MOST_PATTERNS {
            return Err(format!(
                "one pattern more than the {MOST_PATTERNS} that a file may have"
            ));
        }
        let ready = Pattern::of(pattern);
        known.insert(pattern.to_owned(), ready.clone());
        Ok(ready)
    }
}

/// A version such as "10.0.17134" as its numbers.
fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// Whether a version comes before another one. A part that is missing is a zero.
fn is_below(version: &[u64], other: &[u64]) -> bool {
    let parts = version.len().max(other.len());
    let padded = |version: &[u64]| {
        let mut padded = version.to_vec();
        padded.resize(parts, 0);
        padded
    };
    padded(version) < padded(other)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WINDOWS_11: &str = "10.0.26100";

    fn on(os: Os, arch: Arch, os_version: &str) -> Computer {
        Computer {
            os,
            arch,
            os_version: os_version.to_owned(),
        }
    }

    fn windows() -> Computer {
        on(Os::Windows, Arch::X64, WINDOWS_11)
    }

    /// The rules and what of them was not understood.
    fn rules(rules: Value) -> (Vec<Rule>, Vec<String>) {
        let reading = Reading::new(&[]);
        let read = {
            let mut file = Fields::of(json!({ "rules": rules }), "", &reading).unwrap();
            read(file.list("rules").unwrap(), &reading).unwrap()
        };
        (read, reading.into_notes())
    }

    fn allowed(rules_: Value, on: &Computer, features: &[Feature]) -> bool {
        let (rules, notes) = rules(rules_);
        assert_eq!(notes, [""; 0]);
        allow(&rules, on, features)
    }

    #[test]
    fn without_rules_everything_counts_and_with_rules_only_what_one_allows() {
        assert!(allow(&[], &windows(), &[]));
        assert!(allowed(json!([{ "action": "allow" }]), &windows(), &[]));
        assert!(!allowed(json!([{ "action": "disallow" }]), &windows(), &[]));
        // A rule for another system does not count, and then nothing allows it.
        let for_macos = json!([{ "action": "allow", "os": { "name": "osx" } }]);
        assert!(!allowed(for_macos.clone(), &windows(), &[]));
        assert!(allowed(for_macos, &on(Os::MacOs, Arch::Arm64, "15.2"), &[]));
    }

    #[test]
    fn the_last_rule_that_counts_decides() {
        let not_on_macos = json!([{ "action": "allow" },
            { "action": "disallow", "os": { "name": "osx" } }]);
        assert!(allowed(not_on_macos.clone(), &windows(), &[]));
        assert!(allowed(
            not_on_macos.clone(),
            &on(Os::Linux, Arch::X64, "6.8"),
            &[]
        ));
        assert!(!allowed(
            not_on_macos,
            &on(Os::MacOs, Arch::X64, "14.5"),
            &[]
        ));

        let back_again = json!([{ "action": "disallow", "os": { "name": "windows" } },
            { "action": "allow", "os": { "name": "windows" } }]);
        assert!(allowed(back_again, &windows(), &[]));
    }

    #[test]
    fn a_rule_can_ask_for_the_architecture() {
        let on_32_bits = json!([{ "action": "allow", "os": { "arch": "x86" } }]);
        assert!(allowed(
            on_32_bits.clone(),
            &on(Os::Windows, Arch::X86, WINDOWS_11),
            &[]
        ));
        assert!(!allowed(on_32_bits.clone(), &windows(), &[]));
        assert!(!allowed(
            on_32_bits,
            &on(Os::Windows, Arch::Arm64, WINDOWS_11),
            &[]
        ));

        let both = json!([{ "action": "allow", "os": { "name": "linux", "arch": "aarch64" } }]);
        assert!(allowed(
            both.clone(),
            &on(Os::Linux, Arch::Arm64, "6.8"),
            &[]
        ));
        assert!(!allowed(
            both.clone(),
            &on(Os::Linux, Arch::X64, "6.8"),
            &[]
        ));
        assert!(!allowed(both, &on(Os::MacOs, Arch::Arm64, "15.2"), &[]));
    }

    #[test]
    fn a_rule_can_ask_for_a_version_of_the_system_by_a_pattern() {
        let windows_10 = json!([{ "action": "allow",
            "os": { "name": "windows", "version": "^10\\." } }]);
        // Windows 11 calls itself 10.0 as well.
        assert!(allowed(windows_10.clone(), &windows(), &[]));
        assert!(!allowed(
            windows_10.clone(),
            &on(Os::Windows, Arch::X64, "6.1.7601"),
            &[]
        ));
        assert!(!allowed(
            windows_10,
            &on(Os::MacOs, Arch::X64, "10.15.7"),
            &[]
        ));

        let old_macos = json!([{ "action": "allow",
            "os": { "name": "osx", "version": "^10\\.5\\.\\d$" } }]);
        assert!(allowed(
            old_macos.clone(),
            &on(Os::MacOs, Arch::X64, "10.5.8"),
            &[]
        ));
        assert!(!allowed(
            old_macos,
            &on(Os::MacOs, Arch::X64, "10.15.7"),
            &[]
        ));
    }

    #[test]
    fn a_range_of_versions_begins_at_its_lower_end_and_stops_before_its_upper_end() {
        // As in 26.4.1: one garbage collector from this version of Windows on, another one before it.
        let from = json!([{ "action": "allow",
            "os": { "name": "windows", "versionRange": { "min": "10.0.17134" } } }]);
        let before = json!([{ "action": "allow",
            "os": { "name": "windows", "versionRange": { "max": "10.0.17134" } } }]);
        for (version, is_from) in [
            ("10.0.26100", true),
            ("10.0.17134", true),
            ("10.0.17134.1", true),
            ("10.0.17133", false),
            // By numbers, not by letters: 9200 is less than 17134.
            ("10.0.9200", false),
            ("6.3.9600", false),
            ("10", false),
            ("11", true),
        ] {
            let computer = on(Os::Windows, Arch::X64, version);
            assert_eq!(allowed(from.clone(), &computer, &[]), is_from, "{version}");
            assert_eq!(
                allowed(before.clone(), &computer, &[]),
                !is_from,
                "{version}"
            );
        }

        // A part that is missing is a zero, on either side.
        let from_three_parts = json!([{ "action": "allow",
            "os": { "versionRange": { "min": "10.0.0" } } }]);
        let before_two_parts = json!([{ "action": "allow",
            "os": { "versionRange": { "max": "10.0" } } }]);
        let short = on(Os::Windows, Arch::X64, "10.0");
        let long = on(Os::Windows, Arch::X64, "10.0.0");
        assert!(allowed(from_three_parts, &short, &[]));
        assert!(!allowed(before_two_parts.clone(), &long, &[]));
        assert!(!allowed(before_two_parts, &short, &[]));

        let between = json!([{ "action": "allow",
            "os": { "versionRange": { "min": "10.0", "max": "10.1" } } }]);
        assert!(allowed(between.clone(), &windows(), &[]));
        assert!(!allowed(
            between.clone(),
            &on(Os::Windows, Arch::X64, "10.1"),
            &[]
        ));
        // A system whose version is no row of numbers is in no range.
        assert!(!allowed(
            between,
            &on(Os::Linux, Arch::X64, "Rolling Release"),
            &[]
        ));
    }

    #[test]
    fn a_rule_can_ask_for_a_feature_of_the_launch_or_for_its_absence() {
        let demo = json!([{ "action": "allow", "features": { "is_demo_user": true } }]);
        assert!(!allowed(demo.clone(), &windows(), &[]));
        assert!(allowed(demo.clone(), &windows(), &[Feature::DemoUser]));
        assert!(!allowed(demo, &windows(), &[Feature::CustomResolution]));

        let no_demo = json!([{ "action": "allow", "features": { "is_demo_user": false } }]);
        assert!(allowed(no_demo.clone(), &windows(), &[]));
        assert!(!allowed(no_demo, &windows(), &[Feature::DemoUser]));

        let two = json!([{ "action": "allow",
            "features": { "has_custom_resolution": true, "is_quick_play_realms": true } }]);
        assert!(!allowed(
            two.clone(),
            &windows(),
            &[Feature::CustomResolution]
        ));
        assert!(allowed(
            two,
            &windows(),
            &[Feature::QuickPlayRealms, Feature::CustomResolution]
        ));
    }

    #[test]
    fn every_feature_of_mojang_has_its_name() {
        for (name, feature) in [
            ("is_demo_user", Feature::DemoUser),
            ("has_custom_resolution", Feature::CustomResolution),
            ("has_quick_plays_support", Feature::QuickPlaysSupport),
            ("is_quick_play_singleplayer", Feature::QuickPlaySingleplayer),
            ("is_quick_play_multiplayer", Feature::QuickPlayMultiplayer),
            ("is_quick_play_realms", Feature::QuickPlayRealms),
        ] {
            let rule = json!([{ "action": "allow", "features": { name: true } }]);
            assert!(allowed(rule.clone(), &windows(), &[feature]), "{name}");
            assert!(!allowed(rule, &windows(), &[]), "{name}");
        }
    }

    #[test]
    fn what_a_rule_says_that_is_not_understood_is_noted_and_counts_nowhere() {
        for (rule, note) in [
            (
                json!({ "action": "allow", "os": { "name": "solaris" } }),
                "rules[0].os.name: \"solaris\"",
            ),
            (
                json!({ "action": "allow", "os": { "arch": "riscv" } }),
                "rules[0].os.arch: \"riscv\"",
            ),
            (
                json!({ "action": "allow", "os": { "version": "(?=10)" } }),
                "rules[0].os.version: \"(?=10)\"",
            ),
            (
                json!({ "action": "allow", "os": { "versionRange": { "min": "ten" } } }),
                "rules[0].os.versionRange.min: \"ten\"",
            ),
            (
                json!({ "action": "allow", "os": { "versionRange": { "max": "10.x" } } }),
                "rules[0].os.versionRange.max: \"10.x\"",
            ),
            (
                json!({ "action": "allow", "features": { "is_hardcore": true } }),
                "rules[0].features.is_hardcore: \"is_hardcore\"",
            ),
            (json!({ "action": "prefer" }), "rules[0].action: \"prefer\""),
            (json!({ "action": "deny" }), "rules[0].action: \"deny\""),
        ] {
            let (rules, notes) = rules(json!([rule]));
            assert_eq!(notes, [note]);
            for computer in [
                windows(),
                on(Os::MacOs, Arch::Arm64, "15.2"),
                on(Os::Linux, Arch::X86, "6.8"),
            ] {
                assert!(!allow(&rules, &computer, &[]), "{note}");
            }
        }
    }

    #[test]
    fn a_range_of_which_neither_end_is_understood_holds_nowhere() {
        let (rules, notes) = rules(json!([{ "action": "allow",
            "os": { "versionRange": { "min": "ten", "max": "eleven" } } }]));

        assert_eq!(
            notes,
            [
                "rules[0].os.versionRange.max: \"eleven\"",
                "rules[0].os.versionRange.min: \"ten\""
            ]
        );
        assert!(!allow(&rules, &windows(), &[]));
    }

    #[test]
    fn a_rule_that_is_not_understood_leaves_the_decision_to_the_rules_before_it() {
        // It counts nowhere, which is not the same as forbidding everywhere.
        let (rules, notes) = rules(json!([{ "action": "allow" }, { "action": "prefer" }]));

        assert_eq!(notes, ["rules[1].action: \"prefer\""]);
        assert!(allow(&rules, &windows(), &[]));
    }

    #[test]
    fn an_architecture_has_the_names_that_java_gives_it() {
        for (name, arch) in [
            ("x86", Arch::X86),
            ("x86_64", Arch::X64),
            ("amd64", Arch::X64),
            ("arm64", Arch::Arm64),
            ("aarch64", Arch::Arm64),
        ] {
            let rules = json!([{ "action": "allow", "os": { "arch": name } }]);
            for on_this in [Arch::X86, Arch::X64, Arch::Arm64] {
                let computer = on(Os::Linux, on_this, "6.8");
                assert_eq!(
                    allowed(rules.clone(), &computer, &[]),
                    on_this == arch,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn a_feature_that_is_not_known_is_one_that_no_launch_has() {
        let (rules, notes) =
            rules(json!([{ "action": "allow", "features": { "is_hardcore": false } }]));

        assert_eq!(notes, ["rules[0].features.is_hardcore: \"is_hardcore\""]);
        assert!(allow(&rules, &windows(), &[]));
    }

    #[test]
    fn a_member_that_is_not_known_is_noted_and_the_rest_of_the_rule_counts() {
        let (rules, notes) = rules(json!([{ "action": "allow", "since": 3,
            "os": { "name": "windows", "edition": "home", "versionRange": { "step": 1 } } }]));

        assert_eq!(
            notes,
            [
                "rules[0].os.edition",
                "rules[0].os.versionRange.step",
                "rules[0].since"
            ]
        );
        assert!(allow(&rules, &windows(), &[]));
        assert!(!allow(&rules, &on(Os::Linux, Arch::X64, "6.8"), &[]));
    }

    #[test]
    fn a_rule_of_the_wrong_shape_is_a_fault() {
        for (rule, fault) in [
            (json!("allow"), "rules[0] is no object"),
            (json!({}), "rules[0].action is missing"),
            (json!({ "action": 1 }), "rules[0].action is no text"),
            (
                json!({ "action": "allow", "os": "windows" }),
                "rules[0].os is no object",
            ),
            (
                json!({ "action": "allow", "os": { "versionRange": "10" } }),
                "rules[0].os.versionRange is no object",
            ),
            (
                json!({ "action": "allow", "features": { "is_demo_user": "yes" } }),
                "rules[0].features.is_demo_user is neither true nor false",
            ),
        ] {
            let reading = Reading::new(&[]);
            let mut file = Fields::of(json!({ "rules": [rule] }), "", &reading).unwrap();
            let read = read(file.list("rules").unwrap(), &reading);
            assert_eq!(read.unwrap_err(), fault);
        }
    }

    #[test]
    fn a_pattern_is_made_ready_once_and_a_file_has_few_of_them() {
        let with = |pattern: String| json!({ "action": "allow", "os": { "version": pattern } });
        // The two that Mojang has, a thousand times.
        let mojangs = (0..1000).map(|at| with([r"^10\.", r"^10\.5\.\d$"][at % 2].to_owned()));
        let (read, notes) = rules(Value::Array(mojangs.collect()));
        assert_eq!((read.len(), notes), (1000, vec![]));
        assert!(allow(
            &read[..1],
            &on(Os::Windows, Arch::X64, "10.0.26100"),
            &[]
        ));
        assert!(allow(&read[1..2], &on(Os::MacOs, Arch::X64, "10.5.8"), &[]));
        assert!(!allow(
            &read[1..2],
            &on(Os::MacOs, Arch::X64, "10.15.7"),
            &[]
        ));

        let different = |count: usize| (0..count).map(|at| with(format!(r"^{at}\.")));
        // As many as a file may have, and each of them once more: only the different ones count.
        let twice = different(16).chain(different(16));
        let reading = Reading::new(&[]);
        let mut file =
            Fields::of(json!({ "rules": twice.collect::<Vec<_>>() }), "", &reading).unwrap();
        let read = super::read(file.list("rules").unwrap(), &reading).unwrap();
        assert_eq!(read.len(), 32);

        let reading = Reading::new(&[]);
        let mut file = Fields::of(
            json!({ "rules": different(17).collect::<Vec<_>>() }),
            "",
            &reading,
        )
        .unwrap();
        assert_eq!(
            super::read(file.list("rules").unwrap(), &reading).unwrap_err(),
            "rules[16].os.version: one pattern more than the 16 that a file may have"
        );

        // One that this launcher does not read was tried as well, so it counts like the others.
        let unreadable: Vec<_> = (0..17).map(|at| with(format!("(?={at})"))).collect();
        let reading = Reading::new(&[]);
        let mut file = Fields::of(json!({ "rules": unreadable }), "", &reading).unwrap();
        assert_eq!(
            super::read(file.list("rules").unwrap(), &reading).unwrap_err(),
            "rules[16].os.version: one pattern more than the 16 that a file may have"
        );
    }

    /// Two descriptions are compared with their rules, and a pattern has no comparison of its own.
    #[test]
    fn two_rules_are_the_same_when_their_patterns_have_the_same_text() {
        let with = |pattern: &str| {
            let rule = json!([{ "action": "allow", "os": { "version": pattern } }]);
            rules(rule).0
        };

        assert_eq!(with(r"^10\."), with(r"^10\."));
        assert_ne!(with(r"^10\."), with(r"^10\.5\.\d$"));
    }

    #[test]
    fn a_pattern_that_is_too_large_when_it_is_made_ready_is_not_tried() {
        let (rules, notes) = rules(json!([{ "action": "allow", "os": { "version": r"\w{20}" } }]));

        assert_eq!(notes, [r#"rules[0].os.version: "\\w{20}""#]);
        assert!(!allow(
            &rules,
            &on(Os::Windows, Arch::X64, &"a".repeat(20)),
            &[]
        ));
    }

    #[test]
    fn a_pattern_that_is_too_long_is_not_tried() {
        let longest = "1".repeat(100);
        let (rules_, notes) = rules(json!([{ "action": "allow", "os": { "version": longest } }]));

        assert_eq!(notes, [""; 0]);
        assert!(allow(&rules_, &on(Os::Windows, Arch::X64, &longest), &[]));

        let long = "1".repeat(101);
        let (rules, notes) = rules(json!([{ "action": "allow", "os": { "version": long } }]));

        assert_eq!(notes.len(), 1);
        assert!(!allow(&rules, &on(Os::Windows, Arch::X64, &long), &[]));
    }

    #[test]
    fn this_computer_has_a_version_in_numbers() {
        let this = Computer::this();

        if cfg!(all(windows, target_arch = "x86_64")) {
            assert_eq!((this.os, this.arch), (Os::Windows, Arch::X64));
            let version = numbers(&this.os_version).expect(&this.os_version);
            assert_eq!(version[..2], [10, 0]);
            assert!(version.len() >= 3, "{}", this.os_version);
        }
    }
}
