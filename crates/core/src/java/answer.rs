//! What Java says to options that it does not start with, in words for the player. Java words the lines about its
//! options in English on every computer. A sentence that is not known here is passed on as it is.

use crate::text::{Text, fill, say};

/// How much of a sentence of Java the player sees.
const MOST: usize = 200;

/// Words of lines that stand beside a reason and are none themselves. The maker of a Java names itself in some.
const SAYS_NOTHING: [&str; 5] = [
    "Error: Could not create the Java Virtual Machine",
    "Error: A fatal exception has occurred",
    "Error occurred during initialization of",
    "Picked up ",
    " Server VM warning: ",
];

/// Why Java does not start with its options.
pub(crate) struct Reason {
    pub text: Text,
    /// Whether the slider for the memory helps.
    pub is_memory: bool,
}

/// Why Java does not start. `options` are the ones it got, so that the player reads their own words.
pub(crate) fn why_not(said: &str, options: &[String], version: &str) -> Reason {
    let of_memory = [
        (
            "larger value than the maximum heap size",
            say("java.test.above"),
        ),
        ("Could not reserve enough", say("java.test.no-memory")),
        ("Unable to allocate", say("java.test.no-memory")),
        ("insufficient memory", say("java.test.no-memory")),
    ];
    let mut of_memory = of_memory.into_iter();
    match of_memory.find(|(words, _)| said.contains(words)) {
        Some((_, text)) => Reason {
            text,
            is_memory: true,
        },
        None => Reason {
            text: why_no_option(said, options, version),
            is_memory: false,
        },
    }
}

fn why_no_option(said: &str, options: &[String], version: &str) -> Text {
    let says = |words: &str| said.contains(words);
    let after = |words: &str| {
        said.lines()
            .find_map(|line| Some(line.split_once(words)?.1))
    };
    let quoted = |words: &str| after(words).and_then(|rest| rest.split('\'').next());

    let locks = [
        (
            "is experimental and must",
            "-XX:+UnlockExperimentalVMOptions",
        ),
        ("is diagnostic and must", "-XX:+UnlockDiagnosticVMOptions"),
    ];
    if let Some((_, unlock)) = locks.iter().find(|(words, _)| says(words))
        && let Some(name) = quoted("VM option '")
    {
        let name = as_typed(name, options);
        return fill("java.test.locked", &[("name", name), ("unlock", unlock)]);
    }
    if let Some(name) =
        quoted("Unrecognized VM option '").or_else(|| after("Unrecognized option: "))
    {
        let name = as_typed(name, options);
        return fill("java.test.unknown", &[("version", version), ("name", name)]);
    }
    let of_a_value = ["Improperly specified VM option '", "Invalid -Xlog option '"];
    let sizes = ["heap size: ", "thread stack size: "];
    let value = of_a_value.iter().find_map(|words| quoted(words));
    if let Some(name) = value.or_else(|| sizes.iter().find_map(|words| after(words))) {
        return fill("java.test.value", &[("name", as_typed(name, options))]);
    }
    let missing = after("JAR manifest missing : ").or_else(|| {
        let name = after("Could not find agent library ")?;
        let name = name.split(" on the library path").next()?;
        name.split(" in absolute path").next()
    });
    if let Some(name) = missing {
        return fill("java.test.file", &[("name", as_typed(name, options))]);
    }
    if says("Multiple garbage collectors") || says("Conflicting collector combinations") {
        return say("java.test.collectors");
    }
    let mut lines = said.lines().map(str::trim);
    let told =
        lines.find(|line| !line.is_empty() && !SAYS_NOTHING.iter().any(|one| line.contains(one)));
    match told {
        Some(line) => {
            let line: String = line.chars().take(MOST).collect();
            fill("java.test.other", &[("answer", &line)])
        }
        None => say("java.test.no-reason"),
    }
}

/// The option that Java starts with and does not use, because it is one of an older Java.
pub(crate) fn passed_over<'a>(said: &'a str, options: &'a [String]) -> Option<&'a str> {
    let small = said.to_ascii_lowercase();
    let words = "ignoring option ";
    let rest = &said[small.find(words)? + words.len()..];
    Some(as_typed(rest.split([';', '\n']).next()?.trim(), options))
}

/// The option as the player knows it. Java names most without what stands before the name, and some without the value.
fn as_typed<'a>(name: &'a str, options: &'a [String]) -> &'a str {
    let name = name.trim();
    let is_it = |option: &&String| option.as_str() == name || flag_of(option) == Some(name);
    let has_its_name =
        |option: &&String| flag_of(option).and_then(|flag| flag.split('=').next()) == Some(name);
    // A file or a library with code, which has more words around its name.
    let brings_code =
        |option: &&String| option.starts_with("-javaagent:") || option.starts_with("-agent");
    // Java writes other letters than those of English in a way that not every program reads.
    let has_all_of_it = |option: &str| {
        let mut parts = name.split(|letter: char| !letter.is_ascii());
        !name.is_empty() && parts.all(|part| option.contains(part))
    };
    let names_it = |option: &&String| brings_code(option) && has_all_of_it(option);
    let mut found = options.iter().find(is_it);
    found = found.or_else(|| options.iter().find(has_its_name));
    found = found.or_else(|| options.iter().find(names_it));
    found.map_or(name, String::as_str)
}

