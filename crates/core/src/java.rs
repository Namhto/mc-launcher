//! The Java settings of a player. Each place that has them (an instance, a preset, the launcher as a whole)
//! may leave any of them open, and [`resolve`] says what holds for a game and where it comes from. The rules
//! are the table "Java settings" in `docs/knowledge/rules.md`.

use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;

/// What one place says. Whatever it leaves open is taken from the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct JavaSettings {
    /// The most memory that the game may take.
    #[serde(skip_serializing_if = "Option::is_none")]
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

/// A `null` in the file says as little as a missing list.
fn or_none<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// How Java frees the memory that the game no longer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Collector {
    /// As Mojang suggests for the version, or else as Java decides.
    Automatic,
    G1,
    Zgc,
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
    /// Nobody has set it, so it is as the game brings it.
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
    /// The garbage collector was chosen in the setting for it.
    SetAsCollector,
    /// It names a garbage collector, and so does one of a more specific place.
    Replaced,
    /// The launcher or the description of the game says it, and nobody else.
    Owned,
    /// Java would take it for something else, or the option after it for a part of it.
    NotAnOption,
}

/// What holds for the game of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedJava {
    /// In megabytes. Without a value it is as Mojang suggests for the version, or else as Java decides.
    pub memory_mb: Sourced<Option<u32>>,
    pub gc: Sourced<Collector>,
    pub extra: Vec<ExtraOption>,
}

/// The places that have Java settings.
pub(crate) struct Layers<'a> {
    pub instance: &'a JavaSettings,
    /// Those of the instance with their IDs, in the order in which they were applied.
    pub presets: &'a [(&'a str, &'a JavaSettings)],
    pub launcher: &'a JavaSettings,
}

/// Says what holds. `owned` are the options that the launcher gives Java by itself.
pub(crate) fn resolve(layers: &Layers, owned: &[String]) -> ResolvedJava {
    let Layers {
        instance,
        presets,
        launcher,
    } = layers;
    // The most memory that one of them asks for, and of two that ask for the same the first.
    let mut of_presets = None;
    for (id, preset) in *presets {
        if preset.memory_mb > of_presets.map(|(_, memory)| memory) {
            of_presets = preset.memory_mb.map(|memory| (*id, memory));
        }
    }
    let memory_mb = first(
        instance.memory_mb,
        of_presets,
        launcher.memory_mb,
        Option::Some,
        None,
    );
    let of_presets = presets
        .iter()
        .find_map(|(id, preset)| Some((*id, preset.gc?)));
    let gc = first(
        instance.gc,
        of_presets,
        launcher.gc,
        |gc| gc,
        Collector::Automatic,
    );

    let of_presets = presets
        .iter()
        .map(|(id, preset)| (Origin::Preset((*id).to_owned()), *preset));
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
                false => fate_of(&text, gc.value, owned),
            };
            ExtraOption { text, origin, fate }
        })
        .collect();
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
    ResolvedJava {
        memory_mb,
        gc,
        extra,
    }
}

/// The value of the first place that has one.
fn first<T, V>(
    instance: Option<T>,
    preset: Option<(&str, T)>,
    launcher: Option<T>,
    as_value: impl Fn(T) -> V,
    otherwise: V,
) -> Sourced<V> {
    let preset = preset.map(|(id, value)| (value, Origin::Preset(id.to_owned())));
    let found = instance
        .map(|value| (value, Origin::Instance))
        .or(preset)
        .or_else(|| launcher.map(|value| (value, Origin::Launcher)));
    match found {
        Some((value, origin)) => Sourced {
            value: as_value(value),
            origin,
        },
        None => Sourced {
            value: otherwise,
            origin: Origin::Game,
        },
    }
}

