//! What the options do that players meet in guides and in the readme of a mod, in one short sentence each.

use super::{key_of, sets_the_collector};
use crate::text::{Text, say};

/// What an option does, when the launcher knows it.
pub(super) fn about(option: &str) -> Option<Text> {
    let flag = option.strip_prefix("-XX:");
    if let Some(name) = flag.and_then(|flag| flag.strip_prefix('-')) {
        let is_known = of_a_flag(name).is_some() || sets_the_collector(option);
        return is_known.then(|| say("java.about.off"));
    }
    let property = option.strip_prefix("-D").map(|_| key_of(option));
    match (flag, property) {
        // A few take a colon before their value as well.
        (Some(_), _) => of_a_flag(key_of(option).split(':').next().unwrap_or_default()),
        (_, Some(name)) => of_a_property(name),
        _ => of_another(option),
    }
}

/// Whether an option does nothing but tune Java. Only those that are known are of that kind: what loads or runs other
/// code can stand behind any other one, and so can a file that is written with the sign-in in it.
pub(super) fn only_tunes(option: &str) -> bool {
    let name = key_of(option);
    let value = option.split_once('=').map(|(_, value)| value);
    if option.starts_with("-XX:") {
        let writes_or_runs = name.starts_with("HeapDump")
            || matches!(
                name,
                "StartFlightRecording"
                    | "FlightRecorderOptions"
                    | "OnError"
                    | "OnOutOfMemoryError"
                    | "CrashOnOutOfMemoryError"
                    | "VMOptionsFile"
                    | "Flags"
            );
        return !writes_or_runs
            && (of_a_flag(name).is_some() || sets_the_collector(option))
            && value.is_none_or(is_an_amount);
    }
    if option.starts_with("-D") {
        return match name {
            // The other value would take a protection away.
            "log4j2.formatMsgNoLookups" => value == Some("true"),
            "java.net.preferIPv4Stack"
            | "java.net.preferIPv6Addresses"
            | "file.encoding"
            | "user.language"
            | "user.country" => value.is_some_and(is_a_word),
            _ => false,
        };
    }
    let sizes = ["-Xms", "-ms", "-Xmn", "-Xss"];
    if let Some(size) = sizes.iter().find_map(|name| option.strip_prefix(name)) {
        return is_an_amount(size);
    }
    match name {
        "-Xincgc" | "-Xconcgc" | "-server" | "--enable-preview" => option == name,
        // They open what is there already to the code that is there already.
        "--add-opens" | "--add-exports" | "--add-reads" => true,
        _ => false,
    }
}

/// A number, or a size such as `4G`.
fn is_an_amount(value: &str) -> bool {
    let number = value.strip_suffix(['k', 'K', 'm', 'M', 'g', 'G', 't', 'T']);
    let number = number.unwrap_or(value);
    !number.is_empty() && number.chars().all(|sign| sign.is_ascii_digit())
}

/// A word such as `UTF-8` or `true`, which cannot be the way to a file.
fn is_a_word(value: &str) -> bool {
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '_');
    !value.is_empty() && value.chars().all(is_plain)
}

