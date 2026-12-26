//! The options of Java and of the game in a description. Since 1.13 they are a list, in which an entry
//! can have rules. Before, the options of the game were one line of text, and those of Java were not in
//! the description at all.

use serde_json::Value;

use super::fields::{self, Fault, Fields, Reading};
use super::rules::{self, Computer, Feature, Os, Rule};

/// One or more options that belong together and count under the same rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Argument {
    pub values: Vec<String>,
    pub rules: Vec<Rule>,
}

impl Argument {
    fn always(value: &str) -> Self {
        Self {
            values: vec![value.to_owned()],
            rules: Vec::new(),
        }
    }

    fn when(rule: Rule, values: &[&str]) -> Self {
        Self {
            values: values.iter().map(|&value| value.to_owned()).collect(),
            rules: vec![rule],
        }
    }

    fn read(entry: Value, at: &str, reading: &Reading) -> Result<Self, Fault> {
        match entry {
            Value::String(value) => Ok(Self {
                values: vec![value],
                rules: Vec::new(),
            }),
            entry @ Value::Object(_) => {
                let mut argument = Fields::of(entry, at, reading)?;
                let rules = rules::read(argument.list("rules")?, reading)?;
                let place = argument.at("value");
                let values = match argument.take("value") {
                    Some(Value::String(value)) => vec![value],
                    Some(Value::Array(values)) => {
                        let values = values.into_iter().enumerate();
                        values
                            .map(|(number, value)| {
                                fields::text(value, &format!("{place}[{number}]"))
                            })
                            .collect::<Result<_, _>>()?
                    }
                    Some(_) => return Err(format!("{place} is neither a text nor a list")),
                    None => return Err(format!("{place} is missing")),
                };
                Ok(Self { values, rules })
            }
            _ => Err(format!("{at} is neither a text nor an object")),
        }
    }
}

pub(super) fn read(
    entries: Vec<(String, Value)>,
    reading: &Reading,
) -> Result<Vec<Argument>, Fault> {
    let entries = entries.into_iter();
    entries
        .map(|(at, entry)| Argument::read(entry, &at, reading))
        .collect()
}

/// The options of the game from the one line that the descriptions before 1.13 have. Mojang's launcher
/// adds the demo and the size of the window to them by itself; here they follow as entries with the
/// rules that the later descriptions spell out, so that a launch treats every version alike.
pub(super) fn of_a_line(line: &str) -> Vec<Argument> {
    let mut arguments: Vec<_> = line.split_whitespace().map(Argument::always).collect();
    arguments.push(Argument::when(Rule::with(Feature::DemoUser), &["--demo"]));
    arguments.push(Argument::when(
        Rule::with(Feature::CustomResolution),
        &[
            "--width",
            "${resolution_width}",
            "--height",
            "${resolution_height}",
        ],
    ));
    arguments
}

/// The options of Java for a version whose description names none, which is every version before 1.13.
/// They are the ones that Mojang's launcher uses for these, and that the descriptions from 1.13 to 1.16.5
/// spell out.
pub(super) fn of_java_before_1_13() -> Vec<Argument> {
    vec![
        Argument::when(Rule::on(Os::MacOs), &["-XstartOnFirstThread"]),
        Argument::when(
            Rule::on(Os::Windows),
            &[
                "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump",
            ],
        ),
        Argument::when(
            Rule::on(Os::Windows).of_version("^10\\."),
            &["-Dos.name=Windows 10", "-Dos.version=10.0"],
        ),
        Argument::when(Rule::on_32_bits(), &["-Xss1M"]),
        Argument::always("-Djava.library.path=${natives_directory}"),
        Argument::always("-Dminecraft.launcher.brand=${launcher_name}"),
        Argument::always("-Dminecraft.launcher.version=${launcher_version}"),
        Argument::always("-cp"),
        Argument::always("${classpath}"),
    ]
}

