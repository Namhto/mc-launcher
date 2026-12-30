//! The Java settings of a player. Each place that has them (an instance, a preset, the launcher as a whole)
//! may leave any of them open, and [`resolve`] says what holds for a game and where it comes from. The rules
//! are the table "Java settings" in `docs/knowledge/rules.md`.

pub(crate) mod answer;
mod known;
mod line;

use std::collections::HashSet;

use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;

use crate::text::Text;
pub(crate) use line::{in_one_line, rows};

/// What one place says. Whatever it leaves open is taken from the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct JavaSettings {
    /// The most memory that the game may take.
    #[serde(deserialize_with = "at_least", skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<u32>)]
    pub memory_mb: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gc: Option<Collector>,
    /// Further options of Java, each as the player typed it.
    #[serde(deserialize_with = "or_none", skip_serializing_if = "Vec::is_empty")]
    #[specta(type = Vec<String>)]
    pub extra_args: Vec<String>,
    /// The options of a preset or of the launcher that an instance does without. Only an instance has them.
    #[serde(deserialize_with = "or_none", skip_serializing_if = "Vec::is_empty")]
    #[specta(type = Vec<String>)]
    pub dropped_args: Vec<String>,
}

/// What a file says, with what this launcher does not know beside it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct KeptJava {
    #[serde(flatten)]
    pub settings: JavaSettings,
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

impl KeptJava {
    /// Makes a change. Without any setting there is nothing to keep.
    pub fn change(kept: &mut Option<Self>, change: impl FnOnce(&mut JavaSettings)) {
        let mut java = kept.take().unwrap_or_default();
        change(&mut java.settings);
        *kept = (java != Self::default()).then_some(java);
    }
}

/// A `null` in the file says as little as a missing value.
pub(crate) fn or_none<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(
    from: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// Java refuses to start with none at all. The slider goes no lower than this either.
fn at_least<'de, D: Deserializer<'de>>(from: D) -> Result<Option<u32>, D::Error> {
    let memory: Option<u32> = Option::deserialize(from)?;
    Ok(memory.map(|memory| memory.max(LEAST)))
}

/// How Java frees the memory that the game no longer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Collector {
    /// As Mojang suggests for the version, or else as Java decides.
    Automatic,
    G1,
    Zgc,
}

impl Collector {
    const ALL: [Self; 3] = [Self::Automatic, Self::G1, Self::Zgc];

    /// Whether a Java of this version has it. ZGC was a trial before Java 15, and one that has to be unlocked.
    fn is_in(self, java: u32) -> bool {
        self != Self::Zgc || java >= 15
    }
}

/// The place that a value comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Origin {
    Instance,
    /// The ID of the preset.
    Preset(String),
    /// The default for all instances.
    Launcher,
    /// Nobody has set it, so it is as the version of the game suggests.
    Game,
}

/// A value and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Sourced<T> {
    pub value: T,
    pub origin: Origin,
}

/// One further option, in the order in which Java gets them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ExtraOption {
    pub text: String,
    pub origin: Origin,
    pub fate: Fate,
    /// What it does, when the launcher knows it.
    #[specta(type = Option<String>)]
    pub about: Option<Text>,
}

/// What becomes of a further option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    /// Java gets it.
    Used,
    /// The instance does without it.
    Dropped,
    /// The memory has a setting of its own.
    SetAsMemory,
    /// It asks for more memory than the setting allows at all, and Java would not start.
    AboveTheMemory,
    /// The garbage collector was chosen in the setting for it.
    SetAsCollector,
    /// It names a garbage collector, and so does one of a more specific place.
    Replaced,
    /// The launcher or the description of the game says it, and nobody else.
    Owned,
    /// Java would take it for something else, or the option after it for a part of it.
    NotAnOption,
    /// With it, Java does something else and ends.
    EndsJava,
    /// It came with a preset, which can be somebody else's, and it may do more than tune Java.
    NotJustTuning,
    /// The instance does without it, and no other place names it any more.
    DroppedForNothing,
}

/// What holds for the game of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedJava {
    pub memory_mb: Sourced<u32>,
    pub gc: Sourced<Collector>,
    pub extra: Vec<ExtraOption>,
}

/// The garbage collector of an instance, for the list to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Gc {
    /// What is set, for the instance or else in the next place that says something.
    pub set: Sourced<Collector>,
    /// What would be set if the instance said nothing.
    pub inherited: Sourced<Collector>,
    /// What the game gets. It is another one when its Java does not have the one that is set.
    pub used: Collector,
    /// Those that this Java does not have. While nobody knows which Java it is, there is none.
    pub missing: Vec<Collector>,
}

/// The further options of an instance and what Java gets in the end, for the screen about them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JavaOptions {
    pub gc: Gc,
    pub extra: Vec<ExtraOption>,
    /// Which Java it is, when the game is installed.
    pub version: Option<u32>,
    /// What Java gets of all that can be set, in this order.
    pub runs: Vec<Sourced<String>>,
    pub others: Others,
}

/// What the game and the launcher add to the options that can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Others {
    /// So many options.
    Known(u32),
    /// Nobody knows before the game is installed, and what the version suggests is missing as well.
    NotInstalled,
    /// The same, because the description of the version cannot be read.
    Unreadable,
}

/// What the Java of an instance made of its options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JavaTest {
    pub accepts: bool,
    /// For the player: which option is wrong, and what helps.
    #[specta(type = String)]
    pub text: Text,
    /// Whether it starts when the further options are left out. The game can be started like that once.
    pub starts_without: bool,
    /// Whether the slider for the memory helps.
    pub is_memory: bool,
}

