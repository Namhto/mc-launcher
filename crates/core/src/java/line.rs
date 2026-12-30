//! What a player types or pastes as further options of Java, taken apart into one row for each. The rules are below
//! "A line of Java options" in `docs/knowledge/rules.md`.

use super::TAKES_THE_NEXT;

/// The options of a line, each as Java gets it. What is no option of Java is left out: the program before the first
/// one, and from the class of the game on everything, which belongs to the game.
pub(crate) fn rows(line: &str) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    // Whether the last row has got the word that belongs to it, so that another one is no part of it.
    let mut is_whole = false;
    // Whether it is the command of a whole program. In one, an unquoted word that belongs to nothing is the class.
    let mut is_command = false;
    for Word { gap, text } in words(without_the_sign_in(line)) {
        if text.starts_with('-') || text.starts_with('@') {
            rows.push(text);
            is_whole = false;
            continue;
        }
        let Some(last) = rows.last_mut() else {
            is_command = true;
            continue;
        };
        if let Some(joined) = with_its_value(last, &text) {
            let ends = matches!(last.as_str(), "-jar" | "-m" | "--module");
            is_command |= matches!(last.as_str(), "-cp" | "-classpath" | "--class-path");
            *last = joined;
            is_whole = true;
            if ends {
                break;
            }
        } else if is_whole || is_command || is_a_class(&text) {
            break;
        } else {
            last.push_str(&gap);
            last.push_str(&text);
        }
    }
    rows
}

/// These options as one line, of which [`rows`] makes the same options again.
pub(crate) fn in_one_line(options: &[String]) -> String {
    let words = options.iter().map(|one| {
        let is_plain = |sign: char| !sign.is_whitespace() && sign != '"' && sign != '\'';
        if one.chars().all(is_plain) {
            return one.clone();
        }
        let mut word = String::from("\"");
        let mut slashes = 0;
        for sign in one.chars() {
            if sign == '"' {
                // Before a quote two of them stand for one, and one more keeps the quote a sign.
                word.push_str(&"\\".repeat(slashes + 1));
            }
            slashes = if sign == '\\' { slashes + 1 } else { 0 };
            word.push(sign);
        }
        word.push_str(&"\\".repeat(slashes));
        word.push('"');
        word
    });
    words.collect::<Vec<_>>().join(" ")
}

/// The line up to the word that has the token of the player in it, or its name. This looks at the line as it is, so
/// that it holds with any quotes. What comes after it belongs to the game.
fn without_the_sign_in(line: &str) -> &str {
    let small = line.to_ascii_lowercase();
    let names = ["accesstoken", "access_token", "--session", "token:"];
    let Some(at) = names.iter().filter_map(|name| small.find(name)).min() else {
        return line;
    };
    let before = &line[..at];
    &before[..before.rfind(char::is_whitespace).unwrap_or(0)]
}

/// A word of the line, and the space before it.
struct Word {
    gap: String,
    text: String,
}

/// A sign of the line, and whether it can begin or end a quote.
#[derive(Clone, Copy)]
struct Sign {
    sign: char,
    is_quote: bool,
}

/// Quotes hold a word together and are no part of it, as on a command line.
fn words(line: &str) -> Vec<Word> {
    let signs = signs(line);
    let mut words = Vec::new();
    let (mut gap, mut text) = (String::new(), None::<String>);
    // The sign that ends the quote that is open.
    let mut open: Option<char> = None;
    let ends = |at: usize| match signs[at] {
        Sign {
            is_quote: false, ..
        } => false,
        Sign { sign: '"', .. } => true,
        // A single one ends a quote only at the end of a word: elsewhere it is a sign, as in a name.
        _ => signs
            .get(at + 1)
            .is_none_or(|next| next.sign.is_whitespace()),
    };
    // Where the last sign is that can end a quote of this kind. One that nothing ends is a sign like any other.
    let last = |quote: char| (0..signs.len()).rfind(|&at| signs[at].sign == quote && ends(at));
    let (last_single, last_double) = (last('\''), last('"'));
    for (at, &Sign { sign, is_quote }) in signs.iter().enumerate() {
        let begins = || match sign {
            '"' => last_double > Some(at),
            _ => {
                last_single > Some(at)
                    && text
                        .as_deref()
                        .is_none_or(|text| text.ends_with(['=', ':']))
            }
        };
        if open == Some(sign) && ends(at) {
            open = None;
        } else if open.is_none() && is_quote && begins() {
            open = Some(sign);
            text.get_or_insert_default();
        } else if sign.is_whitespace() && open.is_none() {
            if let Some(text) = text.take() {
                let gap = std::mem::take(&mut gap);
                words.push(Word { gap, text });
            }
            gap.push(sign);
        } else {
            text.get_or_insert_default().push(sign);
        }
    }
    words.extend(text.map(|text| Word { gap, text }));
    words
}

