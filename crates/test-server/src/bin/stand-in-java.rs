//! Stands in for Java in tests, because no test can start the game itself. It says its version as Java does,
//! and takes every other command line for that of a game. What the game does is in the file
//! `stand-in-java.txt` of the folder it runs in, one thing on each line:
//!
//! - `say <text>` writes a line, and `args` writes the command line.
//! - `keep <file>` writes the command line into a file, where a test sees the token that everything else hides.
//! - `child` starts another process that waits, and writes its number into `child.txt`.
//! - `wait` waits until there is a file `go-on.txt`, two minutes at most.
//! - `crash` ends it as a crash of Java itself does, with the command line in the file of `-XX:ErrorFile`.
//! - `exit <code>` ends it.
//!
//! Without the file it ends at once. In a folder whose name ends in `-lost` it starts and gives up, as a real
//! Java does that cannot read the name of its folder.

use std::path::Path;
use std::process::{Command, exit};
use std::thread::sleep;
use std::time::{Duration, Instant};
use std::{env, fs};

fn main() {
    let this = env::current_exe().expect("it knows its program");
    let mut folders = this.ancestors().filter_map(|folder| folder.file_name());
    if folders.any(|name| name.to_string_lossy().ends_with("-lost")) {
        eprintln!("Error: could not find java.dll");
        exit(2);
    }
    match env::args().nth(1).as_deref() {
        Some("-version") => eprintln!("openjdk version \"0-stand-in\""),
        Some("wait") => wait(),
        _ => play(),
    }
}

fn play() {
    let todo = fs::read_to_string("stand-in-java.txt").unwrap_or_default();
    for line in todo.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("say", text) => println!("{text}"),
            ("args", _) => println!("{}", env::args().collect::<Vec<_>>().join(" ")),
            ("keep", file) => {
                let line = env::args().collect::<Vec<_>>().join(" ");
                fs::write(file, line).expect("the folder can be written to");
            }
            ("child", _) => {
                let this = env::current_exe().expect("it knows its program");
                let child = Command::new(this).arg("wait").spawn();
                let number = child.expect("the child starts").id();
                fs::write("child.txt", number.to_string()).expect("the folder can be written to");
            }
            ("wait", _) => wait(),
            ("crash", _) => crash(),
            ("exit", code) => exit(code.parse().expect("the code is a number")),
            _ => panic!("nobody knows what {line:?} is"),
        }
    }
}

fn crash() -> ! {
    let place = env::args().find_map(|option| {
        let place = option.strip_prefix("-XX:ErrorFile=")?;
        Some(place.replace("%%", "%"))
    });
    let line = env::args().skip(1).collect::<Vec<_>>().join(" ");
    let report = format!("# A fatal error has been detected\njava_command: {line}\nEND.\n");
    fs::write(place.expect("the place is named"), report).expect("the place can be written to");
    exit(1);
}

fn wait() {
    let began = Instant::now();
    while !Path::new("go-on.txt").exists() && began.elapsed() < Duration::from_secs(120) {
        sleep(Duration::from_millis(20));
    }
}
