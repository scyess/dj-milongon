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

/// What the library's own window may do: listen for the library and the
/// preview, ask its questions and choose folders, show a track's
/// right-click menu and ➡'s list of tandas (each made anew, the last one
/// closed), copy a file's path, drag files out by the system's drag, and
/// call the commands its panel uses.
const LIBRARY_PERMISSIONS: &[&str] = &[
    "core:event:allow-listen",
    "core:event:allow-unlisten",
    "core:webview:allow-internal-toggle-devtools",
    "core:menu:allow-new",
    "core:menu:allow-popup",
    "core:resources:allow-close",
    "dialog:allow-open",
    "dialog:allow-message",
    "clipboard-manager:allow-write-text",
    "drag:allow-start-drag",
    "allow-library-view",
    "allow-track-metadata",
    "allow-track-metadata-write",
    "allow-track-write-cell",
    "allow-library-send",
    "allow-track-metadata-custom",
    "allow-library-find-bpm",
    "allow-library-find-bpm-cancel",
    "allow-library-find-bpm-progress",
    "allow-library-add",
    "allow-library-add-cancel",
    "allow-library-add-progress",
    "allow-library-check-cancel",
    "allow-library-check-resume",
    "allow-library-check-first",
    "allow-library-check-progress",
    "allow-library-choose-music",
    "allow-library-nested-folders",
    "allow-library-remove",
    "allow-library-undo",
    "allow-library-redo",
    "allow-library-repair",
    "allow-library-milonga-files",
    "allow-repair-folder",
    "allow-library-notes",
    "allow-library-set-comment",
    "allow-library-set-rating",
    "allow-library-filter",
    "allow-library-filter-set",
    "allow-saved-tandas",
    "allow-saved-tanda-remove",
    "allow-saved-tanda-drag-file",
    "allow-library-window-close",
    "allow-preview-view",
    "allow-preview-play",
    "allow-preview-control",
    "allow-preferences",
    "allow-preferences-set",
];

/// What each equalizer window may do: listen for its output's equalizer,
/// read and set it (the preview's: copy it to the main's), list and save
/// presets, and read the preferences (for the appearance).
const EQUALIZER_PERMISSIONS: &[&str] = &[
    "core:event:allow-listen",
    "core:event:allow-unlisten",
    "core:webview:allow-internal-toggle-devtools",
    "allow-equalizer-view",
    "allow-equalizer-set",
    "allow-equalizer-use-on-main",
    "allow-equalizer-presets",
    "allow-equalizer-preset-save",
    "allow-preferences",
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

/// The page's TypeScript files under `dir` (tests and bindings aside).
fn page_files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "bindings" {
                page_files(&path, found);
            }
        } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.") {
            found.push(path);
        }
    }
}

fn page_dir(sub: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../src")
        .join(sub)
}

/// Every command name the page calls: `invoke("name"…)` or
/// `invoke<Type>("name"…)`, in `src/ipc/` (the only place that may call
/// `invoke`: `only_the_ipc_files_call_rust`).
fn invoked() -> BTreeSet<String> {
    let mut paths = Vec::new();
    page_files(&page_dir("ipc"), &mut paths);
    let mut names = BTreeSet::new();
    for path in paths {
        let text = read(&path);
        for (at, _) in text.match_indices("invoke") {
            // Not part of a longer name (`reinvoke`).
            if text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
            {
                continue;
            }
            let rest = &text[at + "invoke".len()..];
            // An optional type argument, `<…>` (it may hold `<` itself).
            let rest = if rest.starts_with('<') {
                let mut depth = 0;
                let end = rest
                    .char_indices()
                    .find(|&(_, c)| {
                        depth += match c {
                            '<' => 1,
                            '>' => -1,
                            _ => 0,
                        };
                        depth == 0
                    })
                    .map_or(rest.len(), |(i, _)| i + 1);
                &rest[end..]
            } else {
                rest
            };
            // Prettier may break the line after `(`.
            // A plugin's own command (`plugin:drag|start_drag`) is the
            // plugin's, allowed by its own permission: not an app command.
            if let Some(call) = rest.trim_start().strip_prefix('(')
                && let Some(quoted) = call.trim_start().strip_prefix('"')
                && let Some(name) = quoted.split('"').next()
                && !name.starts_with("plugin:")
            {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

#[test]
fn only_the_ipc_files_call_rust() {
    // Components never call `invoke` directly (CLAUDE.md): so the page's
    // command names are all in `src/ipc/`, which the next test reads.
    let mut paths = Vec::new();
    page_files(&page_dir(""), &mut paths);
    let ipc = page_dir("ipc");
    let outside: Vec<_> = paths
        .iter()
        .filter(|path| !path.starts_with(&ipc))
        .filter(|path| {
            let text = read(path);
            text.contains("@tauri-apps/api/core") && text.contains("invoke")
        })
        .collect();
    assert!(
        outside.is_empty(),
        "invoke used outside src/ipc/: {outside:?}"
    );
}

#[test]
fn the_page_calls_exactly_the_commands_rust_has() {
    // A command renamed or removed on one side only would compile and pass
    // every other test, and fail only in use (Vibe Check TEST-02).
    let invoked = invoked();
    let declared = declared();
    let unknown: Vec<_> = invoked.difference(&declared).collect();
    assert!(
        unknown.is_empty(),
        "the page calls commands Rust doesn't have: {unknown:?}"
    );
    let unused: Vec<_> = declared.difference(&invoked).collect();
    assert!(
        unused.is_empty(),
        "Rust has commands no page calls: {unused:?}"
    );
}

#[test]
fn the_main_window_may_call_every_command() {
    assert_eq!(commands_in(&granted("main")), declared());
}

#[test]
fn no_window_may_read_the_clipboard_only_write_text() {
    for window in [
        "main",
        "library",
        "display",
        "equalizer-main",
        "equalizer-preview",
    ] {
        let clipboard: Vec<String> = granted(window)
            .into_iter()
            .filter(|name| name.starts_with("clipboard-manager:"))
            .collect();
        assert!(
            clipboard
                .iter()
                .all(|name| name == "clipboard-manager:allow-write-text"),
            "{window}: {clipboard:?}"
        );
    }
}

#[test]
fn the_display_window_may_do_only_what_it_needs() {
    let own: BTreeSet<String> = DISPLAY_PERMISSIONS
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(granted("display"), own);
}

#[test]
fn the_library_window_may_do_only_what_its_panel_needs() {
    let own: BTreeSet<String> = LIBRARY_PERMISSIONS
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(granted("library"), own);
    // Every one of its commands is an app command.
    assert!(commands_in(&granted("library")).is_subset(&declared()));
}

#[test]
fn the_equalizer_windows_may_do_only_what_they_need() {
    let own: BTreeSet<String> = EQUALIZER_PERMISSIONS
        .iter()
        .map(ToString::to_string)
        .collect();
    for window in ["equalizer-main", "equalizer-preview"] {
        assert_eq!(granted(window), own, "{window}");
    }
}