/// The places that have Java settings.
pub(crate) struct Layers<'a> {
    pub instance: &'a JavaSettings,
    /// Those of the instance with their IDs, in the order in which they were applied.
    pub presets: &'a [(String, JavaSettings)],
    pub launcher: &'a JavaSettings,
    /// The memory while nobody has set any. It is the launcher that decides it, for this computer.
    pub usual_memory_mb: u32,
    /// The version of the Java that the game gets, when it is known.
    pub java: Option<u32>,
}

/// The garbage collector while nobody has chosen one.
const AS_USUAL: Sourced<Collector> = Sourced {
    value: Collector::Automatic,
    origin: Origin::Game,
};

impl Layers<'_> {
    /// Who asks for which garbage collector, the most specific place first.
    fn collectors(&self) -> impl Iterator<Item = Sourced<Collector>> {
        let of = |gc: Option<Collector>, origin| gc.map(|value| Sourced { value, origin });
        let presets = self.presets.iter();
        let presets = presets.map(move |(id, one)| of(one.gc, Origin::Preset(id.clone())));
        std::iter::once(of(self.instance.gc, Origin::Instance))
            .chain(presets)
            .chain([of(self.launcher.gc, Origin::Launcher)])
            .flatten()
    }

    /// The first that the Java of the game has. With one that it does not have, the game would not start.
    fn collector(&self) -> Sourced<Collector> {
        let mut all = self.collectors();
        all.find(|one| self.has(one.value)).unwrap_or(AS_USUAL)
    }

    fn has(&self, gc: Collector) -> bool {
        self.java.is_none_or(|java| gc.is_in(java))
    }

    /// What there is to choose from.
    pub fn gc(&self) -> Gc {
        let set = |layers: &Layers| layers.collectors().next().unwrap_or(AS_USUAL);
        let nothing = JavaSettings::default();
        let without = Layers {
            instance: &nothing,
            ..*self
        };
        let missing = Collector::ALL.into_iter().filter(|&one| !self.has(one));
        Gc {
            set: set(self),
            inherited: set(&without),
            used: self.collector().value,
            missing: missing.collect(),
        }
    }
}

/// What an instance will follow of a preset once it is the last one that was applied to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Followed {
    /// Whether the preset says anything about Java. The instance can have all of it from elsewhere.
    pub is_said: bool,
    pub memory_mb: Option<u32>,
    pub gc: Option<Collector>,
    /// How many of its further options hold.
    pub count: u32,
    /// How many stay off, because they may do more than tune Java.
    pub off: u32,
    /// Those that hold. Another one in the place of one of them is something else to agree to.
    #[serde(skip)]
    pub(crate) options: Vec<String>,
}

impl Followed {
    /// `presets` are those that the instance has already.
    pub(crate) fn of(
        instance: &JavaSettings,
        mut presets: Vec<(String, JavaSettings)>,
        (id, preset): (&str, &JavaSettings),
    ) -> Self {
        presets.push((id.to_owned(), preset.clone()));
        let layers = Layers {
            instance,
            presets: &presets,
            // Whatever is set for every instance gives way to a preset.
            launcher: &JavaSettings::default(),
            usual_memory_mb: u32::MAX,
            java: None,
        };
        let ResolvedJava {
            memory_mb,
            gc,
            extra,
        } = resolve(&layers, &[]);
        let is_its = |origin: &Origin| matches!(origin, Origin::Preset(of) if of == id);
        let count = |fate: Fate| {
            let some = extra
                .iter()
                .filter(|one| one.fate == fate && is_its(&one.origin));
            some.count().try_into().unwrap_or(u32::MAX)
        };
        Self {
            is_said: *preset != JavaSettings::default(),
            memory_mb: is_its(&memory_mb.origin).then_some(memory_mb.value),
            gc: is_its(&gc.origin).then_some(gc.value),
            count: count(Fate::Used),
            off: count(Fate::NotJustTuning),
            options: extra
                .iter()
                .filter(|one| one.fate == Fate::Used && is_its(&one.origin))
                .map(|one| one.text.clone())
                .collect(),
        }
    }
}

/// Says what holds. `owned` are the options that the launcher gives Java by itself.
pub(crate) fn resolve(layers: &Layers, owned: &[String]) -> ResolvedJava {
    let Layers {
        instance,
        presets,
        launcher,
        usual_memory_mb,
        ..
    } = layers;
    // The most memory that one of them asks for, and of two that ask for the same the first.
    let mut of_presets = None;
    for (id, preset) in *presets {
        if preset.memory_mb > of_presets.map(|(_, memory)| memory) {
            of_presets = preset.memory_mb.map(|memory| (id.as_str(), memory));
        }
    }
    let memory_mb = first(instance.memory_mb, of_presets, launcher.memory_mb).unwrap_or(Sourced {
        value: *usual_memory_mb,
        origin: Origin::Launcher,
    });
    let gc = layers.collector();

    let of_presets = presets
        .iter()
        .map(|(id, preset)| (Origin::Preset(id.clone()), preset));
    let mut extra: Vec<ExtraOption> = std::iter::once((Origin::Launcher, *launcher))
        .chain(of_presets)
        .chain([(Origin::Instance, *instance)])
        .flat_map(|(origin, layer)| {
            let options = layer.extra_args.iter();
            options.map(move |text| (origin.clone(), text.trim().to_owned()))
        })
        .map(|(origin, text)| {
            let is_dropped = origin != Origin::Instance
                && instance.dropped_args.iter().any(|one| one.trim() == text);
            let fate = match is_dropped {
                true => Fate::Dropped,
                false => fate_of(&text, gc.value, memory_mb.value, owned),
            };
            let is_from_a_preset = matches!(origin, Origin::Preset(_));
            let fate = match fate {
                Fate::Used if is_from_a_preset && !known::only_tunes(&text) => Fate::NotJustTuning,
                fate => fate,
            };
            let about = known::about(&text);
            ExtraOption {
                text,
                origin,
                fate,
                about,
            }
        })
        .collect();
    // Both lists can come from a stranger, and be long.
    let inherited = extra.iter().filter(|one| one.origin != Origin::Instance);
    let inherited: HashSet<&str> = inherited.map(|one| one.text.as_str()).collect();
    let dropped = instance.dropped_args.iter().map(|one| one.trim());
    let in_vain: Vec<_> = dropped.filter(|one| !inherited.contains(one)).collect();
    // Of two collectors Java does not take the last one, it refuses to start.
    let names_one = |one: &ExtraOption| one.fate == Fate::Used && chooses_a_collector(&one.text);
    if let Some(last) = extra.iter().rposition(names_one) {
        let place = extra[last].origin.clone();
        for one in &mut extra[..last] {
            if names_one(one) && one.origin != place {
                one.fate = Fate::Replaced;
            }
        }
    }
    // The player can take each of them away.
    extra.extend(in_vain.into_iter().map(|one| ExtraOption {
        text: one.to_owned(),
        origin: Origin::Instance,
        fate: Fate::DroppedForNothing,
        about: None,
    }));
    ResolvedJava {
        memory_mb,
        gc,
        extra,
    }
}

