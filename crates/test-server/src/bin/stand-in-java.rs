//! Stands in for Java in tests, because no test can start the game itself. It says its version as Java does,
//! and takes every other command line for that of a game, which ends at once. In a folder whose name ends in
//! `-lost` it starts and gives up, as a real Java does that cannot read the name of its folder.

fn main() {
    let this = std::env::current_exe().expect("it knows its program");
    let mut folders = this.ancestors().filter_map(|folder| folder.file_name());
    if folders.any(|name| name.to_string_lossy().ends_with("-lost")) {
        eprintln!("Error: could not find java.dll");
        std::process::exit(2);
    }
    if std::env::args().nth(1).as_deref() == Some("-version") {
        eprintln!("openjdk version \"0-stand-in\"");
    }
}
