//! Commands for "Find BpM" (milestone 21), the library's right-click menu:
//! the selected tracks' BPM measured from their audio and written into
//! their files, in the background, with progress and Cancel. Thin wiring:
//! the rules are in `bpm_state.rs`.

use super::bpm_state::{BpmNews, BpmProgress, NEWS_EVERY};
use super::library::{LIBRARY_EVENT, LibraryChanged};
use super::library_window::MILONGA_CHANGED_EVENT;
use super::milonga::milonga_changed;
use super::*;
use std::sync::Arc;

/// Sent to the windows showing the library with a [`BpmProgress`] as a run
/// of Find BpM goes on, after each track, and once it's over.
pub const FIND_BPM_EVENT: &str = "find-bpm";

/// "Find BpM" (asked already): measures the tracks at `paths` (the
/// library's) one after another, on a thread of its own, writing each
/// one's BPM into its file. Refused while a run goes on.
#[tauri::command]
pub async fn library_find_bpm<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
) -> Result<(), CommandError> {
    let total = paths.len();
    let stop = blocking(app.clone(), move |state| state.bpm_start(total)).await?;
    let state = app.state::<AppState>();
    if let Ok(Some(progress)) = state.bpm_progress() {
        emit_pages(&app, FIND_BPM_EVENT, &progress);
    }
    let handle = app.clone();
    let mine = Arc::clone(&stop);
    let spawned = std::thread::Builder::new()
        .name("find-bpm".into())
        .spawn(move || {
            let state = handle.state::<AppState>();
            // However the thread ends, its run does (a panic too, where a
            // build unwinds): Rust's `finally`. Only its own run.
            let _ends = RunEnds(&handle, Arc::clone(&stop));
            state.bpm_run(&paths, &stop, NEWS_EVERY, |progress, news| {
                tell(&handle, &state, progress, news);
            });
        });
    if let Err(err) = spawned {
        drop(RunEnds(&app, mine));
        let err = CommandError::Task(err.to_string());
        state.problems().record("library_find_bpm", &err);
        let _ = app.emit_to(MAIN_WINDOW, PROBLEM_EVENT, ());
        return Err(err);
    }
    Ok(())
}

/// Ends the run whose Cancel is `.1`, if it's still going on, when dropped
/// (its thread ended short, or never started): the pages hear it's over.
struct RunEnds<'a, R: Runtime>(&'a AppHandle<R>, Arc<AtomicBool>);

impl<R: Runtime> Drop for RunEnds<'_, R> {
    fn drop(&mut self) {
        if let Some(over) = self.0.state::<AppState>().bpm_abandon(&self.1) {
            emit_pages(self.0, FIND_BPM_EVENT, &over);
        }
    }
}

/// Cancel: the run stops within a moment.
#[tauri::command]
pub async fn library_find_bpm_cancel<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    blocking(app, |state| state.bpm_cancel()).await
}

/// How the run is going, or how the last one went (none since the app
/// started): for a page opened meanwhile.
#[tauri::command]
pub async fn library_find_bpm_progress<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<BpmProgress>, CommandError> {
    blocking(app, |state| state.bpm_progress()).await
}

/// Tells the pages how the run is going, and what changed: the library
/// (it's asked for again), the open milonga (the main window shows it
/// anew; the player and the display follow).
fn tell<R: Runtime>(app: &AppHandle<R>, state: &AppState, progress: &BpmProgress, news: BpmNews) {
    if news.library {
        emit_pages(app, LIBRARY_EVENT, &LibraryChanged::background());
    }
    if news.milonga {
        let shown = state
            .session()
            .and_then(|session| milonga_changed(app, state, &session));
        if let Err(err) = shown {
            state.problems().record("find_bpm", err);
        }
        let _ = app.emit_to(MAIN_WINDOW, MILONGA_CHANGED_EVENT, ());
    }
    emit_pages(app, FIND_BPM_EVENT, progress);
}