/// The value of the first place that has one.
fn first<T>(
    instance: Option<T>,
    preset: Option<(&str, T)>,
    launcher: Option<T>,
) -> Option<Sourced<T>> {
    let preset = preset.map(|(id, value)| (value, Origin::Preset(id.to_owned())));
    let found = instance
        .map(|value| (value, Origin::Instance))
        .or(preset)
        .or_else(|| launcher.map(|value| (value, Origin::Launcher)));
    found.map(|(value, origin)| Sourced { value, origin })
}

fn fate_of(option: &str, gc: Collector, memory_mb: u32, owned: &[String]) -> Fate {
    let key = key_of(option);
    // Java takes a word without a hyphen for the class to start, and `@file` for more options.
    if !option.starts_with('-') || (TAKES_THE_NEXT.contains(&option)) {
        Fate::NotAnOption
    } else if ENDS_JAVA.contains(&option) {
        Fate::EndsJava
    } else if OWNED.contains(&key)
        || !ADDS_UP.contains(&key) && owned.iter().any(|one| key_of(one) == key)
    {
        Fate::Owned
    } else if has_a_space_in_its_name(option) {
        Fate::NotAnOption
    } else if sets_the_memory(option) {
        Fate::SetAsMemory
    } else if bytes_of(option).is_some_and(|bytes| bytes > u64::from(memory_mb) << 20) {
        Fate::AboveTheMemory
    } else if sets_the_collector(option) && gc != Collector::Automatic {
        // The list has not every collector, so without a choice in it any can be named here.
        Fate::SetAsCollector
    } else {
        Fate::Used
    }
}

/// What the launcher decides, whether a description names it or not: where the classes and the native code
/// are, what is started, in which folder the game runs, and where a crash of Java is written down.
const OWNED: [&str; 12] = [
    "-cp",
    "-classpath",
    "--class-path",
    "java.class.path",
    "java.library.path",
    // Where the library of the game for windows and sound looks before it looks there.
    "org.lwjgl.librarypath",
    "user.dir",
    "-jar",
    "-m",
    "--module",
    "--gameDir",
    // The file has the token in it (`launch/crash_file.rs`).
    "ErrorFile",
];

/// With one of these Java starts no game, and says so to nobody.
const ENDS_JAVA: [&str; 16] = [
    "-version",
    "--version",
    "-fullversion",
    "--full-version",
    "-help",
    "--help",
    "-h",
    "-?",
    "-X",
    "--help-extra",
    "--list-modules",
    "--dry-run",
    "--validate-modules",
    "-Xinternalversion",
    // These write a file into the Java that all instances share. The second one does so on Java 8.
    "-Xshare:dump",
    "-XX:+DumpSharedSpaces",
];

/// Java takes every one of these and not the last, so a player adds to what a description says.
const ADDS_UP: [&str; 5] = [
    "--add-modules",
    "--enable-native-access",
    "--add-exports",
    "--add-opens",
    "--add-reads",
];

/// Written without a value, each of these takes the option after it for its value.
const TAKES_THE_NEXT: [&str; 13] = [
    "-p",
    "--module-path",
    "--upgrade-module-path",
    "--add-modules",
    "--limit-modules",
    "--enable-native-access",
    "--add-exports",
    "--add-opens",
    "--add-reads",
    "--patch-module",
    "-d",
    "--describe-module",
    "--source",
];

/// The options of one letter group with their value right behind them.
const WITH_THE_VALUE_BEHIND: [&str; 4] = ["-Xmx", "-Xms", "-Xmn", "-Xss"];

/// What an option is about. Of two with the same key Java listens to the last one.
fn key_of(option: &str) -> &str {
    let value_begins = |c: char| c == '=' || c.is_whitespace();
    let name = option.split(value_begins).next().unwrap_or_default();
    if let Some(property) = name.strip_prefix("-D") {
        property
    } else if let Some(flag) = name.strip_prefix("-XX:") {
        flag.trim_start_matches(['+', '-'])
    } else {
        let mut groups = WITH_THE_VALUE_BEHIND.into_iter();
        groups.find(|group| name.starts_with(group)).unwrap_or(name)
    }
}

fn sets_the_memory(option: &str) -> bool {
    option.starts_with("-mx")
        || matches!(
            key_of(option),
            "-Xmx"
                | "MaxHeapSize"
                | "MaxRAM"
                | "MaxRAMPercentage"
                | "MaxRAMFraction"
                | "ErgoHeapSizeLimit"
        )
}