/// The signs with their backslashes read as Windows does: before a quote two of them are one, and one alone makes
/// the quote a sign like any other. Elsewhere they are what they are.
fn signs(line: &str) -> Vec<Sign> {
    let mut signs = Vec::new();
    let mut slashes = 0;
    for sign in line.chars() {
        // No option can have one of these, and Java would not start with some of them.
        let sign = if sign.is_control() { ' ' } else { sign };
        if sign == '\\' {
            slashes += 1;
        } else {
            let stay = if sign == '"' { slashes / 2 } else { slashes };
            signs.extend(vec![
                Sign {
                    sign: '\\',
                    is_quote: false
                };
                stay
            ]);
            let is_quote = sign == '\'' || sign == '"' && slashes % 2 == 0;
            signs.push(Sign { sign, is_quote });
            slashes = 0;
        }
    }
    signs.extend(vec![
        Sign {
            sign: '\\',
            is_quote: false
        };
        slashes
    ]);
    signs
}

/// An option that waits for its value together with this one. Java takes the value as a word of its own, and here an
/// option is one word.
fn with_its_value(option: &str, value: &str) -> Option<String> {
    match option {
        "-p" => Some(format!("--module-path={value}")),
        // None of these is the player's to set, and as they stand it can be seen what they were.
        "-cp" | "-classpath" | "--class-path" | "-jar" | "-m" | "--module" => {
            Some(format!("{option} {value}"))
        }
        _ if TAKES_THE_NEXT.contains(&option) => Some(match option.starts_with("--") {
            true => format!("{option}={value}"),
            false => format!("{option} {value}"),
        }),
        _ => None,
    }
}