fn of_a_flag(name: &str) -> Option<Text> {
    Some(match name {
        "AlwaysPreTouch" => say("java.about.pre-touch"),
        "UseStringDeduplication" => say("java.about.equal-texts"),
        "DisableExplicitGC" => say("java.about.no-explicit"),
        "ExplicitGCInvokesConcurrent" => say("java.about.explicit-aside"),
        "ParallelRefProcEnabled" => say("java.about.references"),
        "UnlockExperimentalVMOptions" => say("java.about.experimental"),
        "UnlockDiagnosticVMOptions" => say("java.about.diagnostic"),
        "IgnoreUnrecognizedVMOptions" => say("java.about.unrecognised"),
        "PerfDisableSharedMem" => say("java.about.statistics"),
        "UseLargePages" | "UseTransparentHugePages" => say("java.about.large-pages"),
        "UseCompressedOops" | "UseCompactObjectHeaders" => say("java.about.compact"),
        "UseG1GC" => say("java.about.g1"),
        "UseZGC" => say("java.about.zgc"),
        "UseShenandoahGC" => say("java.about.shenandoah"),
        "UseParallelGC" | "UseParallelOldGC" => say("java.about.parallel"),
        "UseSerialGC" => say("java.about.serial"),
        "UseConcMarkSweepGC" | "UseParNewGC" => say("java.about.old-collector"),
        "ZGenerational" => say("java.about.generational"),
        "MaxGCPauseMillis" => say("java.about.pause"),
        "InitiatingHeapOccupancyPercent" => say("java.about.occupancy"),
        "ParallelGCThreads" | "ConcGCThreads" => say("java.about.threads"),
        "SoftMaxHeapSize" => say("java.about.soft-most"),
        "InitialHeapSize" | "MinHeapSize" => say("java.about.start"),
        "NewSize" | "MaxNewSize" | "NewRatio" | "SurvivorRatio" | "MaxTenuringThreshold" => {
            say("java.about.young")
        }
        "MaxDirectMemorySize" => say("java.about.direct"),
        "MetaspaceSize" | "MaxMetaspaceSize" => say("java.about.metaspace"),
        "PermSize" | "MaxPermSize" => say("java.about.perm"),
        "ReservedCodeCacheSize" => say("java.about.code-cache"),
        "ThreadStackSize" => say("java.about.stack"),
        "ExitOnOutOfMemoryError" | "CrashOnOutOfMemoryError" => say("java.about.ends"),
        // The memory and the command have the token of the player in them.
        "HeapDumpOnOutOfMemoryError"
        | "HeapDumpBeforeFullGC"
        | "HeapDumpAfterFullGC"
        | "HeapDumpPath" => say("java.about.heap-dump"),
        "StartFlightRecording" | "FlightRecorderOptions" => say("java.about.recording"),
        "OnError" | "OnOutOfMemoryError" => say("java.about.runs-command"),
        // Each names a file with more options, which can be any.
        "VMOptionsFile" | "Flags" => say("java.about.loads"),
        name if name.starts_with("G1") => say("java.about.g1-tuning"),
        _ => return None,
    })
}

fn of_a_property(name: &str) -> Option<Text> {
    Some(match name {
        "file.encoding" => say("java.about.encoding"),
        "user.language" | "user.country" => say("java.about.language"),
        "java.net.preferIPv4Stack" => say("java.about.ipv4"),
        "java.net.preferIPv6Addresses" => say("java.about.ipv6"),
        "java.system.class.loader" | "fabric.addMods" => say("java.about.loads"),
        "log4j2.formatMsgNoLookups" => say("java.about.log4j"),
        _ => return None,
    })
}