/// How many bytes of memory the option asks for, of those that Java refuses above the most that it may take.
fn bytes_of(option: &str) -> Option<u64> {
    let forms = [
        "-Xms",
        "-ms",
        "-XX:InitialHeapSize=",
        "-XX:MinHeapSize=",
        "-XX:SoftMaxHeapSize=",
    ];
    let size = forms.iter().find_map(|form| option.strip_prefix(form))?;
    let digits = size.trim_end_matches(|sign: char| sign.is_ascii_alphabetic());
    let shift = match size[digits.len()..].to_ascii_lowercase().as_str() {
        "" => 0,
        "k" => 10,
        "m" => 20,
        "g" => 30,
        "t" => 40,
        _ => return None,
    };
    Some(digits.parse::<u64>().ok()?.saturating_mul(1 << shift))
}

/// Java gets each option as one word and knows none with a space in its name, such as `--add-opens a=b`. Only
/// a property can have any name.
fn has_a_space_in_its_name(option: &str) -> bool {
    let option = option.strip_prefix("-XX:").unwrap_or(option);
    let name = option.split(['=', ':']).next().unwrap_or_default();
    !name.starts_with("-D") && name.contains(char::is_whitespace)
}

/// Whether it switches a collector on or off.
fn sets_the_collector(option: &str) -> bool {
    // Java 8 has these for one that it does not start with beside another.
    if is_incremental(option) || matches!(option, "-Xnoincgc" | "-Xnoconcgc") {
        return true;
    }
    let is_flag = option.starts_with("-XX:");
    let key = key_of(option);
    // Two options say what a collector does when the game asks for it, and have `SystemGC` at the end.
    is_flag && key.starts_with("Use") && key.ends_with("GC") && !key.ends_with("SystemGC")
}

fn chooses_a_collector(option: &str) -> bool {
    is_incremental(option) || option.starts_with("-XX:+") && sets_the_collector(option)
}

fn is_incremental(option: &str) -> bool {
    matches!(option, "-Xincgc" | "-Xconcgc")
}

/// What the slider for the memory goes by, in megabytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    /// What the computer has.
    pub total_mb: u32,
    /// With more than this for the game, too little is left for everything else.
    pub spare_mb: u32,
    /// With less than this the game may not start.
    pub needed_mb: u32,
    /// The ends of the slider.
    pub least_mb: u32,
    pub most_mb: u32,
    /// What holds where nothing else is set: for an instance what its presets and the launcher say, and for
    /// the launcher what is usual on this computer.
    pub inherited: Sourced<u32>,
}

/// Whose memory a slider sets.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum MemoryOf {
    /// The default for all instances.
    Launcher,
    /// One that the player is about to create.
    NewInstance,
    /// The one with this ID.
    Instance(String),
}

const GB: u32 = 1024;

/// The newest release shows its menu with 512 MB and ends before it with 256 (tried with 26.4.1), and a
/// world needs more than the menu.
const NEEDED: u32 = GB;

/// One step below that, so that the player can go there and read why not to.
const LEAST: u32 = GB / 2;

/// The computer needs this much for itself, or half of what it has when that is less.
const FOR_EVERYTHING_ELSE: u32 = 4 * GB;

impl Memory {
    pub(crate) fn new(total_mb: u32, inherited: Sourced<u32>) -> Self {
        // What the system reports is a little less than what is built in.
        let total_mb = in_halves(total_mb).max(GB);
        Self {
            total_mb,
            spare_mb: total_mb - FOR_EVERYTHING_ELSE.min(total_mb / 2),
            needed_mb: NEEDED,
            least_mb: LEAST,
            most_mb: (total_mb / 2).max(16 * GB).min(total_mb),
            inherited,
        }
    }
}

/// To the nearest half gigabyte, which is one step of the slider.
fn in_halves(mb: u32) -> u32 {
    const STEP: u32 = GB / 2;
    (mb.saturating_add(STEP / 2) / STEP).saturating_mul(STEP)
}

/// The memory for a game while nobody has set any: a quarter of what the computer has and at most 4 GB, as
/// Mojang suggests, but enough for the game.
pub(crate) fn usual_memory(total_mb: u32) -> u32 {
    in_halves(total_mb / 4).clamp(2 * GB, 4 * GB)
}

impl ResolvedJava {
    /// The same for a start that does without the further options, wherever they come from.
    pub(crate) fn without_the_further_ones(self) -> Self {
        Self {
            extra: Vec::new(),
            ..self
        }
    }

    /// The options for Java, and who says each. What Mojang suggests for the version comes first and only as far as
    /// nobody has set something else, because Java takes the last one of two that say the same.
    pub(crate) fn runs(&self, suggested: &[String]) -> Vec<Sourced<String>> {
        let used = self.extra.iter().filter(|one| one.fate == Fate::Used);
        let used: Vec<Sourced<String>> = used
            .map(|one| Sourced {
                value: one.text.clone(),
                origin: one.origin.clone(),
            })
            .collect();
        let collector = match self.gc.value {
            Collector::Automatic => None,
            Collector::G1 => Some("-XX:+UseG1GC"),
            Collector::Zgc => Some("-XX:+UseZGC"),
        };
        let has_collector =
            collector.is_some() || used.iter().any(|one| sets_the_collector(&one.value));
        let holds = |option: &&String| {
            !(sets_the_memory(option) || has_collector && sets_the_collector(option))
        };
        let suggested = suggested.iter().filter(holds);
        let mut options: Vec<Sourced<String>> = suggested
            .map(|option| Sourced {
                value: option.clone(),
                origin: Origin::Game,
            })
            .collect();
        options.push(Sourced {
            value: format!("-Xmx{}M", self.memory_mb.value),
            origin: self.memory_mb.origin.clone(),
        });
        options.extend(collector.map(|option| Sourced {
            value: option.to_owned(),
            origin: self.gc.origin.clone(),
        }));
        options.extend(used);
        options
    }

