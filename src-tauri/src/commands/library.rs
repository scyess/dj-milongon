//! Commands for the Playlist Library (milestone 11): showing it, adding to
//! it and removing from it, its own undo and redo, and keeping it up to
//! date with the open milonga (every file of it that exists is in the
//! library) and with its files (looked at again at each start). Thin
//! wiring: the rules are in `library_state.rs`.

use super::library_state::{LibraryAdded, LibraryRemoval, LibraryUndone, RemoveMode};
use super::menu::show_undo_redo;
use super::milonga::{milonga_changed, tell_followed};
use super::repair_state::{LibraryRepaired, folder_there};
use super::*;
use crate::library::LibraryFilter;
use crate::library::history::Way;
use crate::library::notes::Note;
use std::collections::BTreeMap;

/// The event telling the main window the library changed (it asks for the
/// library again), with how many tracks the open milonga added to it.
pub const LIBRARY_EVENT: &str = "library";

/// Sent to the other window showing the library when the comments or
/// ratings changed in one: it asks for them again.
pub const NOTES_EVENT: &str = "notes";

/// Sent to the windows showing the library whenever the open milonga
/// changed: every file it refers to (`Session::files`), which the library
/// marks. The page ignores the same set again.
pub const MILONGA_FILES_EVENT: &str = "milonga-files";

/// What changed in the library.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryChanged {
    /// Tracks the open milonga added (0: other changes, such as tags read
    /// again).
    pub added: u32,
}

/// Sent to the library's own window with a file's path: "Show in Library"
/// (milestone 18, item 4), from the milonga in the main window. It shows
/// the track there, selected; Rust has brought the window to the front.
pub const LIBRARY_REVEAL_EVENT: &str = "library-reveal";

/// Where "Show in Library" shows a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LibraryReveal {
    /// The library hasn't the file (a missing one it never had).
    NotInLibrary,
    /// In the main window, beside the milonga: its page shows it.
    Here,
    /// In the library's own window, told (and brought to the front).
    InItsWindow,
}

/// The library, for the Tracks tab.
#[tauri::command]
pub async fn library_view<R: Runtime>(app: AppHandle<R>) -> Result<LibraryView, CommandError> {
    blocking(app, |state| {
        let mut view = state.library_locked()?.view();
        view.problem = state.library().problem();
        Ok(view)
    })
    .await
}

/// Whether the library has the file at `path`: the milonga's "Show in
/// Library" is off for one it hasn't.
#[tauri::command]
pub async fn library_has<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<bool, CommandError> {
    blocking(app, move |state| {
        Ok(state.library_locked()?.contains(&path))
    })
    .await
}

/// "Show in Library" from the milonga: the track at `path` shown in the
/// library, selected. In its own window, if open: told there, and the
/// window brought to the front; else the main window's page shows it.
#[tauri::command]
pub async fn library_reveal<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<LibraryReveal, CommandError> {
    let asked = path.clone();
    let has = blocking(app.clone(), move |state| {
        Ok(state.library_locked()?.contains(&asked))
    })
    .await?;
    if !has {
        return Ok(LibraryReveal::NotInLibrary);
    }
    // No lock held: the window's calls answer from the main thread.
    let Some(window) = app.get_webview_window(LIBRARY_WINDOW) else {
        return Ok(LibraryReveal::Here);
    };
    // To that window only: no other hears it (the display window mustn't).
    app.emit_to(LIBRARY_WINDOW, LIBRARY_REVEAL_EVENT, &path)
        .map_err(window_error)?;
    // Shown there whether or not it comes forward (minimized, it's restored).
    if let Err(err) = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus())
    {
        app.state::<AppState>()
            .problems()
            .record("bringing the library forward", err);
    }
    Ok(LibraryReveal::InItsWindow)
}

/// The files the open milonga refers to, which the library marks.
#[tauri::command]
pub async fn library_milonga_files<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Vec<String>, CommandError> {
    blocking(app, |state| Ok(state.session()?.files())).await
}

