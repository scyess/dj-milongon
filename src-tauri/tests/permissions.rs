//! Each window may call only the commands its capabilities allow
//! (`build.rs`, `capabilities/`). The lists live in several files, so they
//! can drift apart: a command registered but not declared, or not allowed
//! to the main window, is refused at run time. This checks they agree, and
//! that the display window (the dancers' screen) gets only what it needs.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

// The very list `build.rs` declares: `COMMANDS`.
include!("../command_names.rs");

/// What the display window may do: listen for what to show (the devtools
/// shortcut too, in development), and its five commands.
const DISPLAY_PERMISSIONS: &[&str] = &[
    "core:event:allow-listen",
    "core:event:allow-unlisten",
    "core:webview:allow-internal-toggle-devtools",
    "allow-display-view",
    "allow-display-look",
    "allow-display-is-fullscreen",
    "allow-display-fullscreen",
    "allow-display-leave-fullscreen",
];

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn src_tauri(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn declared() -> BTreeSet<String> {
    COMMANDS.iter().map(ToString::to_string).collect()
}

/// The commands `lib.rs` registers: each entry of `generate_handler![…]`,
/// by its last path segment (`commands::name`, or any other module's).
fn registered() -> Vec<String> {
    let lib = read(&src_tauri("src/lib.rs"));
    let start = lib.find("generate_handler![").unwrap() + "generate_handler![".len();
    let end = start + lib[start..].find("])").unwrap();
    lib[start..end]
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .flat_map(|line| line.split(','))
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| entry.rsplit("::").next().unwrap_or(entry).to_owned())
        .collect()
}

/// Every `.rs` file under `dir`.
fn rust_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

/// The functions marked `#[tauri::command…]`, in any module.
fn defined() -> Vec<String> {
    rust_files(&src_tauri("src"))
        .iter()
        .flat_map(|path| {
            read(path)
                .split("#[tauri::command")
                .skip(1)
                .map(|rest| {
                    let after_fn = rest.split("fn ").nth(1).unwrap();
                    after_fn.split(['(', '<']).next().unwrap().trim().to_owned()
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every capability file. Tauri reads `capabilities/` recursively, in
/// several formats; this test only understands plain JSON files of one
/// capability each, so it refuses anything else rather than miss a grant.
fn capability_files(dir: &Path) -> Vec<serde_json::Value> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(capability_files(&path));
            continue;
        }
        assert!(
            path.extension().is_some_and(|e| e == "json"),
            "{}: only JSON capabilities are checked here",
            path.display()
        );
        let json: serde_json::Value = serde_json::from_str(&read(&path)).unwrap();
        assert!(
            json.is_object() && json.get("webviews").is_none(),
            "{}: one capability per file, by window, is checked here",
            path.display()
        );
        found.push(json);
    }
    found
}

/// Every permission granted to `window`, from every capability that applies
/// to it (Tauri merges them all: by name, or `"*"`).
fn granted(window: &str) -> BTreeSet<String> {
    let mut granted = BTreeSet::new();
    for capability in capability_files(&src_tauri("capabilities")) {
        let windows = capability["windows"].as_array().unwrap();
        let applies = windows.iter().any(|w| {
            let w = w.as_str().unwrap();
            // Tauri matches window names as glob patterns.
            assert!(
                w == "*" || !w.contains(['*', '?', '[']),
                "window pattern {w:?}: only names and \"*\" are checked here"
            );
            w == window || w == "*"
        });
        if !applies {
            continue;
        }
        for permission in capability["permissions"].as_array().unwrap() {
            // A permission is a name, or an object with an `identifier`.
            let name = permission
                .as_str()
                .or_else(|| permission["identifier"].as_str())
                .unwrap();
            granted.insert(name.to_owned());
        }
    }
    granted
}

/// The app commands among `permissions` (`allow-<command>`).
fn commands_in(permissions: &BTreeSet<String>) -> BTreeSet<String> {
    permissions
        .iter()
        .filter_map(|p| p.strip_prefix("allow-"))
        .map(|name| name.replace('-', "_"))
        .collect()
}

#[test]
fn every_command_is_defined_registered_and_declared() {
    let declared = declared();
    assert_eq!(COMMANDS.len(), declared.len(), "no name declared twice");
    // The commands now span several files: a name defined or registered
    // twice would vanish in a set, so the counts are checked too.
    let (defined, registered) = (defined(), registered());
    assert_eq!(defined.len(), declared.len(), "no command defined twice");
    assert_eq!(
        registered.len(),
        declared.len(),
        "no command registered twice"
    );
    assert_eq!(defined.into_iter().collect::<BTreeSet<_>>(), declared);
    assert_eq!(registered.into_iter().collect::<BTreeSet<_>>(), declared);
}

#[test]
fn the_main_window_may_call_every_command() {
    assert_eq!(commands_in(&granted("main")), declared());
}

#[test]
fn the_display_window_may_do_only_what_it_needs() {
    let own: BTreeSet<String> = DISPLAY_PERMISSIONS
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(granted("display"), own);
}
