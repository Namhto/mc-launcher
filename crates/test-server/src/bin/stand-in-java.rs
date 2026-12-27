//! Stands in for Java in tests, because no test can start the game itself. It says its version as Java does,
//! and takes every other command line for that of a game, which ends at once.

fn main() {
    if std::env::args().nth(1).as_deref() == Some("-version") {
        eprintln!("openjdk version \"0-stand-in\"");
    }
}