/// The open milonga (`session`, locked by the caller) changed: the library
/// takes its files, and the page is told if it changed, and which files
/// the milonga has now. Best effort: a failure is recorded, not the
/// milonga's change undone.
pub(super) fn milonga_into_library<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    session: &Session,
) {
    let files = session.files();
    // Measured ahead, behind any the page asked for.
    if let Some(waveforms) = state.waveforms.get() {
        waveforms.prefetch(files.iter().map(String::as_str));
    }
    emit_pages(app, MILONGA_FILES_EVENT, &files);
    match state.library_learns(session) {
        Ok(Learned { added, shown, .. }) if shown => emit_pages(
            app,
            LIBRARY_EVENT,
            &LibraryChanged {
                added: u32::try_from(added).unwrap_or(u32::MAX),
            },
        ),
        Ok(_) => {}
        Err(err) => state
            .problems()
            .record("adding the milonga's tracks to the library", err),
    }
}

/// The file at `path` had its tags written ("Write changes back to original
/// file") and read again by the open milonga (`session`): the library takes
/// them too, and the page is told.
pub(super) fn renew_in_library<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    session: &Session,
    path: &str,
) {
    match state.library_renews(session, path) {
        Ok(true) => emit_pages(app, LIBRARY_EVENT, &LibraryChanged { added: 0 }),
        Ok(false) => {}
        Err(err) => state
            .problems()
            .record("keeping a track's written tags in the library", err),
    }
}

/// Looks at the library's files again, on a thread of its own (at startup,
/// and after the tag mapping changed: 20,000 files can take a minute), and
/// tells the page if what it shows changed.
pub fn check_library<R: Runtime>(app: &AppHandle<R>) {
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("library check".into())
        .spawn(move || {
            let state = worker.state::<AppState>();
            match state.check_library() {
                Ok(true) => emit_pages(&worker, LIBRARY_EVENT, &LibraryChanged { added: 0 }),
                Ok(false) => {}
                Err(err) => state
                    .problems()
                    .record("looking at the library's files", err),
            }
        });
    if let Err(err) = spawned {
        app.state::<AppState>()
            .problems()
            .record("starting to look at the library's files", err);
    }
}

/// Adds dropped (or chosen) files and folders to the library: one step of
/// its own to undo. Reading their tags is the slow part, done with no lock
/// held.
#[tauri::command]
pub async fn library_add<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    subfolders: bool,
) -> Result<LibraryAdded, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let added = state.library_add(&paths, subfolders)?;
        show_history(&handle, state)?;
        Ok(added)
    })
    .await
}

/// Removes tracks from the library; those in the open milonga leave it too,
/// once the DJ agreed, or stay (`mode`: see `AppState::library_remove`).
#[tauri::command]
pub async fn library_remove<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    paths: Vec<String>,
    mode: RemoveMode,
) -> Result<LibraryRemoval, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let removal = state.library_remove(&mut session, &paths, mode)?;
        match removal {
            LibraryRemoval::Done { from_milonga, .. } if from_milonga > 0 => {
                milonga_changed(&handle, state, &session)?;
                library_window::tell_main(&handle, window.label());
            }
            _ => show_undo_redo(&handle, state.undo_labels(&session)),
        }
        Ok(removal)
    })
    .await
}

/// The library's "Try to find missing files": looks for its missing files
/// (or only the track at `only`'s) in `folder` and its subfolders; those
/// found take the missing ones' place (one step of its own to undo),
/// and the open milonga's rows, their comments and ratings, and the saved
/// tandas follow them (`repair_state.rs`). The folder is remembered for
/// next time. The search and the tags are read with no lock held.
#[tauri::command]
pub async fn library_repair<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    folder: String,
    only: Option<String>,
) -> Result<LibraryRepaired, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        folder_there(&folder)?;
        let missing = state.library_missing(only.as_deref())?;
        if missing.is_empty() {
            // Nothing to look for: no folder searched, none remembered.
            return Ok(LibraryRepaired::default());
        }
        let (search, mut session) = state.search_then_lock(&folder, &missing)?;
        let (repaired, followed) = state.library_repaired(&mut session, &missing, search)?;
        if repaired.milonga_changed {
            milonga_changed(&handle, state, &session)?;
            library_window::tell_main(&handle, window.label());
        } else {
            show_undo_redo(&handle, state.undo_labels(&session));
        }
        // Both windows ask for the comments again (this one too: the
        // page's library doesn't know where they were copied).
        tell_followed(&handle, None, followed);
        Ok(repaired)
    })
    .await
}