/// The options that count on a computer for a launch with these features, in their order. What stands
/// in `${...}` is still to be filled in.
pub(super) fn that_count(
    arguments: &[Argument],
    on: &Computer,
    features: &[Feature],
) -> Vec<String> {
    let counting = arguments
        .iter()
        .filter(|argument| rules::allow(&argument.rules, on, features));
    counting
        .flat_map(|argument| argument.values.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::rules::Arch;
    use super::*;

    fn on(os: Os, arch: Arch, os_version: &str) -> Computer {
        Computer {
            os,
            arch,
            os_version: os_version.to_owned(),
        }
    }

    fn windows() -> Computer {
        on(Os::Windows, Arch::X64, "10.0.26100")
    }

    fn arguments(list: Value) -> Result<Vec<Argument>, Fault> {
        let reading = Reading::new(&[]);
        let mut file = Fields::of(json!({ "game": list }), "", &reading).unwrap();
        read(file.list("game").unwrap(), &reading)
    }

    #[test]
    fn an_entry_is_one_option_or_some_options_with_rules() {
        let arguments = arguments(json!([
            "--username",
            "${auth_player_name}",
            { "rules": [{ "action": "allow", "features": { "is_demo_user": true } }],
              "value": "--demo" },
            { "rules": [{ "action": "allow", "os": { "name": "osx" } }],
              "value": ["-XstartOnFirstThread", "-Xdock:name=Minecraft"] },
            { "value": ["-XX:+UseZGC"] },
        ]))
        .unwrap();

        assert_eq!(
            that_count(&arguments, &windows(), &[]),
            ["--username", "${auth_player_name}", "-XX:+UseZGC"]
        );
        assert_eq!(
            that_count(&arguments, &windows(), &[Feature::DemoUser]),
            ["--username", "${auth_player_name}", "--demo", "-XX:+UseZGC"]
        );
        assert_eq!(
            that_count(&arguments, &on(Os::MacOs, Arch::Arm64, "15.2"), &[]),
            [
                "--username",
                "${auth_player_name}",
                "-XstartOnFirstThread",
                "-Xdock:name=Minecraft",
                "-XX:+UseZGC"
            ]
        );
    }

    #[test]
    fn an_option_keeps_its_spaces() {
        let fabric = "-DFabricMcEmu= net.minecraft.client.main.Main ";

        let arguments = arguments(json!([fabric])).unwrap();

        assert_eq!(that_count(&arguments, &windows(), &[]), [fabric]);
    }

    #[test]
    fn an_entry_of_the_wrong_shape_is_a_fault() {
        for (entry, fault) in [
            (json!(1), "game[0] is neither a text nor an object"),
            (json!({ "rules": [] }), "game[0].value is missing"),
            (
                json!({ "value": 1 }),
                "game[0].value is neither a text nor a list",
            ),
            (json!({ "value": ["a", 1] }), "game[0].value[1] is no text"),
            (
                json!({ "value": "a", "rules": {} }),
                "game[0].rules is no list",
            ),
        ] {
            assert_eq!(arguments(json!([entry])).unwrap_err(), fault);
        }
    }

    #[test]
    fn the_line_of_an_old_description_becomes_the_same_kind_of_list() {
        let line =
            "--username ${auth_player_name}  --version ${version_name}\t--userType ${user_type}";

        let arguments = of_a_line(line);

        let plain = [
            "--username",
            "${auth_player_name}",
            "--version",
            "${version_name}",
            "--userType",
            "${user_type}",
        ];
        assert_eq!(that_count(&arguments, &windows(), &[]), plain);
        let with_both = that_count(
            &arguments,
            &windows(),
            &[Feature::CustomResolution, Feature::DemoUser],
        );
        assert_eq!(with_both[..6], plain);
        assert_eq!(
            with_both[6..],
            [
                "--demo",
                "--width",
                "${resolution_width}",
                "--height",
                "${resolution_height}"
            ]
        );
    }

    #[test]
    fn java_gets_the_options_of_mojangs_launcher_when_the_description_names_none() {
        let arguments = of_java_before_1_13();
        let always = [
            "-Djava.library.path=${natives_directory}",
            "-Dminecraft.launcher.brand=${launcher_name}",
            "-Dminecraft.launcher.version=${launcher_version}",
            "-cp",
            "${classpath}",
        ];
        let heap_dump = "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump";

        let on_windows = that_count(&arguments, &windows(), &[]);
        assert_eq!(
            on_windows[..3],
            [heap_dump, "-Dos.name=Windows 10", "-Dos.version=10.0"]
        );
        assert_eq!(on_windows[3..], always);

        let on_windows_7 = that_count(&arguments, &on(Os::Windows, Arch::X86, "6.1.7601"), &[]);
        assert_eq!(on_windows_7[..2], [heap_dump, "-Xss1M"]);
        assert_eq!(on_windows_7[2..], always);
        // It is the first number that tells Windows 10.
        for other in ["6.10.1", "100.1"] {
            let options = that_count(&arguments, &on(Os::Windows, Arch::X64, other), &[]);
            assert_eq!(options[0], heap_dump);
            assert_eq!(options[1..], always, "{other}");
        }

        let on_macos = that_count(&arguments, &on(Os::MacOs, Arch::X64, "10.15.7"), &[]);
        assert_eq!(on_macos[0], "-XstartOnFirstThread");
        assert_eq!(on_macos[1..], always);

        assert_eq!(
            that_count(&arguments, &on(Os::Linux, Arch::X64, "6.8"), &[]),
            always
        );
    }
}
