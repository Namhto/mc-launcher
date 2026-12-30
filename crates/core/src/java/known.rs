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
        "HeapDumpOnOutOfMemoryError" | "HeapDumpPath" => say("java.about.heap-dump"),
        "StartFlightRecording" | "FlightRecorderOptions" => say("java.about.recording"),
        "OnError" | "OnOutOfMemoryError" => say("java.about.runs-command"),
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
    if begins("-Xlog") {
        // It writes the command of the game down, and so does all that there is.
        let has_command = option.contains("arguments") || option.contains("all");
        return Some(match has_command {
            true => say("java.about.log-command"),
            false => say("java.about.log"),
        });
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
        ] {
            assert!(said(option).contains("do not share"), "{option}");
        }
        assert!(!said("-Xlog:gc").contains("share"));
    }
}
