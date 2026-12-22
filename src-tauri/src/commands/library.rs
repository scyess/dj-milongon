//! Commands for the Playlist Library (milestone 11): showing it, adding to
//! it and removing from it, its own undo and redo, and keeping it up to
//! date with the open milonga (every file of it that exists is in the
//! library) and with its files (looked at again at each start). Thin
//! wiring: the rules are in `library_state.rs`.

use super::library_state::{LibraryAdded, LibraryRemoval, LibraryUndone};
use super::menu::show_undo_redo;
use super::milonga::milonga_changed;
use super::*;
use crate::library::history::Way;
use crate::library::notes::Note;
use std::collections::BTreeMap;

/// The event telling the main window the library changed (it asks for the
/// library again), with how many tracks the open milonga added to it.
pub const LIBRARY_EVENT: &str = "library";

/// What changed in the library.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryChanged {
    /// Tracks the open milonga added (0: other changes, such as tags read
    /// again).
    pub added: u32,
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

/// The open milonga (`session`, locked by the caller) changed: the library
/// takes its files, and the page is told if it changed. Best effort: a
/// failure is recorded, not the milonga's change undone.
pub(super) fn milonga_into_library<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    session: &Session,
) {
    match state.library_learns(session) {
        Ok(Learned { added, shown, .. }) if shown => emit(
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
        Ok(true) => emit(app, LIBRARY_EVENT, &LibraryChanged { added: 0 }),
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
                Ok(true) => emit(&worker, LIBRARY_EVENT, &LibraryChanged { added: 0 }),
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
) -> Result<LibraryAdded, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let added = state.library_add(&paths)?;
        show_history(&handle, state)?;
        Ok(added)
    })
    .await
}

/// Removes tracks from the library; those in the open milonga leave it too,
/// once the DJ agreed (`proceed`: see `AppState::library_remove`).
#[tauri::command]
pub async fn library_remove<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    proceed: bool,
) -> Result<LibraryRemoval, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let removal = state.library_remove(&mut session, &paths, proceed)?;
        match removal {
            LibraryRemoval::Done { from_milonga, .. } if from_milonga > 0 => {
                milonga_changed(&handle, state, &session)?;
            }
            _ => show_undo_redo(&handle, state.undo_labels(&session)),
        }
        Ok(removal)
    })
    .await
}

/// Takes back the library's last change (⌘Z while the keyboard is in it).
#[tauri::command]
pub async fn library_undo<R: Runtime>(app: AppHandle<R>) -> Result<LibraryUndone, CommandError> {
    library_history(app, Way::Undo).await
}

/// Makes the library's last undone change again (⇧⌘Z while the keyboard is in it).
#[tauri::command]
pub async fn library_redo<R: Runtime>(app: AppHandle<R>) -> Result<LibraryUndone, CommandError> {
    library_history(app, Way::Redo).await
}

async fn library_history<R: Runtime>(
    app: AppHandle<R>,
    way: Way,
) -> Result<LibraryUndone, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let done = state.library_step(&mut session, way)?;
        if done.milonga_changed {
            milonga_changed(&handle, state, &session)?;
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
    path: String,
    comment: Option<String>,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        if state.set_comment(&path, comment)? {
            show_history(&handle, state)?;
        }
        Ok(())
    })
    .await
}

/// Sets a track's rating (none, or 1 to 5).
#[tauri::command]
pub async fn library_set_rating<R: Runtime>(
    app: AppHandle<R>,
    path: String,
    rating: Option<u8>,
) -> Result<(), CommandError> {
    blocking(app, move |state| state.set_rating(&path, rating)).await
}
