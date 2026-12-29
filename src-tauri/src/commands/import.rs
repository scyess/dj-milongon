//! Commands for adding music to the library in the background (milestone
//! 21, items 10 and 11): files and folders dropped on it or chosen with
//! Add Music, each add waiting its turn, with progress and Cancel. Thin
//! wiring: the rules are in `import_state.rs`.

use super::import_state::{BATCH_EVERY, ImportProgress, PROGRESS_EVERY};
use super::library::{LIBRARY_EVENT, LibraryChanged};
use super::menu::show_undo_redo;
use super::*;

/// Sent to the windows showing the library with an [`ImportProgress`] as
/// adding music goes on, and once it's over.
pub const LIBRARY_IMPORT_EVENT: &str = "library-import";

/// Adds the files and folders at `paths` to the library (their subfolders'
/// tracks too with `subfolders`), in the background: it waits its turn
/// behind an add going on, else starts at once, on a thread of its own.
/// The pages hear how it goes.
#[tauri::command]
pub async fn library_add<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    subfolders: bool,
) -> Result<(), CommandError> {
    let started = blocking(app.clone(), move |state| {
        state.import_queue(paths, subfolders)
    })
    .await?;
    let Some(owner) = started else {
        // Its turn comes once the one going on is done.
        return Ok(());
    };
    let state = app.state::<AppState>();
    if let Ok(Some(progress)) = state.import_progress() {
        emit_pages(&app, LIBRARY_IMPORT_EVENT, &progress);
    }
    let handle = app.clone();
    let worker = owner.worker();
    let spawned = std::thread::Builder::new()
        .name("library import".into())
        .spawn(move || {
            let state = handle.state::<AppState>();
            // However the thread ends, its run does (a panic too, where a
            // build unwinds): Rust's `finally`. Only its own run.
            let _ends = RunEnds(&handle, worker);
            state.import_run(owner, PROGRESS_EVERY, BATCH_EVERY, |progress, changed| {
                tell(&handle, &state, progress, changed);
            });
        });
    if let Err(err) = spawned {
        drop(RunEnds(&app, worker));
        let err = CommandError::Task(err.to_string());
        state.problems().record("library_add", &err);
        let _ = app.emit_to(MAIN_WINDOW, PROBLEM_EVENT, ());
        return Err(err);
    }
    Ok(())
}

/// Ends worker `.1`'s run, if it still owns one, when dropped (its thread
/// ended short, or never started): the pages hear it's over.
struct RunEnds<'a, R: Runtime>(&'a AppHandle<R>, u64);

impl<R: Runtime> Drop for RunEnds<'_, R> {
    fn drop(&mut self) {
        if let Some(over) = self.0.state::<AppState>().import_abandon(self.1) {
            emit_pages(self.0, LIBRARY_IMPORT_EVENT, &over);
        }
    }
}

/// Cancel: the add going on stops within a file, keeping what it read;
/// those waiting are dropped.
#[tauri::command]
pub async fn library_add_cancel<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    blocking(app, |state| state.import_cancel()).await
}

/// How adding music goes, or how the last add went (none since the app
/// started): for a page opened meanwhile.
#[tauri::command]
pub async fn library_add_progress<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<ImportProgress>, CommandError> {
    blocking(app, |state| state.import_progress()).await
}

/// Tells the pages how it goes, and that the library changed (`changed`:
/// it's asked for again; the Edit menu's Undo follows).
fn tell<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    progress: &ImportProgress,
    changed: bool,
) {
    if changed {
        emit_pages(app, LIBRARY_EVENT, &LibraryChanged::background());
        match state.session() {
            Ok(session) => show_undo_redo(app, state.undo_labels(&session)),
            Err(err) => state.problems().record("adding music to the library", err),
        }
    }
    emit_pages(app, LIBRARY_IMPORT_EVENT, progress);
}
