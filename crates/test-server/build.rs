//! Compiles the program that stands in for Java, so that a test can put its bytes on the server. Cargo has
//! no way yet to hand the program of one package to the tests of another.

use std::env;
use std::path::Path;
use std::process::Command;

const SOURCE: &str = "src/bin/stand-in-java.rs";

fn main() {
    println!("cargo::rerun-if-changed={SOURCE}");
    println!("cargo::rerun-if-changed=build.rs");
    let folder = env::var_os("OUT_DIR").expect("cargo sets it");
    let compiled = Command::new(env::var_os("RUSTC").expect("cargo sets it"))
        .args(["--edition", "2024", "--target"])
        .arg(env::var_os("TARGET").expect("cargo sets it"))
        .args(["-C", "opt-level=s", "-C", "strip=symbols", SOURCE, "-o"])
        .arg(Path::new(&folder).join("stand-in-java"))
        .status()
        .expect("the compiler runs");
    assert!(compiled.success(), "{SOURCE} does not compile");
}
