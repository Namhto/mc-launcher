fn main() {
    // Tauri puts them into the executable, and does not say so.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
