fn main() {
    // The images are embedded into the program, Cargo would not notice changes to them otherwise.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}