/// Takes back the library's last change (⌘Z while the keyboard is in it).
#[tauri::command]
pub async fn library_undo<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
) -> Result<LibraryUndone, CommandError> {
    library_history(app, window, Way::Undo).await
}

/// Makes the library's last undone change again (⇧⌘Z while the keyboard is in it).
#[tauri::command]
pub async fn library_redo<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
) -> Result<LibraryUndone, CommandError> {
    library_history(app, window, Way::Redo).await
}

async fn library_history<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    way: Way,
) -> Result<LibraryUndone, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let done = state.library_step(&mut session, way)?;
        // A comment's change undone or redone: the other window's comments
        // are asked for again.
        if done.notes_changed {
            emit_others(&handle, Some(window.label()), NOTES_EVENT, &());
        }
        if done.milonga_changed {
            milonga_changed(&handle, state, &session)?;
            library_window::tell_main(&handle, window.label());
        } else {
            show_undo_redo(&handle, state.undo_labels(&session));
        }
        Ok(done)
    })
    .await
}

/// The keyboard went into the library's panel (or left it): Edit → Undo
/// and Redo are the library's (or the milonga's) from now.
#[tauri::command]
pub async fn library_focus<R: Runtime>(
    app: AppHandle<R>,
    focused: bool,
    seq: u64,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if state.set_library_focused(focused, seq) {
            show_history(&handle, state)?;
        }
        Ok(())
    })
    .await
}

/// Shows in the Edit menu what Undo and Redo would do now.
fn show_history<R: Runtime>(app: &AppHandle<R>, state: &AppState) -> Result<(), CommandError> {
    let session = state.session()?;
    show_undo_redo(app, state.undo_labels(&session));
    Ok(())
}

/// Sent to the other window showing the library when its filter changed in
/// one: the filter now.
pub const LIBRARY_FILTER_EVENT: &str = "library-filter";

/// What the Tracks tab's filter asks for (the same in both windows showing
/// the library, for this run).
#[tauri::command]
pub async fn library_filter<R: Runtime>(app: AppHandle<R>) -> Result<LibraryFilter, CommandError> {
    blocking(app, |state| Ok(state.library_locked()?.filter().clone())).await
}

/// The Tracks tab's filter changed: kept, and the other window told.
#[tauri::command]
pub async fn library_filter_set<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    filter: LibraryFilter,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        emit_others(&handle, Some(window.label()), LIBRARY_FILTER_EVENT, &filter);
        state.library_locked()?.set_filter(filter);
        Ok(())
    })
    .await
}

/// Every track's comments and ratings, by path (the app's).
#[tauri::command]
pub async fn library_notes<R: Runtime>(
    app: AppHandle<R>,
) -> Result<BTreeMap<String, Note>, CommandError> {
    blocking(app, |state| {
        Ok(state.library_locked()?.notes().all().clone())
    })
    .await
}

/// Sets a track's comment (blank: none): a step of the library's undo.
#[tauri::command]
pub async fn library_set_comment<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    path: String,
    comment: Option<String>,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if state.set_comment(&path, comment)? {
            show_history(&handle, state)?;
            emit_others(&handle, Some(window.label()), NOTES_EVENT, &());
        }
        Ok(())
    })
    .await
}

/// Sets a track's rating (none, or 1 to 5).
#[tauri::command]
pub async fn library_set_rating<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    path: String,
    rating: Option<u8>,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        state.set_rating(&path, rating)?;
        emit_others(&handle, Some(window.label()), NOTES_EVENT, &());
        Ok(())
    })
    .await
}

/// The library's "Add Music" on the Mac: the system's Open panel, choosing
/// folders and audio files together, in a sheet on the window that asked
/// (`music_picker`); `None` if cancelled.
#[tauri::command]
pub async fn library_choose_music<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::WebviewWindow<R>,
) -> Result<Option<Vec<String>>, CommandError> {
    // Off the async runtime, holding no lock, for as long as the DJ takes.
    blocking(app, move |_| {
        crate::music_picker::choose(&window).map_err(CommandError::Picker)
    })
    .await
}

/// Which of `paths` are folders whose subfolders have tracks: the library
/// asks then whether to add those too.
#[tauri::command]
pub async fn library_nested_folders<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
) -> Result<Vec<String>, CommandError> {
    blocking(app, move |_| Ok(crate::tracks::scan::nested_folders(paths))).await
}