/// The options that have a form of their own.
fn of_another(option: &str) -> Option<Text> {
    let begins = |with: &str| option.starts_with(with);
    // Behind these stands more than a value.
    if begins("-javaagent:")
        || begins("-agentlib:")
        || begins("-agentpath:")
        || begins("-Xrun")
        || begins("-Xbootclasspath")
    {
        return Some(say("java.about.runs-code"));
    }
    if let Some(log) = option.strip_prefix("-Xlog") {
        // What is logged stands before the place it goes to. The two names bring the command of the game.
        let what = log
            .trim_start_matches(':')
            .split(':')
            .next()
            .unwrap_or_default();
        let mut tags = what.split(|sign: char| !sign.is_alphanumeric());
        return Some(match tags.any(|tag| matches!(tag, "arguments" | "all")) {
            true => say("java.about.log-command"),
            false => say("java.about.log"),
        });
    }
    // It prints the properties of Java, and the command of the game is one of them.
    if begins("-XshowSettings") {
        return Some(say("java.about.log-command"));
    }
    if begins("-Xms") || begins("-ms") {
        return Some(say("java.about.start"));
    }
    Some(match key_of(option) {
        "-Xmn" => say("java.about.young"),
        "-Xss" => say("java.about.stack"),
        "-Xincgc" | "-Xconcgc" => say("java.about.old-collector"),
        "-verbose:gc" | "-Xloggc" => say("java.about.log"),
        "-server" => say("java.about.server"),
        "--add-opens" | "--add-exports" | "--add-reads" => say("java.about.opens"),
        "--patch-module" | "--upgrade-module-path" | "--module-path" => say("java.about.loads"),
        "--add-modules" => say("java.about.modules"),
        "--enable-native-access" => say("java.about.native"),
        "--enable-preview" => say("java.about.preview"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(option: &str) -> String {
        about(option).map_or(String::new(), |text| text.to_string())
    }

    #[test]
    fn known_options_are_explained_and_others_are_not() {
        assert!(said("-XX:+AlwaysPreTouch").starts_with("Takes all its memory at the start"));
        assert!(said("-Dfile.encoding=UTF-8").contains("text"));
        assert_eq!(said("-Xms1G"), said("-XX:InitialHeapSize=1G"));
        assert!(!said("--add-opens=java.base/java.lang=ALL-UNNAMED").is_empty());
        for option in [
            "-XX:+SomethingNew",
            "-XX:-SomethingNew",
            "-DAlwaysPreTouch=1",
            "-XX:file.encoding=1",
            "--strange",
        ] {
            assert_eq!(said(option), "", "{option}");
        }
    }

    #[test]
    fn an_option_that_is_switched_off_is_not_said_to_do_something() {
        let off = said("-XX:-AlwaysPreTouch");
        assert_ne!(off, said("-XX:+AlwaysPreTouch"));
        assert_eq!(off, said("-XX:-UseZGC"));
    }

    #[test]
    fn only_what_is_known_to_tune_java_counts_as_harmless() {
        for option in [
            "-XX:+UseG1GC",
            "-XX:-UseZGC",
            "-XX:+AlwaysPreTouch",
            "-XX:MaxGCPauseMillis=50",
            "-XX:G1HeapRegionSize=8M",
            "-XX:G1NewSizePercent=20",
            "-Xms4G",
            "-Xss2m",
            "-Dfile.encoding=UTF-8",
            "-Dlog4j2.formatMsgNoLookups=true",
            "--add-opens=java.base/java.lang=ALL-UNNAMED",
            "-server",
        ] {
            assert!(only_tunes(option), "{option}");
        }
        for option in [
            // Nobody knows them.
            "-XX:+SomethingNew",
            "-Dmine=1",
            "-Dlog4j.configurationFile=http://a.example/a.xml",
            "--strange",
            // They load or run other code.
            "-javaagent:C:/a.jar",
            "-agentpath:C:/a.dll",
            "-Xbootclasspath/a:C:/a.jar",
            "-XX:OnError=a.bat",
            "-XX:OnOutOfMemoryError=a.bat",
            "-XX:Flags=a.txt",
            "-XX:VMOptionsFile=a.txt",
            "-Djava.system.class.loader=Mine",
            "-Dfabric.addMods=C:/a",
            "--patch-module=java.base=C:/a",
            "--module-path=C:/a",
            "--add-modules=mine",
            "--enable-native-access=mine",
            // They write a file, with the sign-in in it or over one of the player.
            "-XX:+HeapDumpOnOutOfMemoryError",
            "-XX:HeapDumpPath=C:/a",
            "-XX:+CrashOnOutOfMemoryError",
            "-XX:StartFlightRecording=filename=C:/a",
            "-Xlog:gc:file=C:/a",
            "-Xloggc:C:/a",
            // A value that is none of these options.
            "-XX:MaxGCPauseMillis=50 -javaagent:a.jar",
            "-XX:G1=C:/a",
            "-Xss2m -javaagent:a.jar",
            "-Dfile.encoding=../a",
            "-Dlog4j2.formatMsgNoLookups=false",
            "-server -javaagent:a.jar",
        ] {
            assert!(!only_tunes(option), "{option}");
        }
    }

    #[test]
    fn what_writes_the_sign_in_into_a_file_says_not_to_share_it() {
        for option in [
            "-XX:StartFlightRecording",
            "-XX:StartFlightRecording=duration=60s",
            "-XX:StartFlightRecording:filename=a.jfr",
            "-Xlog:arguments",
            "-Xlog:gc,arguments=info:file=a.log",
            "-Xlog:all",
            "-XX:+HeapDumpOnOutOfMemoryError",
            "-XX:HeapDumpPath=a.hprof",
            "-XX:+HeapDumpBeforeFullGC",
            "-XshowSettings",
            "-XshowSettings:properties",
        ] {
            assert!(said(option).contains("do not share"), "{option}");
        }
        for option in [
            "-Xlog",
            "-Xlog:gc",
            "-Xlog:gc+alloc=debug:file=C:/all/arguments.log",
        ] {
            assert!(!said(option).contains("share"), "{option}");
        }
    }

    #[test]
    fn what_brings_other_code_into_the_game_says_to_trust_it() {
        for option in [
            "-javaagent:C:/a.jar=x",
            "-agentlib:jdwp=server=y",
            "-agentpath:C:/a.dll",
            "-Xrunjdwp:server=y",
            "-Xbootclasspath/a:C:/a.jar",
            "-XX:OnError=gdb %p",
            "-XX:OnOutOfMemoryError=a.bat",
            "-XX:VMOptionsFile=C:/a.txt",
            "-XX:Flags=a.txt",
            "--patch-module=java.base=C:/a",
            "--module-path=C:/a",
            "-Djava.system.class.loader=Mine",
            "-Dfabric.addMods=C:/a",
        ] {
            assert!(said(option).contains("that you trust"), "{option}");
        }
    }
}
