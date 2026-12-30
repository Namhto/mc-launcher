//! What a player types or pastes as further options of Java, taken apart into one row for each. The rules are below
//! "A line of Java options" in `docs/knowledge/rules.md`.

use super::TAKES_THE_NEXT;

/// The options of a line, each as Java gets it. What is no option of Java is left out: the program before the first
/// one, and from the class of the game on everything, which belongs to the game.
pub(crate) fn rows(line: &str) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    // Whether the last row has got the word that belongs to it, so that another one is no part of it.
    let mut is_whole = false;
    for Word { gap, text } in words(line) {
        let begins = text.starts_with('-') || text.starts_with('@');
        // Nobody means to keep it, and what comes after it belongs to the game as well.
        if text.starts_with("--accessToken") {
            break;
        }
        if begins {
            rows.push(text);
            is_whole = false;
            continue;
        }
        let Some(last) = rows.last_mut() else {
            continue;
        };
        if let Some(joined) = with_its_value(last, &text) {
            let ends = matches!(last.as_str(), "-jar" | "-m" | "--module");
            *last = joined;
            is_whole = true;
            if ends {
                break;
            }
        } else if is_whole || is_a_class(&text) {
            break;
        } else {
            last.push_str(&gap);
            last.push_str(&text);
        }
    }
    rows
}

/// A word of the line, and the space before it.
struct Word {
    gap: String,
    text: String,
}

/// Quotes hold a word together and are no part of it, as on a command line.
fn words(line: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let (mut gap, mut text) = (String::new(), None::<String>);
    let mut is_quoted = false;
    let mut signs = line.chars().peekable();
    while let Some(sign) = signs.next() {
        // No option can have one of these, and Java would not start with some of them.
        let sign = if sign.is_control() { ' ' } else { sign };
        match sign {
            '\\' if signs.peek() == Some(&'"') => {
                signs.next();
                text.get_or_insert_default().push('"');
            }
            // One without a second one is a sign like any other.
            '"' if is_quoted || is_closed(signs.clone()) => {
                is_quoted = !is_quoted;
                text.get_or_insert_default();
            }
            _ if sign.is_whitespace() && !is_quoted => {
                if let Some(text) = text.take() {
                    let gap = std::mem::take(&mut gap);
                    words.push(Word { gap, text });
                }
                gap.push(sign);
            }
            _ => text.get_or_insert_default().push(sign),
        }
    }
    words.extend(text.map(|text| Word { gap, text }));
    words
}

/// Whether a quote comes that ends the word, and is no sign of its own.
fn is_closed(signs: impl Iterator<Item = char>) -> bool {
    let mut before = ' ';
    for sign in signs {
        if sign == '"' && before != '\\' {
            return true;
        }
        before = sign;
    }
    false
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
    fn an_option_that_nobody_knows_stays_as_it_was_typed() {
        for option in [
            "-XX:+SomethingNew",
            "--strange:x,y=z",
            "-Dmy name=1",
            "-Dmy.path=C:/My  Folder/x.txt",
            "-XX:OnError=echo it broke",
            "-Dname=O\"Brien",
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
        // Not even behind a class that does not look like one.
        assert_eq!(rows("-Da=1 --accessToken abc -Db=1"), ["-Da=1"]);
        assert_eq!(rows("-Da=1 --accessToken=abc"), ["-Da=1"]);
    }

    #[test]
    fn a_quote_that_nothing_closes_does_not_swallow_the_rest() {
        let line = r#"java "-Da=C:\x\" -Db=1 net.minecraft.client.main.Main --accessToken abc"#;
        assert_eq!(rows(line), ["-Db=1"]);
    }

    #[test]
    fn signs_that_nobody_sees_do_not_get_into_an_option() {
        assert_eq!(rows("-Da=1\0-Db=\"x\u{1b}y\""), ["-Da=1", "-Db=x y"]);
    }
}
