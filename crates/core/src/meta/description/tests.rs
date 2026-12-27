//! The parser on what Mojang and Fabric really publish: the files recorded in `tests/fixtures`, one of
//! Mojang for each era of the format. What a version has to resolve to was worked out from the files
//! apart from this code.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::meta::Services;

const VERSIONS: [&str; 5] = ["26.4.1", "1.21.11", "1.20.1", "1.16.5", "1.8.9"];
const FABRIC: [&str; 2] = ["fabric-loader-0.20.1-26.4.1", "fabric-loader-0.20.1-1.20.1"];

const HEAP_DUMP: &str =
    "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump";

fn recorded(id: &str) -> Vec<u8> {
    let folder = if id.starts_with("fabric-loader") {
        "fabric/profiles"
    } else {
        "mojang/versions"
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(folder)
        .join(format!("{id}.json"));
    fs::read(file).expect(id)
}

fn hosts() -> Vec<String> {
    Services::default().hosts
}

/// A recorded description, of which everything has to be understood.
fn description(id: &str) -> Description {
    let (description, not_understood) = read(&recorded(id), &hosts()).expect(id);
    assert_eq!(not_understood, Notes::default(), "{id}");
    description
}

/// A description that a test makes up.
fn made_up(file: &Value) -> Description {
    let (description, not_understood) = read(file.to_string().as_bytes(), &hosts()).unwrap();
    assert_eq!(not_understood, Notes::default());
    description
}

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

fn windows_32() -> Computer {
    on(Os::Windows, Arch::X86, "10.0.26100")
}

fn macos() -> Computer {
    on(Os::MacOs, Arch::X64, "14.5")
}

fn linux() -> Computer {
    on(Os::Linux, Arch::X64, "6.8")
}

fn resolved(id: &str, on: &Computer) -> Resolved {
    description(id).resolve(on, &[]).expect(id)
}

/// A recorded Fabric profile over the recorded version it builds on.
fn with_fabric(game: &str) -> Description {
    description(&format!("fabric-loader-0.20.1-{game}")).over(description(game))
}

fn paths(libraries: &[Library]) -> Vec<&str> {
    libraries.iter().map(|library| &*library.path).collect()
}

/// What a recorded version is, whatever the computer.
struct Version {
    id: &'static str,
    java: (&'static str, u32),
    /// The ID, the SHA-1 and the size of the list of assets, and the size of all of them.
    assets: (&'static str, &'static str, u64, u64),
    /// The SHA-1 and the size of the game itself.
    client: (&'static str, u64),
    log: &'static str,
    /// On Windows with 64 bits, on Windows with 32 bits, on macOS and on Linux: how many libraries
    /// are on the class path, and how many are native code to unpack.
    class_path: [usize; 4],
    natives: [usize; 4],
}

const RECORDED: [Version; 5] = [
    Version {
        id: "26.4.1",
        java: ("java-runtime-epsilon", 25),
        assets: (
            "36",
            "0ce67b61b37acccf33b9851b92095c2b8343f9a9",
            626_816,
            485_393_412,
        ),
        client: ("c51ee711a01fe08367403248f57ab6be85b372ac", 42_629_497),
        log: "client-1.21.2.xml",
        class_path: [75, 75, 81, 67],
        natives: [0; 4],
    },
    Version {
        id: "1.21.11",
        java: ("java-runtime-delta", 21),
        assets: (
            "29",
            "8506eefcca7fa2cb44c4b5cb34f9ddb32611df6a",
            530_166,
            455_757_226,
        ),
        client: ("ba2df812c2d12e0219c489c4cd9a5e1f0760f5bd", 31_152_600),
        log: "client-1.21.2.xml",
        class_path: [75, 75, 71, 61],
        natives: [0; 4],
    },
    Version {
        id: "1.20.1",
        java: ("java-runtime-gamma", 17),
        assets: (
            "5",
            "ef481936bccc3dc35f79e95357c2e5d8ea968935",
            413_267,
            654_743_154,
        ),
        client: ("0c3ec587af28e5a785c0b4a7b8a30f9a8f78f838", 23_028_853),
        log: "client-1.12.xml",
        class_path: [64, 64, 58, 52],
        natives: [0; 4],
    },
    Version {
        id: "1.16.5",
        java: ("jre-legacy", 8),
        assets: (
            "1.16",
            "f3c4aa96e12951cd2781b3e1c0e8ab82bf719cf2",
            295_227,
            334_438_503,
        ),
        client: ("37fd3c903861eeff3bc24b71eed48f828b5269c8", 17_547_153),
        log: "client-1.12.xml",
        class_path: [33, 33, 34, 33],
        natives: [8, 8, 8, 8],
    },
    Version {
        id: "1.8.9",
        java: ("jre-legacy", 8),
        assets: (
            "1.8",
            "f6ad102bcaa53b1a58358f16e376d548d44933ec",
            78_494,
            114_885_064,
        ),
        client: ("3870888a6c3d349d3771a3e9d16c9bf5e076b908", 8_461_484),
        log: "client-1.7.xml",
        class_path: [30, 30, 30, 30],
        natives: [4, 4, 3, 2],
    },
];

#[test]
fn everything_in_the_recorded_files_is_understood() {
    for id in VERSIONS.into_iter().chain(FABRIC) {
        // `description` fails on a place that was not understood.
        assert_eq!(description(id).id(), id);
    }
}

#[test]
fn every_recorded_version_resolves_to_what_its_file_says() {
    assert_eq!(RECORDED.map(|version| version.id), VERSIONS);
    for version in RECORDED {
        let id = version.id;
        let computers = [windows(), windows_32(), macos(), linux()];
        for (number, computer) in computers.iter().enumerate() {
            let resolved = resolved(id, computer);

            assert_eq!(resolved.id, id);
            assert_eq!(resolved.kind.as_deref(), Some("release"));
            assert_eq!(resolved.main_class, "net.minecraft.client.main.Main");
            assert_eq!(
                (&*resolved.java.component, resolved.java.major),
                version.java,
                "{id}"
            );
            let assets = &resolved.asset_index;
            assert_eq!(
                (
                    &*assets.id,
                    assets.file.sha1.as_deref().unwrap(),
                    assets.file.size.unwrap(),
                    assets.total_size.unwrap()
                ),
                version.assets,
                "{id}"
            );
            assert!(
                assets.file.url.ends_with(&format!("/{}.json", assets.id)),
                "{}",
                assets.file.url
            );
            assert_eq!(resolved.client.version, resolved.id);
            let client = &resolved.client.file;
            assert_eq!(
                (client.sha1.as_deref().unwrap(), client.size.unwrap()),
                version.client,
                "{id}"
            );
            assert!(client.url.ends_with("/client.jar"), "{}", client.url);
            let logging = resolved.logging.as_ref().unwrap();
            assert_eq!(logging.id, version.log, "{id}");
            assert_eq!(logging.argument, "-Dlog4j.configurationFile=${path}");
            assert!(logging.file.sha1.is_some() && logging.file.size.is_some());

            assert_eq!(
                (resolved.libraries.len(), resolved.natives.len()),
                (version.class_path[number], version.natives[number]),
                "{id} on {computer:?}"
            );
            let files = resolved.libraries.iter().map(|library| &library.file);
            for file in files.chain(resolved.natives.iter().map(|native| &native.file)) {
                assert!(file.sha1.is_some() && file.size.is_some(), "{id}");
                assert!(file.url.starts_with("https://libraries.minecraft.net/"));
            }
            // The options end with the class path, which a launch fills in.
            assert_eq!(
                resolved.jvm[resolved.jvm.len() - 2..],
                ["-cp", "${classpath}"]
            );
        }
    }
}

#[test]
fn the_newest_format_has_folders_for_native_code_and_options_for_the_player_to_change() {
    let id = "26.4.1";
    let always = [
        "-XX:StackShadowPages=32",
        "--enable-native-access=ALL-UNNAMED",
        "--add-exports",
        "java.base/jdk.internal.misc=ALL-UNNAMED",
        "-Djava.library.path=${natives_directory}/java",
        "-Djna.tmpdir=${natives_directory}/jna",
        "-Dorg.lwjgl.system.SharedLibraryExtractPath=${natives_directory}/lwjgl",
        "-Dio.netty.native.workdir=${natives_directory}/netty",
        "-Dminecraft.launcher.brand=${launcher_name}",
        "-Dminecraft.launcher.version=${launcher_version}",
        "-cp",
        "${classpath}",
    ];

    let on_windows = resolved(id, &windows());
    assert_eq!(on_windows.jvm[0], HEAP_DUMP);
    assert_eq!(on_windows.jvm[1..], always);
    let on_32_bits = resolved(id, &windows_32());
    assert_eq!(
        on_32_bits.jvm[..4],
        [
            HEAP_DUMP,
            "-Xss1M",
            "-XX:+UnlockDiagnosticVMOptions",
            "-XX:-UseBASE64Intrinsics"
        ]
    );
    assert_eq!(on_32_bits.jvm[4..], always);
    let on_macos = resolved(id, &macos());
    assert_eq!(on_macos.jvm[0], "-XstartOnFirstThread");
    assert_eq!(on_macos.jvm[1..], always);
    assert_eq!(resolved(id, &linux()).jvm, always);

    // What Mojang suggests for the memory, with one garbage collector or the other.
    let for_all = [
        "-XX:ErgoHeapSizeLimit=4G",
        "-XX:MaxRAMPercentage=25",
        "-XX:+UseCompactObjectHeaders",
        "-XX:+AlwaysPreTouch",
        "-XX:+UseStringDeduplication",
    ];
    let old_windows = on(Os::Windows, Arch::X64, "10.0.17133");
    for computer in [windows(), macos(), linux(), old_windows.clone()] {
        let suggested = resolved(id, &computer).default_user_jvm;
        assert_eq!(suggested[..5], for_all);
        if computer == old_windows {
            assert_eq!(
                suggested[5..],
                [
                    "-XX:+UnlockExperimentalVMOptions",
                    "-XX:+UseG1GC",
                    "-XX:G1NewSizePercent=20",
                    "-XX:G1ReservePercent=20",
                    "-XX:MaxGCPauseMillis=50",
                    "-XX:G1HeapRegionSize=32M"
                ]
            );
        } else {
            assert_eq!(suggested[5..], ["-XX:+UseZGC"]);
        }
    }
    // The versions before it suggest nothing.
    for id in &VERSIONS[1..] {
        assert_eq!(resolved(id, &windows()).default_user_jvm, [""; 0]);
    }

    let class_path = on_windows.libraries;
    assert_eq!(
        class_path[0].path,
        "at/yawk/lz4/lz4-java/1.12.1-mojang/lz4-java-1.12.1-mojang.jar"
    );
    assert_eq!(class_path[0].name, "at.yawk.lz4:lz4-java:1.12.1-mojang");
    assert_eq!(
        class_path[74].path,
        "org/slf4j/slf4j-api/2.0.20/slf4j-api-2.0.20.jar"
    );
}

#[test]
fn the_options_of_the_game_follow_the_features_of_the_launch() {
    let plain = |id: &str, with_user_type: bool, with_client_id: bool| {
        let mut plain = vec![
            "--username",
            "${auth_player_name}",
            "--version",
            "${version_name}",
            "--gameDir",
            "${game_directory}",
            "--assetsDir",
            "${assets_root}",
            "--assetIndex",
            "${assets_index_name}",
            "--uuid",
            "${auth_uuid}",
            "--accessToken",
            "${auth_access_token}",
        ];
        if with_client_id {
            plain.extend(["--clientId", "${clientid}", "--xuid", "${auth_xuid}"]);
        }
        if with_user_type {
            plain.extend(["--userType", "${user_type}"]);
        }
        plain.extend(["--versionType", "${version_type}"]);
        assert_eq!(resolved(id, &windows()).game, plain, "{id}");
        plain.len()
    };
    let size = [
        "--width",
        "${resolution_width}",
        "--height",
        "${resolution_height}",
    ];

    for (id, with_user_type) in [("26.4.1", false), ("1.21.11", false), ("1.20.1", true)] {
        let plain = plain(id, with_user_type, true);
        let description = description(id);

        let features = [
            Feature::QuickPlaySingleplayer,
            Feature::CustomResolution,
            Feature::DemoUser,
        ];
        let game = description.resolve(&windows(), &features).unwrap().game;
        assert_eq!(game[plain], "--demo");
        assert_eq!(game[plain + 1..plain + 5], size);
        assert_eq!(
            game[plain + 5..],
            ["--quickPlaySingleplayer", "${quickPlaySingleplayer}"]
        );

        for (feature, options) in [
            (
                Feature::QuickPlaysSupport,
                ["--quickPlayPath", "${quickPlayPath}"],
            ),
            (
                Feature::QuickPlayMultiplayer,
                ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"],
            ),
            (
                Feature::QuickPlayRealms,
                ["--quickPlayRealms", "${quickPlayRealms}"],
            ),
        ] {
            let game = description.resolve(&windows(), &[feature]).unwrap().game;
            assert_eq!(game[plain..], options, "{id}");
        }
    }

    // Before quick play: the demo and the size of the window only.
    let plain = plain("1.16.5", true, false);
    let features = [Feature::CustomResolution, Feature::DemoUser];
    let game = description("1.16.5").resolve(&windows(), &features);
    let game = game.unwrap().game;
    assert_eq!(game[plain], "--demo");
    assert_eq!(game[plain + 1..], size);
    let with_quick_play = description("1.16.5").resolve(&windows(), &[Feature::QuickPlayRealms]);
    assert_eq!(with_quick_play.unwrap().game.len(), plain);
}

#[test]
fn the_versions_between_1_19_and_26_have_their_native_code_on_the_class_path() {
    for id in ["1.21.11", "1.20.1"] {
        let always = [
            "-Djava.library.path=${natives_directory}",
            "-Djna.tmpdir=${natives_directory}",
            "-Dorg.lwjgl.system.SharedLibraryExtractPath=${natives_directory}",
            "-Dio.netty.native.workdir=${natives_directory}",
            "-Dminecraft.launcher.brand=${launcher_name}",
            "-Dminecraft.launcher.version=${launcher_version}",
            "-cp",
            "${classpath}",
        ];
        let on_windows = resolved(id, &windows());
        assert_eq!(on_windows.jvm[0], HEAP_DUMP);
        assert_eq!(on_windows.jvm[1..], always);
        let on_32_bits = resolved(id, &windows_32());
        assert_eq!(
            on_32_bits.jvm[..4],
            [
                HEAP_DUMP,
                "-Xss1M",
                "-XX:+UnlockDiagnosticVMOptions",
                "-XX:-UseBASE64Intrinsics"
            ]
        );
        assert_eq!(on_32_bits.jvm[4..], always);
        let on_macos = resolved(id, &macos());
        assert_eq!(on_macos.jvm[0], "-XstartOnFirstThread");
        assert_eq!(on_macos.jvm[1..], always);
        assert_eq!(resolved(id, &linux()).jvm, always);

        // The native code is a library like the others, for the system it is made for.
        let native = |resolved: &Resolved, system: &str| {
            let paths = paths(&resolved.libraries);
            let natives = paths.iter().filter(|path| path.contains("-natives-"));
            let of_the_system = natives.clone().filter(|path| path.contains(system));
            assert!(natives.clone().count() > 0, "{id}");
            assert_eq!(natives.count(), of_the_system.count(), "{id} for {system}");
        };
        native(&on_windows, "-natives-windows");
        native(&on_macos, "-natives-macos");
        native(&resolved(id, &linux()), "-natives-linux");
    }

    let class_path = resolved("1.20.1", &macos()).libraries;
    assert_eq!(
        class_path[0].path,
        "ca/weblite/java-objc-bridge/1.1/java-objc-bridge-1.1.jar"
    );
    let class_path = resolved("1.20.1", &windows()).libraries;
    assert_eq!(
        class_path[0].path,
        "com/github/oshi/oshi-core/6.2.2/oshi-core-6.2.2.jar"
    );
    assert_eq!(
        class_path[63].path,
        "org/slf4j/slf4j-api/2.0.1/slf4j-api-2.0.1.jar"
    );
}

#[test]
fn the_versions_before_1_19_name_their_native_code_apart() {
    let id = "1.16.5";
    let always = [
        "-Djava.library.path=${natives_directory}",
        "-Dminecraft.launcher.brand=${launcher_name}",
        "-Dminecraft.launcher.version=${launcher_version}",
        "-cp",
        "${classpath}",
    ];
    let on_windows = resolved(id, &windows());
    assert_eq!(
        on_windows.jvm[..3],
        [HEAP_DUMP, "-Dos.name=Windows 10", "-Dos.version=10.0"]
    );
    assert_eq!(on_windows.jvm[3..], always);
    let on_windows_7 = resolved(id, &on(Os::Windows, Arch::X86, "6.1.7601"));
    assert_eq!(on_windows_7.jvm[..2], [HEAP_DUMP, "-Xss1M"]);
    assert_eq!(on_windows_7.jvm[2..], always);
    let on_macos = resolved(id, &macos());
    assert_eq!(on_macos.jvm[0], "-XstartOnFirstThread");
    assert_eq!(on_macos.jvm[1..], always);
    assert_eq!(resolved(id, &linux()).jvm, always);

    // macOS gets another version of the same libraries than the other two.
    let first_and_last = |resolved: &Resolved| {
        let natives = &resolved.natives;
        (natives[0].path.clone(), natives[7].path.clone())
    };
    assert_eq!(
        first_and_last(&on_windows),
        (
            "org/lwjgl/lwjgl/3.2.2/lwjgl-3.2.2-natives-windows.jar".to_owned(),
            "com/mojang/text2speech/1.11.3/text2speech-1.11.3-natives-windows.jar".to_owned()
        )
    );
    assert_eq!(
        first_and_last(&on_macos),
        (
            "org/lwjgl/lwjgl/3.2.1/lwjgl-3.2.1-natives-macos.jar".to_owned(),
            "ca/weblite/java-objc-bridge/1.0.0/java-objc-bridge-1.0.0-natives-osx.jar".to_owned()
        )
    );
    assert_eq!(
        first_and_last(&resolved(id, &linux())),
        (
            "org/lwjgl/lwjgl/3.2.2/lwjgl-3.2.2-natives-linux.jar".to_owned(),
            "com/mojang/text2speech/1.11.3/text2speech-1.11.3-natives-linux.jar".to_owned()
        )
    );
    let unpacked = on_windows.natives.iter();
    let with_exclusions = unpacked.filter(|native| native.exclude == ["META-INF/"]);
    assert_eq!(with_exclusions.count(), 1);

    let class_path = paths(&on_windows.libraries);
    assert_eq!(class_path[0], "com/mojang/patchy/1.3.9/patchy-1.3.9.jar");
    assert_eq!(
        class_path[32],
        "com/mojang/text2speech/1.11.3/text2speech-1.11.3.jar"
    );
    assert!(class_path.contains(&"org/lwjgl/lwjgl/3.2.2/lwjgl-3.2.2.jar"));
    assert!(!class_path.iter().any(|path| path.contains("natives")));
    let on_macos = paths(&on_macos.libraries);
    assert!(on_macos.contains(&"org/lwjgl/lwjgl/3.2.1/lwjgl-3.2.1.jar"));
    assert!(!on_macos.contains(&"org/lwjgl/lwjgl/3.2.2/lwjgl-3.2.2.jar"));
    assert_eq!(
        on_macos[33],
        "ca/weblite/java-objc-bridge/1.0.0/java-objc-bridge-1.0.0.jar"
    );
}

#[test]
fn the_oldest_format_has_one_line_of_options_and_none_for_java() {
    let id = "1.8.9";
    let on_windows = resolved(id, &windows());

    let line = [
        "--username",
        "${auth_player_name}",
        "--version",
        "${version_name}",
        "--gameDir",
        "${game_directory}",
        "--assetsDir",
        "${assets_root}",
        "--assetIndex",
        "${assets_index_name}",
        "--uuid",
        "${auth_uuid}",
        "--accessToken",
        "${auth_access_token}",
        "--userProperties",
        "${user_properties}",
        "--userType",
        "${user_type}",
    ];
    assert_eq!(on_windows.game, line);
    let features = [Feature::DemoUser, Feature::CustomResolution];
    let game = description(id).resolve(&windows(), &features).unwrap().game;
    assert_eq!(game[..18], line);
    assert_eq!(
        game[18..],
        [
            "--demo",
            "--width",
            "${resolution_width}",
            "--height",
            "${resolution_height}"
        ]
    );

    // The launcher gives Java what the description of 1.16.5 spells out.
    for computer in [
        windows(),
        windows_32(),
        macos(),
        linux(),
        on(Os::Windows, Arch::X64, "6.1.7601"),
    ] {
        assert_eq!(
            resolved(id, &computer).jvm,
            resolved("1.16.5", &computer).jvm,
            "{computer:?}"
        );
    }

    let natives = |computer: &Computer| -> Vec<String> {
        let natives = resolved(id, computer).natives.into_iter();
        natives.map(|native| native.path).collect()
    };
    assert_eq!(
        natives(&windows()),
        [
            "org/lwjgl/lwjgl/lwjgl-platform/2.9.4-nightly-20150209/\
             lwjgl-platform-2.9.4-nightly-20150209-natives-windows.jar",
            "net/java/jinput/jinput-platform/2.0.5/jinput-platform-2.0.5-natives-windows.jar",
            "tv/twitch/twitch-platform/6.5/twitch-platform-6.5-natives-windows-64.jar",
            "tv/twitch/twitch-external-platform/4.5/\
             twitch-external-platform-4.5-natives-windows-64.jar",
        ]
    );
    let on_32_bits = natives(&windows_32());
    assert_eq!(
        on_32_bits[2..],
        [
            "tv/twitch/twitch-platform/6.5/twitch-platform-6.5-natives-windows-32.jar",
            "tv/twitch/twitch-external-platform/4.5/\
             twitch-external-platform-4.5-natives-windows-32.jar",
        ]
    );
    assert_eq!(
        natives(&macos()),
        [
            "org/lwjgl/lwjgl/lwjgl-platform/2.9.2-nightly-20140822/\
             lwjgl-platform-2.9.2-nightly-20140822-natives-osx.jar",
            "net/java/jinput/jinput-platform/2.0.5/jinput-platform-2.0.5-natives-osx.jar",
            "tv/twitch/twitch-platform/6.5/twitch-platform-6.5-natives-osx.jar",
        ]
    );
    assert_eq!(
        natives(&linux()),
        [
            "org/lwjgl/lwjgl/lwjgl-platform/2.9.4-nightly-20150209/\
             lwjgl-platform-2.9.4-nightly-20150209-natives-linux.jar",
            "net/java/jinput/jinput-platform/2.0.5/jinput-platform-2.0.5-natives-linux.jar",
        ]
    );
    for native in on_windows.natives {
        assert_eq!(native.exclude, ["META-INF/"], "{}", native.name);
    }
    let class_path = paths(&on_windows.libraries);
    assert_eq!(class_path[0], "com/mojang/netty/1.8.8/netty-1.8.8.jar");
    assert_eq!(class_path[29], "tv/twitch/twitch/6.5/twitch-6.5.jar");
}

#[test]
fn a_fabric_profile_lies_over_the_version_it_builds_on() {
    let fabric = [
        "org/ow2/asm/asm/9.10.1/asm-9.10.1.jar",
        "org/ow2/asm/asm-analysis/9.10.1/asm-analysis-9.10.1.jar",
        "org/ow2/asm/asm-commons/9.10.1/asm-commons-9.10.1.jar",
        "org/ow2/asm/asm-tree/9.10.1/asm-tree-9.10.1.jar",
        "org/ow2/asm/asm-util/9.10.1/asm-util-9.10.1.jar",
        "net/fabricmc/sponge-mixin/0.17.5+mixin.0.8.7/sponge-mixin-0.17.5+mixin.0.8.7.jar",
    ];
    // From 26.1 on the game names its classes itself, and Fabric needs no library that maps them.
    for (game, mapped) in [("26.4.1", false), ("1.20.1", true)] {
        let alone = resolved(game, &windows());

        let both = with_fabric(game).resolve(&windows(), &[]).unwrap();

        assert_eq!(both.id, format!("fabric-loader-0.20.1-{game}"));
        assert_eq!(both.kind.as_deref(), Some("release"));
        assert_eq!(
            both.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        // What Fabric does not say is the game's.
        assert_eq!(both.java, alone.java);
        assert_eq!(both.asset_index, alone.asset_index);
        assert_eq!(both.client, alone.client);
        assert_eq!(both.logging, alone.logging);
        assert_eq!(both.natives, alone.natives);
        assert_eq!(both.game, alone.game);
        assert_eq!(both.default_user_jvm, alone.default_user_jvm);

        // The options of Java of the game, and then Fabric's.
        let of_the_game = alone.jvm.len();
        assert_eq!(both.jvm[..of_the_game], alone.jvm);
        assert_eq!(
            both.jvm[of_the_game..],
            [
                "-XX:+UnlockDiagnosticVMOptions",
                "-XX:-UseBASE64Intrinsics",
                "-DFabricMcEmu= net.minecraft.client.main.Main "
            ]
        );

        // Fabric's libraries, and then the game's.
        let class_path = paths(&both.libraries);
        assert_eq!(class_path[..6], fabric);
        let own = if mapped {
            assert_eq!(
                class_path[6],
                format!("net/fabricmc/intermediary/{game}/intermediary-{game}.jar")
            );
            8
        } else {
            7
        };
        assert_eq!(
            class_path[own - 1],
            "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar"
        );
        assert_eq!(both.libraries[own..], alone.libraries);
        let asm = &both.libraries[0];
        assert_eq!(
            asm.file,
            Remote {
                url: "https://maven.fabricmc.net/org/ow2/asm/asm/9.10.1/asm-9.10.1.jar".to_owned(),
                sha1: Some("ada2141c0cc52ee8f5c48cd5fa4ce0e794f22236".to_owned()),
                size: Some(126_151),
            }
        );
        // Fabric gives no hash for these two.
        for library in &both.libraries[6..own] {
            assert_eq!((&library.file.sha1, library.file.size), (&None, None));
            assert!(
                library
                    .file
                    .url
                    .starts_with("https://maven.fabricmc.net/net/fabricmc/")
            );
        }
    }
}

#[test]
fn a_description_that_inherits_cannot_be_resolved_by_itself() {
    let fabric = description(FABRIC[0]);

    let error = fabric.resolve(&windows(), &[]).unwrap_err();

    assert_eq!(error.code, ErrorCode::Internal);
    assert_eq!(
        error.detail,
        "the description of fabric-loader-0.20.1-26.4.1 was not laid over 26.4.1"
    );
}

fn file(path: &str) -> Value {
    json!({ "path": path, "sha1": "ada2141c0cc52ee8f5c48cd5fa4ce0e794f22236", "size": 1,
        "url": format!("https://libraries.minecraft.net/{path}") })
}

fn listed(name: &str, path: &str) -> Value {
    json!({ "name": name, "downloads": { "artifact": file(path) } })
}

/// A small version of the game that has everything a version needs.
fn game(id: &str) -> Value {
    json!({
        "id": id,
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "javaVersion": { "component": "java-runtime-gamma", "majorVersion": 17 },
        "assetIndex": { "id": "5", "sha1": "ef481936bccc3dc35f79e95357c2e5d8ea968935",
            "size": 2, "totalSize": 3, "url": "https://piston-meta.mojang.com/5.json" },
        "downloads": { "client": { "sha1": "0c3ec587af28e5a785c0b4a7b8a30f9a8f78f838", "size": 4,
            "url": "https://piston-data.mojang.com/client.jar" } },
        "libraries": [listed("org.ow2.asm:asm:9.6", "org/ow2/asm/asm/9.6/asm-9.6.jar"),
            listed("com.mojang:brigadier:1.1.8", "com/mojang/brigadier/1.1.8/brigadier-1.1.8.jar")],
        "arguments": { "game": ["--username", "${auth_player_name}"],
            "jvm": ["-cp", "${classpath}"] },
    })
}

fn with(mut file: Value, key: &str, value: Value) -> Value {
    file[key] = value;
    file
}

fn without(mut file: Value, key: &str) -> Value {
    file.as_object_mut().unwrap().remove(key);
    file
}

#[test]
fn a_library_follows_the_features_of_the_launch() {
    let for_the_demo = json!({ "name": "com.example:demo:1.0",
        "downloads": { "artifact": file("com/example/demo/1.0/demo-1.0.jar") },
        "rules": [{ "action": "allow", "features": { "is_demo_user": true } }] });
    let not_for_the_demo = json!({ "name": "com.example:whole:1.0",
        "downloads": { "artifact": file("com/example/whole/1.0/whole-1.0.jar") },
        "rules": [{ "action": "allow", "features": { "is_demo_user": false } }] });
    let libraries = json!([
        listed("org.ow2.asm:asm:9.6", "org/ow2/asm/asm/9.6/asm-9.6.jar"),
        for_the_demo,
        not_for_the_demo,
    ]);
    let description = made_up(&with(game("1.20.1"), "libraries", libraries));

    let whole = description.resolve(&windows(), &[]).unwrap();
    let demo = description
        .resolve(&windows(), &[Feature::DemoUser])
        .unwrap();
    let with_a_size = description
        .resolve(&windows(), &[Feature::CustomResolution])
        .unwrap();

    assert_eq!(
        paths(&whole.libraries),
        [
            "org/ow2/asm/asm/9.6/asm-9.6.jar",
            "com/example/whole/1.0/whole-1.0.jar"
        ]
    );
    assert_eq!(
        paths(&demo.libraries),
        [
            "org/ow2/asm/asm/9.6/asm-9.6.jar",
            "com/example/demo/1.0/demo-1.0.jar"
        ]
    );
    assert_eq!(paths(&with_a_size.libraries), paths(&whole.libraries));
}

#[test]
fn a_description_may_name_each_server_that_game_files_come_from() {
    for host in [
        "piston-meta.mojang.com",
        "piston-data.mojang.com",
        "launchermeta.mojang.com",
        "launcher.mojang.com",
        "libraries.minecraft.net",
        "resources.download.minecraft.net",
        "maven.fabricmc.net",
    ] {
        let from_there = json!([{ "name": "a:b:1", "url": format!("https://{host}/") }]);
        let description = made_up(&with(game("1.20.1"), "libraries", from_there));

        let resolved = description.resolve(&windows(), &[]).unwrap();
        assert_eq!(
            resolved.libraries[0].file.url,
            format!("https://{host}/a/b/1/b-1.jar")
        );
    }
    assert_eq!(hosts().len(), 7);
}

#[test]
fn a_library_on_top_that_its_rules_leave_out_replaces_nothing_from_below() {
    let loader = json!({ "id": "loader-1.20.1", "inheritsFrom": "1.20.1",
        "libraries": [{ "name": "org.ow2.asm:asm:9.10.1", "url": "https://maven.fabricmc.net/",
            "rules": [{ "action": "allow", "os": { "name": "osx" } }] }] });

    let both = made_up(&loader).over(made_up(&game("1.20.1")));

    let on_windows = both.resolve(&windows(), &[]).unwrap();
    assert_eq!(
        paths(&on_windows.libraries),
        [
            "org/ow2/asm/asm/9.6/asm-9.6.jar",
            "com/mojang/brigadier/1.1.8/brigadier-1.1.8.jar"
        ]
    );
    let on_macos = both.resolve(&macos(), &[]).unwrap();
    assert_eq!(
        paths(&on_macos.libraries),
        [
            "org/ow2/asm/asm/9.10.1/asm-9.10.1.jar",
            "com/mojang/brigadier/1.1.8/brigadier-1.1.8.jar"
        ]
    );
}

#[test]
fn a_description_with_options_of_the_game_alone_leaves_those_of_java_to_the_launcher() {
    let alone = with(game("1.20.1"), "arguments", json!({ "game": ["--demo"] }));
    let on_top = json!({ "id": "loader-1.20.1", "inheritsFrom": "1.20.1",
        "arguments": { "game": ["--loader", "--more"] } });

    let resolved = made_up(&alone).resolve(&windows(), &[]).unwrap();
    let both = made_up(&on_top).over(made_up(&game("1.20.1")));
    let both = both.resolve(&windows(), &[]).unwrap();

    assert_eq!(resolved.game, ["--demo"]);
    assert!(
        resolved.jvm.contains(&"${classpath}".to_owned()),
        "{:?}",
        resolved.jvm
    );
    assert!(
        resolved
            .jvm
            .contains(&"-Djava.library.path=${natives_directory}".to_owned())
    );
    assert_eq!(both.jvm, ["-cp", "${classpath}"]);
    assert_eq!(
        both.game,
        ["--username", "${auth_player_name}", "--loader", "--more"]
    );

    // Null is as good as missing, and nothing of it is left over.
    let null = with(
        game("1.20.1"),
        "arguments",
        json!({ "game": ["--demo"], "jvm": null }),
    );
    let (null, notes) = read(null.to_string().as_bytes(), &hosts()).unwrap();
    assert_eq!(notes, Notes::default());
    assert_eq!(null.resolve(&windows(), &[]).unwrap().jvm, resolved.jvm);

    // An empty list is one that names no options, and not a list that is missing.
    let empty = with(
        game("1.20.1"),
        "arguments",
        json!({ "game": ["--demo"], "jvm": [] }),
    );
    let empty = made_up(&empty).resolve(&windows(), &[]).unwrap();
    assert_eq!(empty.jvm, [""; 0]);
}

#[test]
fn two_descriptions_that_lie_over_one_another_still_need_the_one_they_build_on() {
    let top = json!({ "id": "top", "inheritsFrom": "middle",
        "arguments": { "game": ["--top"] } });
    let middle = json!({ "id": "middle", "inheritsFrom": "1.20.1",
        "minecraftArguments": "--middle" });

    let both = made_up(&top).over(made_up(&middle));

    let error = both.resolve(&windows(), &[]).unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
    assert_eq!(
        error.detail,
        "the description of top was not laid over 1.20.1"
    );
    // The one line in the middle stands for all options, also with those of the top behind it.
    let all = both.over(made_up(&game("1.20.1")));
    let all = all.resolve(&windows(), &[]).unwrap();
    assert_eq!(all.game, ["--middle", "--top"]);

    // A list in the middle does not, and the options of the bottom come first.
    let middle = json!({ "id": "middle", "inheritsFrom": "1.20.1",
        "arguments": { "game": ["--middle"] } });
    let both = made_up(&top).over(made_up(&middle));
    let all = both.over(made_up(&game("1.20.1")));
    let all = all.resolve(&windows(), &[]).unwrap();
    assert_eq!(
        all.game,
        ["--username", "${auth_player_name}", "--middle", "--top"]
    );
}

#[test]
fn a_library_that_both_have_is_taken_from_the_description_on_top() {
    let loader = json!({ "id": "loader-1.20.1", "inheritsFrom": "1.20.1",
        "mainClass": "loader.Main",
        "libraries": [
            { "name": "org.ow2.asm:asm:9.10.1", "url": "https://maven.fabricmc.net/" },
            { "name": "net.fabricmc:fabric-loader:0.20.1", "url": "https://maven.fabricmc.net/" }] });

    let both = made_up(&loader).over(made_up(&game("1.20.1")));

    let resolved = both.resolve(&windows(), &[]).unwrap();
    assert_eq!(
        paths(&resolved.libraries),
        [
            "org/ow2/asm/asm/9.10.1/asm-9.10.1.jar",
            "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar",
            "com/mojang/brigadier/1.1.8/brigadier-1.1.8.jar"
        ]
    );
    assert_eq!(resolved.main_class, "loader.Main");
    // No options of its own: the ones from below stay.
    assert_eq!(resolved.jvm, ["-cp", "${classpath}"]);
    assert_eq!(resolved.game, ["--username", "${auth_player_name}"]);
}

#[test]
fn the_one_line_of_an_old_description_on_top_stands_for_all_options_of_the_game() {
    let old_loader = json!({ "id": "old-loader", "inheritsFrom": "1.8.9",
        "mainClass": "net.minecraft.launchwrapper.Launch",
        "minecraftArguments": "--username ${auth_player_name} --tweakClass loader.Tweaker" });
    let old_game = with(
        without(game("1.8.9"), "arguments"),
        "minecraftArguments",
        json!("--username ${auth_player_name} --userType ${user_type}"),
    );

    let both = made_up(&old_loader).over(made_up(&old_game));

    let resolved = both.resolve(&windows(), &[Feature::DemoUser]).unwrap();
    assert_eq!(
        resolved.game,
        [
            "--username",
            "${auth_player_name}",
            "--tweakClass",
            "loader.Tweaker",
            "--demo"
        ]
    );
    // Neither names options for Java.
    assert_eq!(resolved.jvm, self::resolved("1.8.9", &windows()).jvm);
}

#[test]
fn options_on_top_of_an_old_description_follow_the_ones_the_launcher_gives_it() {
    let loader = json!({ "id": "loader-1.8.9", "inheritsFrom": "1.8.9",
        "arguments": { "game": ["--loader"], "jvm": ["-Dloader=true"] } });
    let old_game = with(
        without(game("1.8.9"), "arguments"),
        "minecraftArguments",
        json!("--username ${auth_player_name}"),
    );

    let both = made_up(&loader).over(made_up(&old_game));

    let resolved = both.resolve(&linux(), &[Feature::DemoUser]).unwrap();
    let of_the_launcher = self::resolved("1.8.9", &linux()).jvm;
    assert_eq!(resolved.jvm[..of_the_launcher.len()], of_the_launcher);
    assert_eq!(resolved.jvm[of_the_launcher.len()..], ["-Dloader=true"]);
    assert_eq!(
        resolved.game,
        ["--username", "${auth_player_name}", "--demo", "--loader"]
    );
}

#[test]
fn three_descriptions_lie_over_one_another_in_their_order() {
    let top = json!({ "id": "top", "inheritsFrom": "middle", "type": "modified",
        "arguments": { "game": ["--top"], "jvm": ["-Dtop"],
            "default-user-jvm": [{ "value": ["-Xmx2G"] }] },
        "libraries": [{ "name": "a:top:1", "url": "https://maven.fabricmc.net/" }] });
    let middle = json!({ "id": "middle", "inheritsFrom": "1.20.1", "mainClass": "middle.Main",
        "javaVersion": { "component": "java-runtime-delta", "majorVersion": 21 },
        "arguments": { "game": ["--middle"], "jvm": ["-Dmiddle"] },
        "libraries": [{ "name": "a:middle:1", "url": "https://maven.fabricmc.net/" }] });
    let bottom = with(
        game("1.20.1"),
        "arguments",
        json!({ "game": ["--bottom"], "jvm": ["-Dbottom"],
            "default-user-jvm": [{ "value": ["-Xmx4G"] }] }),
    );

    let lower = made_up(&middle).over(made_up(&bottom));
    let all = made_up(&top).over(lower.clone());

    let resolved = all.resolve(&windows(), &[]).unwrap();
    assert_eq!(resolved.id, "top");
    assert_eq!(resolved.kind.as_deref(), Some("modified"));
    assert_eq!(resolved.main_class, "middle.Main");
    assert_eq!(resolved.java.major, 21);
    assert_eq!(resolved.asset_index.id, "5");
    assert_eq!(resolved.game, ["--bottom", "--middle", "--top"]);
    assert_eq!(resolved.jvm, ["-Dbottom", "-Dmiddle", "-Dtop"]);
    assert_eq!(resolved.default_user_jvm, ["-Xmx2G"]);
    let class_path = paths(&resolved.libraries);
    assert_eq!(
        class_path[..2],
        ["a/top/1/top-1.jar", "a/middle/1/middle-1.jar"]
    );
    assert_eq!(class_path.len(), 4);

    // What the one on top does not suggest is suggested from below.
    let lower = lower.resolve(&windows(), &[]).unwrap();
    assert_eq!(lower.id, "middle");
    assert_eq!(lower.kind.as_deref(), Some("release"));
    assert_eq!(lower.default_user_jvm, ["-Xmx4G"]);
}

#[test]
fn a_version_needs_a_main_class_the_game_and_its_assets() {
    for (key, missing) in [
        ("mainClass", "mainClass"),
        ("assetIndex", "assetIndex"),
        ("downloads", "downloads.client"),
    ] {
        let description = made_up(&without(game("1.20.1"), key));

        let error = description.resolve(&windows(), &[]).unwrap_err();

        assert_eq!(error.code, ErrorCode::WrongContent);
        assert_eq!(
            &*error.message,
            "MC Launcher does not understand the files of this game version. Update MC Launcher, \
             or choose another game version."
        );
        assert_eq!(
            error.detail,
            format!("the description of 1.20.1: {missing} is missing")
        );
    }
}

#[test]
fn a_version_that_names_no_java_gets_the_old_one() {
    let description = made_up(&without(game("1.6.4"), "javaVersion"));

    let resolved = description.resolve(&windows(), &[]).unwrap();

    assert_eq!(
        resolved.java,
        Java {
            component: "jre-legacy".to_owned(),
            major: 8
        }
    );
    assert_eq!(resolved.logging, None);
    assert_eq!(resolved.natives, []);
}

#[test]
fn a_library_whose_native_code_is_not_there_makes_the_version_unusable_on_that_system_only() {
    let broken = json!({ "name": "a:b:1", "natives": { "windows": "natives-windows" },
        "downloads": { "classifiers": {} } });
    let description = made_up(&with(game("1.8.9"), "libraries", json!([broken])));

    let error = description.resolve(&windows(), &[]).unwrap_err();

    assert_eq!(error.code, ErrorCode::WrongContent);
    assert_eq!(
        error.detail,
        "the description of 1.8.9: the library a:b:1 has no native code \"natives-windows\""
    );
    assert!(description.resolve(&linux(), &[]).is_ok());
}

#[test]
fn what_a_file_has_that_is_not_known_is_noted_and_the_rest_is_read() {
    let mut file = game("27.1");
    file["jar"] = json!("27.1");
    file["arguments"]["agents"] = json!([]);
    file["downloads"]["client"]["sha256"] = json!("00");
    file["downloads"]["client_assets"] = json!({});
    file["javaVersion"]["vendor"] = json!("any");
    file["assetIndex"]["mirror"] = json!("no");
    file["logging"] = json!({ "server": {}, "client": { "argument": "-Dlog=${path}",
        "type": "log4j2-xml", "rotate": true,
        "file": { "id": "client.xml", "sha1": "ef481936bccc3dc35f79e95357c2e5d8ea968935",
            "size": 1, "url": "https://piston-data.mojang.com/client.xml", "lines": 9 } } });
    file["arguments"]["game"] = json!([{ "value": "--new", "since": 27,
        "rules": [{ "action": "allow", "features": { "is_new": true } }] }]);

    let (description, not_understood) = read(file.to_string().as_bytes(), &hosts()).unwrap();

    assert_eq!(not_understood.more, 0);
    assert_eq!(
        not_understood.places,
        [
            "arguments.agents",
            "arguments.game[0].rules[0].features.is_new: \"is_new\"",
            "arguments.game[0].since",
            "assetIndex.mirror",
            "downloads.client.sha256",
            "downloads.client_assets",
            "jar",
            "javaVersion.vendor",
            "logging.client.file.lines",
            "logging.client.rotate",
            "logging.server",
        ]
    );
    let resolved = description.resolve(&windows(), &[]).unwrap();
    assert_eq!(resolved.id, "27.1");
    assert_eq!(resolved.game, [""; 0]);
    assert_eq!(resolved.logging.unwrap().id, "client.xml");
}

#[test]
fn a_file_that_cannot_be_right_is_refused_with_the_place_of_the_fault() {
    let good = game("1.20.1");
    let nested = |key: &str, inner: &str, value: Value| {
        let mut file = good.clone();
        file[key][inner] = value;
        file
    };
    let client = |inner: &str, value: Value| {
        let mut file = good.clone();
        file["downloads"]["client"][inner] = value;
        file
    };
    for (file, fault) in [
        (json!([]), "the file is no object"),
        (without(good.clone(), "id"), "id is missing"),
        (with(good.clone(), "id", json!(26)), "id is no text"),
        (
            with(good.clone(), "id", json!("../1.20.1")),
            "id: \"../1.20.1\" cannot be the name of a file or a folder",
        ),
        (
            with(good.clone(), "inheritsFrom", json!("a/b")),
            "inheritsFrom: \"a/b\" cannot be the name of a file or a folder",
        ),
        (
            with(good.clone(), "mainClass", json!(["Main"])),
            "mainClass is no text",
        ),
        (
            nested("javaVersion", "component", json!("../java")),
            "javaVersion.component: \"../java\" cannot be the name of a file or a folder",
        ),
        (
            nested("javaVersion", "component", json!("java runtime")),
            "javaVersion.component: \"java runtime\" cannot be the name of a file or a folder",
        ),
        (
            nested("javaVersion", "majorVersion", json!("17")),
            "javaVersion.majorVersion is no whole number from 0 on",
        ),
        (
            nested("javaVersion", "majorVersion", json!(4_294_967_296_u64)),
            "javaVersion.majorVersion is no version of Java",
        ),
        (
            nested("assetIndex", "id", json!("..")),
            "assetIndex.id: \"..\" cannot be the name of a file or a folder",
        ),
        (
            nested("assetIndex", "url", json!("https://example.org/5.json")),
            "assetIndex.url: \"https://example.org/5.json\" is not on a server that game files \
             come from",
        ),
        (
            nested("assetIndex", "sha1", json!("ef48")),
            "assetIndex.sha1 is no SHA-1 of 40 hexadecimal digits",
        ),
        (
            nested("assetIndex", "sha1", Value::Null),
            "assetIndex.sha1 is missing",
        ),
        (
            client(
                "url",
                json!("http://piston-data.mojang.com.example.org/client.jar"),
            ),
            "downloads.client.url: \"http://piston-data.mojang.com.example.org/client.jar\" is \
             not on a server that game files come from",
        ),
        (
            client("size", json!(-1)),
            "downloads.client.size is no whole number from 0 on",
        ),
        (
            client("size", Value::Null),
            "downloads.client.size is missing",
        ),
        (
            with(good.clone(), "libraries", json!({})),
            "libraries is no list",
        ),
        (
            with(good.clone(), "libraries", json!([{ "name": "a:b" }])),
            "libraries[0].name: \"a:b\" is no name of a library",
        ),
        (
            with(good.clone(), "arguments", json!([])),
            "arguments is no object",
        ),
        (
            nested("arguments", "jvm", json!([1])),
            "arguments.jvm[0] is neither a text nor an object",
        ),
        (
            nested("arguments", "default-user-jvm", json!("-Xmx2G")),
            "arguments.default-user-jvm is no list",
        ),
        (
            with(good.clone(), "minecraftArguments", json!(1)),
            "minecraftArguments is no text",
        ),
        (
            with(
                good.clone(),
                "logging",
                json!({ "client": { "argument": "-Dlog=${path}", "file": { "id": "a/b.xml",
                    "sha1": "ef481936bccc3dc35f79e95357c2e5d8ea968935", "size": 1,
                    "url": "https://piston-data.mojang.com/b.xml" } } }),
            ),
            "logging.client.file.id: \"a/b.xml\" cannot be the name of a file or a folder",
        ),
    ] {
        let read = read(file.to_string().as_bytes(), &hosts());
        assert_eq!(read.unwrap_err(), fault);
    }

    let no_json = read(b"<html>", &hosts()).unwrap_err();
    assert!(no_json.starts_with("expected value"), "{no_json}");
}

#[test]
fn what_the_description_on_top_brings_counts_before_what_is_below() {
    let remote = |name: &str| {
        json!({ "sha1": "1".repeat(40), "size": 1,
        "url": format!("https://piston-meta.mojang.com/{name}") })
    };
    let mut index = remote("top-index.json");
    index["id"] = json!("top");
    let mut log_file = remote("top-log.xml");
    log_file["id"] = json!("top-log.xml");
    let below = with(
        game("1.20.1"),
        "logging",
        json!({ "client": { "argument": "-Dbelow=${path}", "type": "log4j2-xml",
            "file": { "id": "below.xml", "sha1": "2".repeat(40), "size": 2,
                "url": "https://piston-data.mojang.com/below.xml" } } }),
    );
    let on_top = json!({ "id": "top-1.20.1", "inheritsFrom": "1.20.1", "type": "modified",
        "javaVersion": { "component": "java-runtime-top", "majorVersion": 21 },
        "assetIndex": index,
        "downloads": { "client": remote("top-client.jar") },
        "logging": { "client": { "argument": "-Dtop=${path}", "type": "log4j2-xml",
            "file": log_file } } });

    let alone = made_up(&below).resolve(&windows(), &[]).unwrap();
    let both = made_up(&on_top).over(made_up(&below));
    let both = both.resolve(&windows(), &[]).unwrap();

    assert_eq!(alone.asset_index.id, "5");
    assert_eq!(alone.logging.unwrap().id, "below.xml");
    assert_eq!(both.kind.as_deref(), Some("modified"));
    assert_eq!(
        (&*both.java.component, both.java.major),
        ("java-runtime-top", 21)
    );
    assert_eq!(both.asset_index.id, "top");
    assert_eq!(
        both.asset_index.file.url,
        "https://piston-meta.mojang.com/top-index.json"
    );
    assert_eq!(
        both.client.file.url,
        "https://piston-meta.mojang.com/top-client.jar"
    );
    let logging = both.logging.unwrap();
    assert_eq!(
        (&*logging.id, &*logging.argument),
        ("top-log.xml", "-Dtop=${path}")
    );
    // And what it does not bring is from below.
    assert_eq!(both.main_class, "net.minecraft.client.main.Main");
}

#[test]
fn a_long_name_or_path_in_a_fault_is_shown_by_its_beginning() {
    let long = "a".repeat(5000);
    let shown = "a".repeat(200);
    let mut library = listed("a:b:1", "a/b/1/b-1.jar");
    library["downloads"]["artifact"]["path"] = json!(format!("{long}/../b.jar"));
    for (file, fault) in [
        (
            with(game("1.20.1"), "id", json!(long)),
            format!("id: {shown:?} cannot be the name of a file or a folder"),
        ),
        (
            with(game("1.20.1"), "libraries", json!([library])),
            format!(
                "libraries[0].downloads.artifact.path: {shown:?} is no path below the folder of \
                 the libraries"
            ),
        ),
    ] {
        let read = read(file.to_string().as_bytes(), &hosts());
        assert_eq!(read.unwrap_err(), fault);
    }
}

#[test]
fn a_description_with_both_kinds_of_options_counts_by_its_list() {
    let both = with(
        game("1.13"),
        "minecraftArguments",
        json!("--username ${auth_player_name} --old"),
    );

    let resolved = made_up(&both).resolve(&windows(), &[Feature::DemoUser]);

    assert_eq!(
        resolved.unwrap().game,
        ["--username", "${auth_player_name}"]
    );
}

#[test]
fn the_same_file_is_the_same_description_for_another_server_that_is_allowed() {
    let other_hosts = ["127.0.0.1".to_owned()];
    let mut local = game("1.20.1");
    local["downloads"]["client"]["url"] = json!("http://127.0.0.1:4000/client.jar");

    let refused = read(local.to_string().as_bytes(), &hosts());
    assert!(refused.unwrap_err().starts_with("downloads.client.url"));
    let refused = read(local.to_string().as_bytes(), &other_hosts);
    assert!(refused.unwrap_err().starts_with("assetIndex.url"));
}
