//! Stands in for Java in tests, because no test can start the game itself. It says its version as Java does,
//! and takes every other command line for that of a game. What the game does is in the file
//! `stand-in-java.txt` of the folder it runs in, one thing on each line:
//!
//! - `say <text>` writes a line, `complain <text>` writes it where errors go, and `args` writes the command
//!   line.
//! - `keep <file>` writes the command line into a file, where a test sees the token that everything else hides.
//! - `log <level> <text>` writes an entry of a log, as the game does, and `many <count>` that many of them.
//! - `write <file> <text>` writes a file, as the game does with its options and worlds.
//! - `child` starts another process that waits, and writes its number into `child.txt`.
//! - `window` opens a window as large as the command line asks, which is there as long as the program, and
//!   `full-screen` one without a frame, as a game in full screen has it.
//! - `wait` waits until there is a file `go-on.txt`, two minutes at most.
//! - `crash` ends it as a crash of Java itself does, with the command line in the file of `-XX:ErrorFile`.
//! - `scanned-crash` does the same, and ends only when another program has that file open, as a virus scanner
//!   does.
//! - `exit <code>` ends it.
//!
//! It is as particular about its options as Java 8: with `-XX:+Nonsense` it does not start, nor with
//! `-XX:+UseZGC`, which came with Java 15, or `-XX:+ZGenerational`, which came later still, nor with `-Xmx999999M`,
//! where it leaves the file of a crash as well, and `-XX:MaxPermSize` it passes over with a warning. With
//! `-Dstand-in.refuse=<text>` it says that text and does not start. With `-Dstand-in.hang=<file>` it does not say its
//! version, but writes the number of its process into that file and goes on for two minutes. With
//! `-Dstand-in.note=<file>` it writes the options that it had to say its version with into that file, one line for
//! each time.
//!
//! Without the file it ends at once. In a folder whose name ends in `-lost` it starts and gives up, as a real
//! Java does that cannot read the name of its folder.

use std::io::{Write, stdout};
use std::path::Path;
use std::process::{Command, exit};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs};

fn main() {
    let this = env::current_exe().expect("it knows its program");
    let mut folders = this.ancestors().filter_map(|folder| folder.file_name());
    if folders.any(|name| name.to_string_lossy().ends_with("-lost")) {
        eprintln!("Error: could not find java.dll");
        exit(2);
    }
    let options: Vec<String> = env::args().skip(1).collect();
    look_at(&options);
    match options.last().map(String::as_str) {
        Some("-version") => {
            note(&options);
            hang(&options);
            eprintln!("openjdk version \"0-stand-in\"");
        }
        Some("wait") if options.len() == 1 => wait(),
        _ => play(),
    }
}

fn look_at(options: &[String]) {
    for option in options {
        if let Some(text) = option.strip_prefix("-Dstand-in.refuse=") {
            eprintln!("{text}");
            exit(1);
        }
        let name = option.strip_prefix("-XX:+").unwrap_or_default();
        if name.starts_with("Nonsense") || matches!(name, "UseZGC" | "ZGenerational") {
            eprintln!("Unrecognized VM option '{name}'");
            eprintln!("Error: Could not create the Java Virtual Machine.");
            exit(1);
        }
        if option == "-Xmx999999M" {
            say("Error occurred during initialization of VM");
            say("Could not reserve enough space for 1023998976KB object heap");
            if !options.iter().any(|one| one.starts_with("-XX:ErrorFile=")) {
                fs::write("hs_err_pid1.log", "USERNAME=Alex")
                    .expect("the folder can be written to");
            }
            exit(1);
        }
        if let Some(size) = option.strip_prefix("-XX:MaxPermSize=") {
            let line = format!("ignoring option MaxPermSize={size}; support was removed in 8.0");
            eprintln!("Java HotSpot(TM) 64-Bit Server VM warning: {line}");
        }
    }
}

fn hang(options: &[String]) {
    let mut files = options
        .iter()
        .filter_map(|one| one.strip_prefix("-Dstand-in.hang="));
    if let Some(file) = files.next() {
        fs::write(file, std::process::id().to_string()).expect("the folder can be written to");
        wait();
    }
}

fn note(options: &[String]) {
    let mut files = options
        .iter()
        .filter_map(|one| one.strip_prefix("-Dstand-in.note="));
    if let Some(file) = files.next() {
        let mut file = fs::File::options().create(true).append(true).open(file);
        let file = file.as_mut().expect("the file can be opened");
        writeln!(file, "{}", options.join(" ")).expect("the file can be written to");
    }
}

