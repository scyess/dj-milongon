//! The windows' content policy (CSP, `app.security.csp` in
//! `tauri.conf.json`; Vibe Check SEC-01). It caps what a page could do if
//! something ever slipped content into it (a crafted tag, say): it may run
//! and load only the app's own files, plus the one background image Rust
//! allows through the asset protocol, and talk only to Rust. Nothing from
//! outside the app.
//!
//! Tauri sends it with every page of the built app. Not in `tauri dev`: on
//! the desktop, those pages come straight from Vite, so the policy's effect
//! is checked by hand on a built app (`npm run tauri build -- --debug`
//! keeps the Web Inspector). These tests keep it from loosening unseen.

use std::collections::{BTreeMap, BTreeSet};

use tauri::utils::config::{Csp, CspDirectiveSources};

/// Every source the policy may name: the app's own files, the asset
/// protocol and Tauri's IPC (each as macOS names it, and as Windows does:
/// `http://<name>.localhost`), and `'none'`.
const ALLOWED: &[&str] = &[
    "'self'",
    "'none'",
    "asset:",
    "http://asset.localhost",
    "ipc:",
    "http://ipc.localhost",
];

/// The policy Tauri compiled into the app, directive by directive (each
/// one's sources as a set: their order means nothing).
fn policy() -> BTreeMap<String, BTreeSet<String>> {
    let context = dj_milongon_lib::context::<tauri::test::MockRuntime>();
    match context.config().app.security.csp.clone() {
        Some(Csp::DirectiveMap(directives)) => directives
            .into_iter()
            .map(|(directive, sources)| {
                let sources = match sources {
                    CspDirectiveSources::List(list) => list,
                    CspDirectiveSources::Inline(text) => {
                        text.split_whitespace().map(str::to_owned).collect()
                    }
                };
                (directive, sources.into_iter().collect())
            })
            .collect(),
        other => panic!("app.security.csp is set, directive by directive: {other:?}"),
    }
}

/// `directive`'s sources, borrowed (`&str`: a view of the policy's own
/// strings, no copies).
fn sources<'a>(
    policy: &'a BTreeMap<String, BTreeSet<String>>,
    directive: &str,
) -> BTreeSet<&'a str> {
    policy
        .get(directive)
        .unwrap_or_else(|| panic!("{directive} is set"))
        .iter()
        .map(String::as_str)
        .collect()
}

fn set<'a>(sources: &[&'a str]) -> BTreeSet<&'a str> {
    sources.iter().copied().collect()
}

#[test]
fn the_app_loads_and_runs_only_its_own_files() {
    let csp = policy();
    // Anything not named (media, say) falls back to the app's own files.
    assert_eq!(sources(&csp, "default-src"), set(&["'self'"]));
    // Scripts, styles and fonts: the app's own files only (no inline code,
    // no `data:`, no `eval`).
    for directive in ["script-src", "style-src", "font-src"] {
        assert_eq!(sources(&csp, directive), set(&["'self'"]), "{directive}");
    }
    // Images: also the one background image, through the asset protocol.
    assert_eq!(
        sources(&csp, "img-src"),
        set(&["'self'", "asset:", "http://asset.localhost"])
    );
    // Connections: Rust only (not even the app's own files: it fetches none).
    assert_eq!(
        sources(&csp, "connect-src"),
        set(&["ipc:", "http://ipc.localhost"])
    );
    for directive in [
        "object-src",
        "base-uri",
        "form-action",
        "frame-src",
        "worker-src",
    ] {
        assert_eq!(sources(&csp, directive), set(&["'none'"]), "{directive}");
    }
    // And nothing anywhere from outside the app, in any directive, a new
    // one included.
    for (directive, named) in &csp {
        for source in named {
            assert!(
                ALLOWED.contains(&source.as_str()),
                "{directive} allows {source}"
            );
        }
    }
}

#[test]
fn tauri_sends_the_policy_as_written() {
    // Nothing turns off Tauri's handling of it (the hashes it adds for the
    // app's own scripts only narrow it further).
    let context = dj_milongon_lib::context::<tauri::test::MockRuntime>();
    let security = &context.config().app.security;
    assert!(security.dev_csp.is_none(), "tauri dev doesn't apply one");
    assert_eq!(
        format!("{:?}", security.dangerous_disable_asset_csp_modification),
        "Flag(false)"
    );
}
