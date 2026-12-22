fn main() {
    // tauri-build bunu izlemez: simge degisince exe'de eskisi kalir.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}