fn play() {
    let todo = fs::read_to_string("stand-in-java.txt").unwrap_or_default();
    for line in todo.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("say", text) => say(text),
            ("complain", text) => eprintln!("{text}"),
            ("args", _) => say(&env::args().collect::<Vec<_>>().join(" ")),
            ("keep", file) => {
                let line = env::args().collect::<Vec<_>>().join(" ");
                fs::write(file, line).expect("the folder can be written to");
            }
            ("log", entry) => {
                let (level, text) = entry.split_once(' ').expect("a level and a text");
                log(level, text);
            }
            ("many", count) => {
                for number in 1..=count.parse().expect("it is a number") {
                    log("INFO", &format!("Line {number} of many"));
                }
            }
            ("write", file) => {
                let (file, text) = file.split_once(' ').expect("a file and a text");
                if let Some(folder) = Path::new(file).parent() {
                    fs::create_dir_all(folder).expect("the folder can be made");
                }
                fs::write(file, text).expect("the folder can be written to");
            }
            ("child", _) => {
                let this = env::current_exe().expect("it knows its program");
                let child = Command::new(this).arg("wait").spawn();
                let number = child.expect("the child starts").id();
                fs::write("child.txt", number.to_string()).expect("the folder can be written to");
            }
            ("window", _) => window::open(false),
            ("full-screen", _) => window::open(true),
            ("wait", _) => wait(),
            ("crash", _) => {
                crash();
                exit(1)
            }
            ("scanned-crash", _) => {
                wait_until_held(&crash());
                exit(1)
            }
            ("exit", code) => exit(code.parse().expect("the code is a number")),
            _ => panic!("nobody knows what {line:?} is"),
        }
    }
}

/// Gives the file that it has written.
fn crash() -> String {
    let place = env::args().find_map(|option| {
        let place = option.strip_prefix("-XX:ErrorFile=")?;
        Some(place.replace("%%", "%"))
    });
    let line = env::args().skip(1).collect::<Vec<_>>().join(" ");
    let report = format!("# A fatal error has been detected\njava_command: {line}\nEND.\n");
    let place = place.expect("the place is named");
    fs::write(&place, report).expect("the place can be written to");
    place
}

/// Whoever wants a file for themselves is refused while another program has it.
fn wait_until_held(file: &str) {
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let began = Instant::now();
    while options.open(file).is_ok() && began.elapsed() < Duration::from_secs(20) {
        sleep(Duration::from_millis(5));
    }
}

/// The launcher that reads this may be gone, and a game goes on without it.
fn say(text: &str) {
    let _ = writeln!(stdout(), "{text}");
}

fn log(level: &str, text: &str) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.expect("the clock is right").as_millis();
    say(&format!(
        "<log4j:Event logger=\"a.B\" timestamp=\"{now}\" level=\"{level}\" thread=\"main\">\r\n  \
         <log4j:Message><![CDATA[{text}]]></log4j:Message>\r\n</log4j:Event>\r"
    ));
}

fn wait() {
    let began = Instant::now();
    while !Path::new("go-on.txt").exists() && began.elapsed() < Duration::from_secs(120) {
        sleep(Duration::from_millis(20));
    }
}

/// The build script compiles this file alone, without the packages that know Windows.
#[cfg(windows)]
mod window {
    use std::env;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::thread;
    use std::time::Duration;

    type Handle = *mut c_void;

    /// With a title bar, its buttons and a border to drag, and shown.
    const STYLE: u32 = 0x00CF_0000 | 0x1000_0000;
    /// Without a frame and its buttons, and visible.
    const NO_FRAME: u32 = 0x8000_0000 | 0x1000_0000;
    const REMOVE: u32 = 1;

    #[repr(C)]
    struct Message {
        window: Handle,
        kind: u32,
        first: usize,
        second: isize,
        time: u32,
        place: [i32; 2],
        private: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            more: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            left: i32,
            top: i32,
            width: i32,
            height: i32,
            parent: Handle,
            menu: Handle,
            program: Handle,
            own: *const c_void,
        ) -> Handle;
        fn PeekMessageW(to: *mut Message, of: Handle, from: u32, until: u32, what: u32) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
    }

    pub fn open(is_full_screen: bool) {
        let number = |name: &str| {
            let after = env::args().skip_while(|word| word != name).nth(1);
            after.and_then(|word| word.parse().ok()).expect("a size")
        };
        let (width, height) = (number("--width"), number("--height"));
        // A window belongs to the thread that made it.
        thread::spawn(move || {
            let text = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
            let (class, title) = (text("STATIC"), text("The game"));
            // SAFETY: the texts end with a zero and live until the call returns, and nothing else is given.
            let window = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    if is_full_screen { NO_FRAME } else { STYLE },
                    0,
                    0,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            assert!(!window.is_null(), "the window opens");
            loop {
                // SAFETY: zeros are a valid message, which Windows fills in.
                unsafe {
                    let mut message: Message = std::mem::zeroed();
                    while PeekMessageW(&mut message, null_mut(), 0, 0, REMOVE) != 0 {
                        DispatchMessageW(&message);
                    }
                }
                thread::sleep(Duration::from_millis(20));
            }
        });
    }
}

#[cfg(not(windows))]
mod window {
    pub fn open(_is_full_screen: bool) {}
}