fn fate_of(option: &str, gc: Collector, owned: &[String]) -> Fate {
    let key = key_of(option);
    // Java takes a word without a hyphen for the class to start, and `@file` for more options.
    if !option.starts_with('-') || (TAKES_THE_NEXT.contains(&option)) {
        Fate::NotAnOption
    } else if OWNED.contains(&key)
        || !ADDS_UP.contains(&key) && owned.iter().any(|one| key_of(one) == key)
    {
        Fate::Owned
    } else if has_a_space_in_its_name(option) {
        Fate::NotAnOption
    } else if sets_the_memory(option) {
        Fate::SetAsMemory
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

/// Java gets each option as one word and knows none with a space in its name, such as `--add-opens a=b`.
fn has_a_space_in_its_name(option: &str) -> bool {
    let name = option.split(['=', ':']).next().unwrap_or_default();
    name.contains(char::is_whitespace)
}

/// Whether it switches a collector on or off.
fn sets_the_collector(option: &str) -> bool {
    let is_flag = option.starts_with("-XX:");
    let key = key_of(option);
    // Two options say what a collector does when the game asks for it, and have `SystemGC` at the end.
    is_flag && key.starts_with("Use") && key.ends_with("GC") && !key.ends_with("SystemGC")
}

fn chooses_a_collector(option: &str) -> bool {
    option.starts_with("-XX:+") && sets_the_collector(option)
}

impl ResolvedJava {
    /// The options for Java. What Mojang suggests for the version comes first and only as far as nobody has
    /// set something else, because Java takes the last one of two that say the same.
    pub(crate) fn options(&self, suggested: &[String]) -> Vec<String> {
        let used = self.extra.iter().filter(|one| one.fate == Fate::Used);
        let used: Vec<String> = used.map(|one| one.text.clone()).collect();
        let collector = match self.gc.value {
            Collector::Automatic => None,
            Collector::G1 => Some("-XX:+UseG1GC".to_owned()),
            Collector::Zgc => Some("-XX:+UseZGC".to_owned()),
        };
        let has_collector = collector.is_some() || used.iter().any(|one| sets_the_collector(one));
        let memory = self.memory_mb.value.map(|memory| format!("-Xmx{memory}M"));
        let holds = |option: &&String| {
            !(memory.is_some() && sets_the_memory(option)
                || has_collector && sets_the_collector(option))
        };
        let mut options: Vec<String> = suggested.iter().filter(holds).cloned().collect();
        options.extend(memory);
        options.extend(collector);
        options.extend(used);
        options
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
        let layers = Layers {
            instance,
            presets,
            launcher,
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
            (Some(2048), Collector::Automatic, Origin::Instance)
        );
        assert_eq!(
            of(resolved(&nothing, &[("heavy", &preset)], &launcher)),
            (
                Some(4096),
                Collector::Zgc,
                Origin::Preset("heavy".to_owned())
            )
        );
        assert_eq!(
            of(resolved(&nothing, &[("empty", &nothing)], &launcher)),
            (Some(3072), Collector::G1, Origin::Launcher)
        );
        assert_eq!(
            of(resolved(&nothing, &[], &nothing)),
            (None, Collector::Automatic, Origin::Game)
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

        assert_eq!(now.memory_mb.value, Some(8192));
        assert_eq!(now.memory_mb.origin, Origin::Preset("heavy".to_owned()));
        assert_eq!(now.gc.value, Collector::G1);
        assert_eq!(now.gc.origin, Origin::Preset("heavy".to_owned()));
    }

    #[test]
    fn extra_options_are_joined_and_an_instance_can_drop_an_inherited_one() {
        let launcher = settings(json!({ "extraArgs": ["-Da=1", "-Db=1"] }));
        let one = settings(json!({ "extraArgs": ["-Dc=1"] }));
        let two = settings(json!({ "extraArgs": ["-Da=2", "-Dd=1"] }));
        let instance = settings(json!({
            "extraArgs": [" -Da=3 ", "-Dd=1"], "droppedArgs": ["-Db=1", "-Dd=1", "-Dgone"],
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
                ("-Dc=1", of("one"), Fate::Used),
                ("-Da=2", of("two"), Fate::Used),
                ("-Dd=1", of("two"), Fate::Dropped),
                ("-Da=3", Origin::Instance, Fate::Used),
                // What it drops is only what it inherits.
                ("-Dd=1", Origin::Instance, Fate::Used),
            ]
        );
        // The most specific one last, which is the one that Java listens to.
        assert_eq!(
            now.options(&[]),
            ["-Da=1", "-Dc=1", "-Da=2", "-Da=3", "-Dd=1"]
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
        ] {
            assert_eq!(fate(option), Fate::NotAnOption, "{option}");
        }
        for option in [
            "-Dfile.encoding=UTF-8",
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
        assert_eq!(now.options(&[]), [""; 0]);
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

        let (fate, options) = own(Some("g1"));
        assert_eq!(fate, Fate::SetAsCollector);
        assert_eq!(options[2..], ["-XX:+AlwaysPreTouch", "-XX:+UseG1GC"]);
        // Two collectors would keep Java from starting.
        for nothing in [None, Some("automatic")] {
            let (fate, options) = own(nothing);
            assert_eq!(fate, Fate::Used);
            assert_eq!(
                options[2..],
                ["-XX:+AlwaysPreTouch", "-XX:+UseShenandoahGC"]
            );
        }
    }

    #[test]
    fn of_two_collectors_the_one_of_the_most_specific_place_holds() {
        let one = |option: &str| settings(json!({ "extraArgs": [option, "-Da=1"] }));
        let (launcher, preset) = (one("-XX:+UseShenandoahGC"), one("-XX:+UseParallelGC"));
        let fates = |now: &ResolvedJava| -> Vec<Fate> {
            let named = now.extra.iter().filter(|one| one.text != "-Da=1");
            named.map(|one| one.fate).collect()
        };

        let own = one("-XX:+UseZGC");
        let now = resolved(&own, &[("p", &preset)], &launcher);
        assert_eq!(fates(&now), [Fate::Replaced, Fate::Replaced, Fate::Used]);
        assert_eq!(
            now.options(&texts(&SUGGESTED))[2..],
            [
                "-XX:+AlwaysPreTouch",
                "-Da=1",
                "-Da=1",
                "-XX:+UseZGC",
                "-Da=1"
            ]
        );
        // Nothing takes the place of the one before it here.
        for other in ["-XX:-UseZGC", "-XX:+UseMaximumCompactionOnSystemGC"] {
            let now = resolved(&one(other), &[], &launcher);
            assert_eq!(fates(&now), [Fate::Used, Fate::Used], "{other}");
        }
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

        assert_eq!(options(json!({})), SUGGESTED);
        assert_eq!(options(json!({ "gc": "automatic" })), SUGGESTED);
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
    fn a_missing_value_and_an_empty_one_say_the_same() {
        let empty = json!({ "memoryMb": null, "gc": null, "extraArgs": null, "droppedArgs": null });
        assert_eq!(settings(empty), JavaSettings::default());
        assert_eq!(settings(json!({})), JavaSettings::default());
        assert_eq!(
            serde_json::to_value(JavaSettings::default()).unwrap(),
            json!({})
        );
    }
}
