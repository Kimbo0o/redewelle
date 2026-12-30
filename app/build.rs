fn main() {
    // Die Bilder werden ins Programm eingebettet, Cargo bemerkt Änderungen daran sonst nicht.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}
