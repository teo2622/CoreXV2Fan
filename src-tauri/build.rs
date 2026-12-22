fn main() {
    // tauri-build does not watch this: the exe would keep the old icon when it changes.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}
