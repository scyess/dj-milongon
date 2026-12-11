//! Tauri's build step. It also declares the app's own commands, so Tauri
//! checks every call to them against the capabilities (`capabilities/`):
//! each window may call only the commands its capability allows. Without
//! this list, any window could call any command.

include!("command_names.rs");

fn main() {
    println!("cargo:rerun-if-changed=command_names.rs");
    // The app's version comes from package.json (tauri.conf.json points
    // there): rebuild when it changes, or the app shows the old one.
    println!("cargo:rerun-if-changed=../package.json");
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("the Tauri build step failed");
}
