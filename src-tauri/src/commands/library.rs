//! Commands for the Playlist Library (milestone 11), and keeping it up to
//! date: with the open milonga (every file of it that exists is in the
//! library) and with its files (looked at again at each start).

use super::*;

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