    /// The options alone.
    pub(crate) fn options(&self, suggested: &[String]) -> Vec<String> {
        let runs = self.runs(suggested).into_iter();
        runs.map(|option| option.value).collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// What Mojang suggests for 26.4.1 on Windows, in short.
    const SUGGESTED: [&str; 4] = [
        "-XX:ErgoHeapSizeLimit=4G",
        "-XX:MaxRAMPercentage=25",
        "-XX:+AlwaysPreTouch",
        "-XX:+UseZGC",
    ];

    fn settings(content: serde_json::Value) -> JavaSettings {
        serde_json::from_value(content).unwrap()
    }

    fn texts(options: &[&str]) -> Vec<String> {
        options.iter().map(|&option| option.to_owned()).collect()
    }

    fn resolved(
        instance: &JavaSettings,
        presets: &[(&str, &JavaSettings)],
        launcher: &JavaSettings,
    ) -> ResolvedJava {
        let of = |(id, one): &(&str, &JavaSettings)| ((*id).to_owned(), (*one).clone());
        let layers = Layers {
            instance,
            presets: &presets.iter().map(of).collect::<Vec<_>>(),
            launcher,
            usual_memory_mb: 3584,
            java: None,
        };
        resolve(&layers, &texts(&["-Djna.tmpdir=x", "-Xss1M", "-cp", "y"]))
    }

    /// What becomes of one option of an instance that has nothing else.
    fn fate(option: &str) -> Fate {
        let own = settings(json!({ "extraArgs": [option] }));
        let resolved = resolved(&own, &[], &JavaSettings::default());
        resolved.extra[0].fate
    }

    #[test]
    fn a_value_comes_from_the_first_place_that_sets_it() {
        let nothing = JavaSettings::default();
        let launcher = settings(json!({ "memoryMb": 3072, "gc": "g1" }));
        let preset = settings(json!({ "memoryMb": 4096, "gc": "zgc" }));
        let instance = settings(json!({ "memoryMb": 2048, "gc": "automatic" }));
        let of = |now: ResolvedJava| {
            let (memory, gc) = (now.memory_mb, now.gc);
            assert_eq!(memory.origin, gc.origin);
            (memory.value, gc.value, gc.origin)
        };

        assert_eq!(
            of(resolved(&instance, &[("heavy", &preset)], &launcher)),
            (2048, Collector::Automatic, Origin::Instance)
        );
        assert_eq!(
            of(resolved(&nothing, &[("heavy", &preset)], &launcher)),
            (4096, Collector::Zgc, Origin::Preset("heavy".to_owned()))
        );
        assert_eq!(
            of(resolved(&nothing, &[("empty", &nothing)], &launcher)),
            (3072, Collector::G1, Origin::Launcher)
        );
        // Nobody has set any: the launcher knows how much is usual, and the game how it frees it.
        let now = resolved(&nothing, &[], &nothing);
        assert_eq!(
            (now.memory_mb.value, now.memory_mb.origin),
            (3584, Origin::Launcher)
        );
        assert_eq!(
            (now.gc.value, now.gc.origin),
            (Collector::Automatic, Origin::Game)
        );

        // Each value for itself.
        let instance = settings(json!({ "gc": "zgc" }));
        let both = resolved(&instance, &[], &launcher);
        assert_eq!(both.memory_mb.origin, Origin::Launcher);
        assert_eq!(both.gc.origin, Origin::Instance);
    }

    #[test]
    fn of_several_presets_the_highest_memory_and_the_first_collector_hold() {
        let nothing = JavaSettings::default();
        let light = settings(json!({ "memoryMb": 2048 }));
        let heavy = settings(json!({ "memoryMb": 8192, "gc": "g1" }));
        let other = settings(json!({ "memoryMb": 8192, "gc": "zgc" }));
        let presets = [
            ("empty", &nothing),
            ("light", &light),
            ("heavy", &heavy),
            ("other", &other),
        ];

        let now = resolved(&nothing, &presets, &light);

        assert_eq!(now.memory_mb.value, 8192);
        assert_eq!(now.memory_mb.origin, Origin::Preset("heavy".to_owned()));
        assert_eq!(now.gc.value, Collector::G1);
        assert_eq!(now.gc.origin, Origin::Preset("heavy".to_owned()));
    }

    #[test]
    fn a_collector_that_the_java_of_the_game_does_not_have_gives_way_to_the_next_one() {
        let zgc = settings(json!({ "gc": "zgc", "memoryMb": 2048 }));
        let g1 = settings(json!({ "gc": "g1" }));
        let nothing = JavaSettings::default();
        let with =
            |instance: &JavaSettings, preset: &JavaSettings, launcher: &JavaSettings, java| {
                let layers = Layers {
                    instance,
                    presets: &[("heavy".to_owned(), preset.clone())],
                    launcher,
                    usual_memory_mb: 3584,
                    java,
                };
                (layers.gc(), resolve(&layers, &[]))
            };
        let (automatic, zgc_itself) = (Collector::Automatic, Collector::Zgc);

        // Its own choice, on a Java that has it, on one that has not, and before anybody knows which it is.
        for (java, used, missing) in [
            (Some(25), zgc_itself, &[][..]),
            (Some(15), zgc_itself, &[]),
            (Some(8), automatic, &[zgc_itself]),
            (None, zgc_itself, &[]),
        ] {
            let (gc, now) = with(&zgc, &nothing, &nothing, java);
            assert_eq!(
                (gc.set.value, gc.set.origin),
                (zgc_itself, Origin::Instance)
            );
            assert_eq!(gc.inherited, AS_USUAL);
            assert_eq!((gc.used, &gc.missing[..]), (used, missing), "{java:?}");
            assert_eq!(now.gc.value, used);
            let has_it = now.options(&[]).contains(&"-XX:+UseZGC".to_owned());
            assert_eq!(has_it, used == zgc_itself);
            // The memory of the same place holds all the same.
            assert_eq!(now.memory_mb.value, 2048);
        }
        // One of a preset or of the launcher reaches an instance with an old Java as well.
        let (gc, now) = with(&nothing, &zgc, &g1, Some(8));
        let of_the_preset = Sourced {
            value: zgc_itself,
            origin: Origin::Preset("heavy".to_owned()),
        };
        assert_eq!(gc.set, of_the_preset);
        assert_eq!(gc.inherited, of_the_preset);
        assert_eq!(gc.used, Collector::G1);
        assert_eq!(now.gc.origin, Origin::Launcher);
        // What does not hold anyway changes nothing.
        let (gc, _) = with(&g1, &zgc, &nothing, Some(8));
        assert_eq!((gc.set.value, gc.used), (Collector::G1, Collector::G1));
        assert_eq!(gc.inherited, of_the_preset);
    }

    #[test]
    fn extra_options_are_joined_and_an_instance_can_drop_an_inherited_one() {
        let launcher = settings(json!({ "extraArgs": ["-Da=1", "-Db=1"] }));
        let one = settings(json!({ "extraArgs": ["-XX:+DisableExplicitGC"] }));
        let two = settings(json!({ "extraArgs": ["-server", "-XX:ParallelGCThreads=4"] }));
        let instance = settings(json!({
            "extraArgs": [" -Da=3 ", "-XX:ParallelGCThreads=4"], "droppedArgs": ["-Db=1", "-XX:ParallelGCThreads=4", "-Dgone"],
        }));

        let now = resolved(&instance, &[("one", &one), ("two", &two)], &launcher);

        let of = |id: &str| Origin::Preset(id.to_owned());
        let extra = now.extra.iter();
        let extra: Vec<_> = extra
            .map(|one| (one.text.as_str(), one.origin.clone(), one.fate))
            .collect();
        assert_eq!(
            extra,
            [
                ("-Da=1", Origin::Launcher, Fate::Used),
                ("-Db=1", Origin::Launcher, Fate::Dropped),
                ("-XX:+DisableExplicitGC", of("one"), Fate::Used),
                ("-server", of("two"), Fate::Used),
                ("-XX:ParallelGCThreads=4", of("two"), Fate::Dropped),
                ("-Da=3", Origin::Instance, Fate::Used),
                // What it drops is only what it inherits.
                ("-XX:ParallelGCThreads=4", Origin::Instance, Fate::Used),
                ("-Dgone", Origin::Instance, Fate::DroppedForNothing),
            ]
        );
        // The most specific one last, which is the one that Java listens to.
        assert_eq!(
            now.options(&[]),
            [
                "-Xmx3584M",
                "-Da=1",
                "-XX:+DisableExplicitGC",
                "-server",
                "-Da=3",
                "-XX:ParallelGCThreads=4"
            ]
        );
    }

    #[test]
    fn nobody_overrides_what_the_launcher_owns() {
        for option in [
            "-cp",
            "-classpath",
            "--class-path=C:/mine",
            "-cp C:/mine",
            "-Djava.class.path=C:/mine",
            "-Djava.library.path=C:/mine",
            "-Dorg.lwjgl.librarypath=C:/mine",
            "-XX:ErrorFile=C:/mine.log",
            "-Duser.dir=C:/mine",
            "--gameDir C:/mine",
            "-jar",
            "-jar mine.jar",
            "--module=mine",
            "-m",
            // As the description of the game says them.
            "-Djna.tmpdir=C:/mine",
            "-Xss512k",
        ] {
            assert_eq!(fate(option), Fate::Owned, "{option}");
        }
        for option in [
            "",
            "net.minecraft.Mine",
            "@C:/mine.txt",
            "--add-opens",
            "-p",
            "--source",
            "--add-opens java.base/java.lang=ALL-UNNAMED",
            "-p C:/mine",
            "-XX:+UseStringDeduplication -XX:+AlwaysPreTouch",
        ] {
            assert_eq!(fate(option), Fate::NotAnOption, "{option}");
        }
        for option in [
            "-version",
            "--help",
            "-X",
            "-Xshare:dump",
            "-XX:+DumpSharedSpaces",
        ] {
            assert_eq!(fate(option), Fate::EndsJava, "{option}");
        }
        // This one goes on.
        assert_eq!(fate("-showversion"), Fate::Used);
        for option in [
            "-Dfile.encoding=UTF-8",
            "-Dmy name=1",
            "-Djava.library.pathology=1",
            "-Xms1G",
            "-XX:+UseStringDeduplication",
            "--add-opens=java.base/java.lang=ALL-UNNAMED",
            "-javaagent:C:/my folder/mine.jar",
            "-XX:OnError=echo it broke",
            "-XX:+UseMaximumCompactionOnSystemGC",
        ] {
            assert_eq!(fate(option), Fate::Used, "{option}");
        }
        // Whichever place it is from.
        let bad = settings(json!({ "extraArgs": ["-cp", "-Djava.library.path=C:/mine"] }));
        let now = resolved(&bad, &[("bad", &bad)], &bad);
        assert_eq!(now.extra.len(), 6);
        assert_eq!(now.options(&[]), ["-Xmx3584M"]);
    }

    #[test]
    fn an_option_of_a_preset_holds_only_when_it_is_known_to_tune_java() {
        let options = json!({ "extraArgs": ["-javaagent:C:/a.jar", "-XX:+AlwaysPreTouch", "-Dmine=1", "-cp"] });
        let options = settings(options);
        let nothing = JavaSettings::default();
        let fates =
            |now: &ResolvedJava| -> Vec<Fate> { now.extra.iter().map(|one| one.fate).collect() };

        let now = resolved(&nothing, &[("strange", &options)], &nothing);

        use Fate::{DroppedForNothing, NotJustTuning, Owned, Used};
        assert_eq!(fates(&now), [NotJustTuning, Used, NotJustTuning, Owned]);
        assert_eq!(now.options(&[]), ["-Xmx3584M", "-XX:+AlwaysPreTouch"]);
        // What the player wants for the instance itself, or for all of them, is theirs to decide.
        for now in [
            resolved(&options, &[], &nothing),
            resolved(&nothing, &[], &options),
        ] {
            assert_eq!(fates(&now), [Used, Used, Used, Owned]);
        }
        let own = settings(json!({ "extraArgs": ["-Dmine=1"] }));
        let now = resolved(&own, &[("strange", &options)], &nothing);
        assert_eq!(fates(&now)[4..], [Used]);
        assert_eq!(now.options(&[])[2..], ["-Dmine=1"]);

        // What nobody names any more can be seen, and so taken away.
        let own = settings(json!({ "droppedArgs": ["-XX:+AlwaysPreTouch"] }));
        assert_eq!(
            fates(&resolved(&own, &[("strange", &options)], &nothing))[1..2],
            [Fate::Dropped]
        );
        let now = resolved(&own, &[], &nothing);
        assert_eq!(fates(&now), [DroppedForNothing]);
        assert_eq!(now.options(&[]), ["-Xmx3584M"]);
    }

    #[test]
    fn the_memory_and_a_chosen_collector_are_set_in_one_place() {
        for option in [
            "-Xmx6G",
            "-mx6G",
            "-XX:MaxHeapSize=6G",
            "-XX:MaxRAMPercentage=50",
        ] {
            assert_eq!(fate(option), Fate::SetAsMemory, "{option}");
        }
        let own = |gc: Option<&str>| {
            let own = json!({ "gc": gc, "extraArgs": ["-XX:+UseShenandoahGC"] });
            let own = resolved(&settings(own), &[], &JavaSettings::default());
            (own.extra[0].fate, own.options(&texts(&SUGGESTED)))
        };

        let short = settings(json!({ "gc": "g1", "extraArgs": ["-Xincgc", "-Xnoincgc"] }));
        let now = resolved(&short, &[], &JavaSettings::default());
        assert!(now.extra.iter().all(|one| one.fate == Fate::SetAsCollector));

        let (fate, options) = own(Some("g1"));
        assert_eq!(fate, Fate::SetAsCollector);
        let memory = "-Xmx3584M";
        assert_eq!(options, ["-XX:+AlwaysPreTouch", memory, "-XX:+UseG1GC"]);
        // Two collectors would keep Java from starting.
        for nothing in [None, Some("automatic")] {
            let (fate, options) = own(nothing);
            assert_eq!(fate, Fate::Used);
            assert_eq!(
                options,
                ["-XX:+AlwaysPreTouch", memory, "-XX:+UseShenandoahGC"]
            );
        }
    }

    #[test]
    fn an_option_that_wants_more_at_the_start_than_there_is_does_not_keep_java_from_starting() {
        // 3584 MB are set.
        for option in [
            "-Xms4G",
            "-Xms3585m",
            "-ms1T",
            "-XX:InitialHeapSize=4g",
            "-XX:MinHeapSize=3758096385",
            "-XX:SoftMaxHeapSize=6G",
            "-Xms99999999999999999G",
        ] {
            assert_eq!(fate(option), Fate::AboveTheMemory, "{option}");
        }
        for option in [
            "-Xms3584M",
            "-Xms1g",
            "-Xms512",
            "-XX:InitialHeapSize=0",
            "-Xmsmuch",
            "-Xms1é",
        ] {
            assert_eq!(fate(option), Fate::Used, "{option}");
        }
        // As the slider moves, so does it.
        let own = settings(json!({ "memoryMb": 8192, "extraArgs": ["-Xms4G"] }));
        let now = resolved(&own, &[], &JavaSettings::default());
        assert_eq!(now.options(&[]), ["-Xmx8192M", "-Xms4G"]);
    }

    #[test]
    fn every_option_that_runs_says_who_set_it() {
        let launcher = settings(json!({ "extraArgs": ["-Da=1"], "gc": "g1" }));
        let own = settings(json!({ "memoryMb": 2048, "extraArgs": ["-Db=1", "-Xmx1G"] }));

        let now = resolved(&own, &[], &launcher);

        let runs = now.runs(&texts(&SUGGESTED)).into_iter();
        let runs: Vec<_> = runs.map(|one| (one.value, one.origin)).collect();
        let is = |option: &str, origin| (option.to_owned(), origin);
        assert_eq!(
            runs,
            [
                is("-XX:+AlwaysPreTouch", Origin::Game),
                is("-Xmx2048M", Origin::Instance),
                is("-XX:+UseG1GC", Origin::Launcher),
                is("-Da=1", Origin::Launcher),
                is("-Db=1", Origin::Instance),
            ]
        );
    }

    #[test]
    fn an_instance_follows_only_what_it_has_from_nowhere_else() {
        let heavy = settings(json!({
            "memoryMb": 6144, "gc": "zgc", "extraArgs": ["-server", "-javaagent:C:/a.jar", "-Xss4M"],
        }));
        let of = |instance: serde_json::Value, others: Vec<(String, JavaSettings)>| {
            Followed::of(&settings(instance), others, ("heavy", &heavy))
        };
        let all = Followed {
            is_said: true,
            memory_mb: Some(6144),
            gc: Some(Collector::Zgc),
            count: 2,
            off: 1,
            options: vec!["-server".into(), "-Xss4M".into()],
        };
        assert_eq!(of(json!({}), vec![]), all);
        let own = json!({ "memoryMb": 3072, "gc": "g1", "droppedArgs": ["-Xss4M"] });
        let (memory_mb, gc) = (None, None);
        assert_eq!(
            of(own, vec![]),
            Followed {
                memory_mb,
                gc,
                count: 1,
                options: vec!["-server".into()],
                ..all.clone()
            }
        );
        // The most memory holds, and the first garbage collector.
        let other = settings(json!({ "memoryMb": 8192, "gc": "g1" }));
        let others = vec![("other".to_owned(), other)];
        assert_eq!(
            of(json!({}), others),
            Followed {
                memory_mb,
                gc,
                ..all
            }
        );
        let nothing = Followed::of(&heavy, vec![], ("none", &JavaSettings::default()));
        assert_eq!(nothing, Followed::default());
    }

    #[test]
    fn of_two_collectors_the_one_of_the_most_specific_place_holds() {
        let one = |option: &str| settings(json!({ "extraArgs": [option, "-Da=1"] }));
        let launcher = one("-XX:+UseShenandoahGC");
        let preset = settings(json!({ "extraArgs": ["-XX:+UseParallelGC"] }));
        let fates = |now: &ResolvedJava| -> Vec<Fate> {
            let named = now.extra.iter().filter(|one| one.text != "-Da=1");
            named.map(|one| one.fate).collect()
        };

        let own = one("-XX:+UseZGC");
        let now = resolved(&own, &[("p", &preset)], &launcher);
        assert_eq!(fates(&now), [Fate::Replaced, Fate::Replaced, Fate::Used]);
        assert_eq!(
            now.options(&texts(&SUGGESTED))[2..],
            ["-Da=1", "-XX:+UseZGC", "-Da=1"]
        );
        // Java 8 has a short form for one.
        let now = resolved(&one("-Xincgc"), &[], &launcher);
        assert_eq!(fates(&now), [Fate::Replaced, Fate::Used]);
        // Nothing takes the place of the one before it here.
        for other in ["-XX:-UseZGC", "-XX:+UseMaximumCompactionOnSystemGC"] {
            let now = resolved(&one(other), &[], &launcher);
            assert_eq!(fates(&now), [Fate::Used, Fate::Used], "{other}");
        }
        // One that is not used replaces nothing.
        let without = settings(json!({ "droppedArgs": ["-XX:+UseParallelGC"] }));
        let now = resolved(&without, &[("p", &preset)], &launcher);
        assert_eq!(fates(&now), [Fate::Used, Fate::Dropped]);
        // Java 8 has two that belong together, and a place that names both means both.
        let both = settings(json!({
            "extraArgs": ["-XX:+UseConcMarkSweepGC", "-XX:+UseParNewGC"],
        }));
        let now = resolved(&both, &[], &launcher);
        assert_eq!(fates(&now), [Fate::Replaced, Fate::Used, Fate::Used]);
    }

    #[test]
    fn what_mojang_suggests_holds_until_someone_sets_it() {
        let options = |own| {
            let now = resolved(&settings(own), &[], &JavaSettings::default());
            now.options(&texts(&SUGGESTED))
        };

        // The memory is always the one that the screen shows.
        let usual = ["-XX:+AlwaysPreTouch", "-XX:+UseZGC", "-Xmx3584M"];
        assert_eq!(options(json!({})), usual);
        assert_eq!(options(json!({ "gc": "automatic" })), usual);
        assert_eq!(
            options(json!({ "memoryMb": 6144 })),
            ["-XX:+AlwaysPreTouch", "-XX:+UseZGC", "-Xmx6144M"]
        );
        assert_eq!(
            options(json!({ "memoryMb": 2048, "gc": "zgc", "extraArgs": ["-Da=1"] })),
            ["-XX:+AlwaysPreTouch", "-Xmx2048M", "-XX:+UseZGC", "-Da=1"]
        );
    }

    #[test]
    fn the_slider_goes_by_the_memory_of_the_computer() {
        let of = |total| {
            let usual = Sourced {
                value: usual_memory(total),
                origin: Origin::Launcher,
            };
            let memory = Memory::new(total, usual);
            assert_eq!((memory.least_mb, memory.needed_mb), (512, 1024));
            [
                memory.total_mb,
                memory.inherited.value,
                memory.spare_mb,
                memory.most_mb,
            ]
            .map(|mb| f64::from(mb) / f64::from(GB))
        };

        // What there is, what is usual, what can be spared, and where the slider ends. A computer
        // reports a little less than what is built in.
        assert_eq!(of(32_460), [31.5, 4.0, 27.5, 16.0]);
        assert_eq!(of(16_300), [16.0, 4.0, 12.0, 16.0]);
        assert_eq!(of(15_700), [15.5, 4.0, 11.5, 15.5]);
        assert_eq!(of(12_200), [12.0, 3.0, 8.0, 12.0]);
        assert_eq!(of(8_100), [8.0, 2.0, 4.0, 8.0]);
        assert_eq!(of(4_000), [4.0, 2.0, 2.0, 4.0]);
        assert_eq!(of(130_900), [128.0, 4.0, 124.0, 64.0]);
        // Nobody knows how much there is.
        assert_eq!(of(0), [1.0, 2.0, 0.5, 1.0]);
        assert_eq!(of(u32::MAX)[1], 4.0);
    }

    #[test]
    fn a_missing_value_and_an_empty_one_say_the_same() {
        let empty = json!({ "memoryMb": null, "gc": null, "extraArgs": null, "droppedArgs": null });
        assert_eq!(settings(empty), JavaSettings::default());
        assert_eq!(settings(json!({})), JavaSettings::default());
        assert_eq!(
            serde_json::to_value(JavaSettings::default()).unwrap(),
            json!({})
        );
    }

    #[test]
    fn less_memory_than_the_slider_can_say_is_raised_to_that() {
        for (written, is) in [(0, 512), (511, 512), (512, 512), (700, 700)] {
            let own = settings(json!({ "memoryMb": written }));
            assert_eq!(own.memory_mb, Some(is), "{written}");
        }
    }
}