/// Whether it is the name of a class in its package, such as `net.minecraft.client.main.Main`. What comes after the
/// class is for the game, and can have the token of the player in it.
fn is_a_class(word: &str) -> bool {
    let parts: Vec<&str> = word.split('.').collect();
    let is_a_name = |part: &&str| {
        !part.starts_with(|sign: char| sign.is_ascii_digit())
            && !part.is_empty()
            && part
                .chars()
                .all(|sign| sign.is_alphanumeric() || sign == '_' || sign == '$')
    };
    let is_large = |part: &&str| part.starts_with(char::is_uppercase);
    parts.len() > 2 && parts.iter().all(is_a_name) && parts.last().is_some_and(is_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_line_becomes_one_row_for_each_option() {
        assert_eq!(
            rows("-Xmx6G  -XX:+UseG1GC\n-XX:MaxGCPauseMillis=50\t-Dfile.encoding=UTF-8 "),
            [
                "-Xmx6G",
                "-XX:+UseG1GC",
                "-XX:MaxGCPauseMillis=50",
                "-Dfile.encoding=UTF-8"
            ]
        );
        assert_eq!(rows("  "), [""; 0]);
        assert_eq!(rows("nothing of Java"), [""; 0]);
    }

    #[test]
    fn options_that_become_one_line_are_the_same_again_afterwards() {
        let options = [
            "-Xss4M",
            "-Dmy name=1",
            "-Dmy.path=C:/My  Folder/x.txt",
            r"-Dmy.path=C:\My Folder\",
            r#"-Da="b""#,
            r#"-Da=\"b c\""#,
            r"-Da=\",
            "-Da='b'",
            "-Da='b c",
            "--add-opens=java.base/java.lang=ALL-UNNAMED",
            "@C:/my options.txt",
        ];
        let options = options.map(str::to_owned);
        assert_eq!(rows(&in_one_line(&options)), options);
        for one in options {
            assert_eq!(rows(&in_one_line(std::slice::from_ref(&one))), [one]);
        }
        assert_eq!(in_one_line(&[]), "");
        assert_eq!(
            in_one_line(&["-Xss4M".into(), "-Da b".into()]),
            r#"-Xss4M "-Da b""#
        );
    }

    #[test]
    fn an_option_that_nobody_knows_stays_as_it_was_typed() {
        for option in [
            "-XX:+SomethingNew",
            "--strange:x,y=z",
            "-Dmy name=1",
            "-Dmy.path=C:/My  Folder/x.txt",
            "-XX:OnError=echo it broke",
            "-Dname=O\"Brien",
            "-Dname=O'Brien and Co",
            "@C:/my options.txt",
            "-Dname=Zoë.日本",
        ] {
            assert_eq!(rows(option), [option]);
            assert_eq!(rows(&format!(" {option} ")), [option]);
        }
    }

    #[test]
    fn quotes_hold_a_value_together_and_are_no_part_of_it() {
        assert_eq!(
            rows(r#"-Da="C:/My -Folder/x" "-Db=1 2" -Dc=\"3\" -Dd="" -De=1"#),
            [
                "-Da=C:/My -Folder/x",
                "-Db=1 2",
                "-Dc=\"3\"",
                "-Dd=",
                "-De=1"
            ]
        );
        // Those of a guide for Linux, and backslashes that belong to no quote.
        assert_eq!(
            rows(r#"'-Da=1 2' -Db='O'Brien x' -Dc=C:\\x\y"#),
            ["-Da=1 2", "-Db=O'Brien x", r"-Dc=C:\\x\y"]
        );
    }

    #[test]
    fn a_value_in_a_word_of_its_own_is_joined_to_its_option() {
        assert_eq!(
            rows("--add-opens java.base/java.lang=ALL-UNNAMED --add-modules a,b -p C:/x -Da=1"),
            [
                "--add-opens=java.base/java.lang=ALL-UNNAMED",
                "--add-modules=a,b",
                "--module-path=C:/x",
                "-Da=1"
            ]
        );
        // There is none.
        assert_eq!(rows("--add-opens -Da=1"), ["--add-opens", "-Da=1"]);
    }

    #[test]
    fn of_a_whole_command_only_the_options_of_java_are_taken() {
        let game = "--username Notch --accessToken abc -Dlate=1";
        for (line, options) in [
            (
                r#""C:\Program Files\Java\bin\javaw.exe" -Xmx2G -cp a.jar;b.jar net.minecraft.client.main.Main"#,
                &["-Xmx2G", "-cp a.jar;b.jar"][..],
            ),
            (
                "java -cp a.jar -Da=1 net.minecraft.client.Minecraft",
                &["-cp a.jar", "-Da=1"],
            ),
            ("java -cp a.jar Main", &["-cp a.jar"]),
            ("java -Xmx1G -jar my.jar", &["-Xmx1G", "-jar my.jar"]),
        ] {
            assert_eq!(rows(&format!("{line} {game}")), options, "{line}");
        }
        // Behind the program or the class path no word can be a part of an option, whatever the class is called.
        for line in ["java -Da=1 Main x", "-cp a.jar -Da=1 Main x"] {
            assert_eq!(rows(line).last().unwrap(), "-Da=1", "{line}");
        }
    }

    #[test]
    fn the_sign_in_of_the_player_is_in_no_row_whatever_the_quotes_are() {
        const COMMANDS: [&str; 9] = [
            r#"java "-Da=C:\my natives\\" -Xmx2G -cp a.jar net.minecraft.client.main.Main --username N --accessToken SECRET --gameDir "C:\my games""#,
            r#"java "-Da=C:\my natives\" -Xmx2G -cp a.jar net.minecraft.client.main.Main --accessToken SECRET --gameDir "C:\my games""#,
            r#""java" "-Da=C:\x\\" "-Db=1" "Main" "--accessToken" "SECRET" "--gameDir" "C:\y\\""#,
            "java -cp a.jar -Da=1 'net.minecraft.client.main.Main' '--username' 'N' '--accessToken' 'SECRET'",
            "java -Da=1 Main N token:SECRET:id",
            "-Da=1 --username N --session token:SECRET:id",
            "-Da=1 --session SECRET",
            "-Da=1 --accessToken=SECRET -Db=1",
            "-Da=1 -Dminecraft.ACCESS_TOKEN=SECRET",
        ];
        for line in COMMANDS {
            let rows = rows(line);
            assert!(!rows.concat().contains("SECRET"), "{rows:?}");
        }
        assert_eq!(
            rows(COMMANDS[0]),
            ["-Da=C:\\my natives\\", "-Xmx2G", "-cp a.jar"]
        );
        assert_eq!(rows(COMMANDS[2]), ["-Da=C:\\x\\", "-Db=1"]);
        assert_eq!(rows(COMMANDS[3]), ["-cp a.jar", "-Da=1"]);
        assert_eq!(rows("--accessToken SECRET"), [""; 0]);
    }

    #[test]
    fn a_quote_that_nothing_closes_does_not_swallow_the_rest() {
        assert_eq!(rows(r#"-Da="C:/x -Db=1"#), ["-Da=\"C:/x", "-Db=1"]);
        assert_eq!(rows("-Da='x -Db=1"), ["-Da='x", "-Db=1"]);
        // However many there are, it is done at once.
        let many = "-Da='x ".repeat(20_000);
        let begun = std::time::Instant::now();
        assert_eq!(rows(&many).len(), 20_000);
        assert!(begun.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn signs_that_nobody_sees_do_not_get_into_an_option() {
        assert_eq!(rows("-Da=1\0-Db=\"x\u{1b}y\""), ["-Da=1", "-Db=x y"]);
    }
}