/// What stands in it behind the sign that turns it on or off.
fn flag_of(option: &str) -> Option<&str> {
    let flag = option.strip_prefix("-XX:")?;
    Some(flag.trim_start_matches(['+', '-']))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What stands below the reason in most answers.
    const END: &str = "Error: Could not create the Java Virtual Machine.\r\nError: A fatal exception has occurred. Program will exit.\r\n";

    /// Answers of Mojang's Java 8 (8u51) and Java 25 (25.0.5.1), taken on 30 Dec 2026.
    #[test]
    fn the_answers_of_java_are_said_in_plain_words() {
        let options = [
            "-Xmx2048M",
            "-agentpath:C:/none.dll=x",
            "-javaagent:C:/\u{e9}t\u{e9}.jar",
            "-XX:+Nonsense",
            "-XX:MaxGCPauseMillis=abc",
            "-XX:G1NewSizePercent=20",
            "-XX:+PrintAssembly",
            "-javaagent:C:/none.jar=x",
            "-agentlib:absent",
            "-Xss1",
            "-Xlog:none=x",
        ];
        let options = options.map(String::from);
        let unlock = |kind: &str| format!("only when -XX:+Unlock{kind}VMOptions stands above it");
        for (said, has) in [
            (
                "Unrecognized VM option 'Nonsense'",
                "does not know -XX:+Nonsense.",
            ),
            (
                "Unrecognized option: --nonsense",
                "Java 25 does not know --nonsense.",
            ),
            (
                "uintx MaxGCPauseMillis=abc is outside the allowed range [ 1 ... 5 ]\r\nImproperly specified VM option 'MaxGCPauseMillis=abc'",
                "the value of -XX:MaxGCPauseMillis=abc.",
            ),
            ("Invalid thread stack size: -Xss1", "the value of -Xss1."),
            (
                "[0.003s][error][logging] Invalid level 'x' in log selection.\r\nInvalid -Xlog option '-Xlog:none=x', see error log for details.",
                "the value of -Xlog:none=x.",
            ),
            (
                "Error: VM option 'G1NewSizePercent' is experimental and must be enabled via -XX:+UnlockExperimentalVMOptions.\r\nError: The unlock option must precede 'G1NewSizePercent'.\r\nImproperly specified VM option 'G1NewSizePercent=20'",
                &unlock("Experimental"),
            ),
            (
                "Error: VM option 'PrintAssembly' is diagnostic and must be enabled via -XX:+UnlockDiagnosticVMOptions.",
                &unlock("Diagnostic"),
            ),
            (
                "Error occurred during initialization of VM\r\nagent library failed to init: instrument\r\nError opening zip file or JAR manifest missing : C:/none.jar",
                "cannot open the file of -javaagent:C:/none.jar=x.",
            ),
            (
                "Error occurred during initialization of VM\r\nCould not find agent library absent on the library path, with error: Can't find dependent libraries",
                "cannot open the file of -agentlib:absent.",
            ),
            (
                "Error occurred during initialization of VM\r\nCould not find agent library C:/none.dll in absolute path, with error: Can't find dependent libraries",
                "cannot open the file of -agentpath:C:/none.dll=x.",
            ),
            (
                "Error opening zip file or JAR manifest missing : C:/\u{fffd}t\u{fffd}.jar",
                "cannot open the file of -javaagent:C:/\u{e9}t\u{e9}.jar.",
            ),
            (
                "Java HotSpot(TM) 64-Bit Server VM warning: ignoring option MaxPermSize=1G; support was removed in 8.0\r\nMissing +/- setting for VM option 'UseG1GC'",
                "It says: Missing +/- setting for VM option 'UseG1GC'",
            ),
            (
                "Error occurred during initialization of VM\r\nMultiple garbage collectors selected",
                "cleans up the memory",
            ),
            (
                "Conflicting collector combinations in option list; please refer to the release notes",
                "cleans up the memory",
            ),
            (
                "Error occurred during initialization of VM\r\nInitial heap size set to a larger value than the maximum heap size",
                "more memory at the start than the slider allows",
            ),
            (
                "Error occurred during initialization of VM\r\nCould not reserve enough space for 2097152KB object heap",
                "Close other programs",
            ),
            (
                "Error occurred during initialization of boot layer\r\njava.lang.module.FindException: Module none not found",
                "It says: java.lang.module.FindException: Module none not found",
            ),
            ("", "does not say why"),
        ] {
            let text = why_not(&format!("{said}\r\n{END}"), &options, "25")
                .text
                .to_string();
            assert!(text.contains(has), "{said}: {text}");
        }
    }

    #[test]
    fn a_long_sentence_of_java_is_cut() {
        let said = "x".repeat(100_000);
        assert!(why_not(&said, &[], "8").text.to_string().len() < 300);
    }

    #[test]
    fn an_option_of_an_older_java_is_named_when_java_passes_over_it() {
        let options = ["-XX:MaxPermSize=1G".to_owned()];
        let said = "Java HotSpot(TM) 64-Bit Server VM warning: ignoring option MaxPermSize=1G; support was removed in 8.0\r\njava version \"1.8.0_51\"";
        assert_eq!(passed_over(said, &options), Some("-XX:MaxPermSize=1G"));
        assert_eq!(passed_over("openjdk version \"25.0.5\"", &options), None);
    }
}
