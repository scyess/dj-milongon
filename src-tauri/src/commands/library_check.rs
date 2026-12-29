//! Commands for looking at the library's files again in the background
//! (at each start, and after the tag mapping changed), in batches, with
//! progress, Cancel and Resume, the rows the page shows first (milestone
//! 21; the owner's choice, 2026-12-28). Thin wiring: the rules are in
//! `check_state.rs`.

use super::check_state::{CHECK_NEWS_EVERY, CHECK_PROGRESS_EVERY, CheckJob, CheckProgress};
use super::library::{LIBRARY_EVENT, LibraryChanged};
use super::*;

/// Sent to the windows showing the library with a [`CheckProgress`] as
/// looking at its files goes on, and once it's over.
pub const LIBRARY_CHECK_EVENT: &str = "library-check";

/// Looks at the library's files again, on a thread of its own (at startup,
/// and after the tag mapping changed: a check going on stops).
pub fn check_library<R: Runtime>(app: &AppHandle<R>) {
    match app.state::<AppState>().check_begin() {
        Ok(Some(job)) => run(app, job),
        Ok(None) => {}
        Err(err) => app
            .state::<AppState>()
            .problems()
            .record("looking at the library's files", err),
    }
}

/// Runs `job` on a thread of its own, the pages hearing how it goes.
fn run<R: Runtime>(app: &AppHandle<R>, job: CheckJob) {
    if let Ok(Some(progress)) = app.state::<AppState>().check_progress() {
        emit_pages(app, LIBRARY_CHECK_EVENT, &progress);
    }
    let worker = app.clone();
    let number = job.number;
    let spawned = std::thread::Builder::new()
        .name("library check".into())
        .spawn(move || {
            let state = worker.state::<AppState>();
            // However the thread ends, the check does: Rust's `finally`.
            let _ends = CheckEnds(&worker, number);
            state.check_run(
                job,
                CHECK_PROGRESS_EVERY,
                CHECK_NEWS_EVERY,
                |progress, news| {
                    if news {
                        emit_pages(&worker, LIBRARY_EVENT, &LibraryChanged::background());
                    }
                    emit_pages(&worker, LIBRARY_CHECK_EVENT, progress);
                },
            );
        });
    if let Err(err) = spawned {
        drop(CheckEnds(app, number));
        app.state::<AppState>()
            .problems()
            .record("starting to look at the library's files", err);
    }
}

/// Ends check `.1`, if it's still the one running, when dropped (its
/// thread ended short, or never started): the pages hear it's over.
struct CheckEnds<'a, R: Runtime>(&'a AppHandle<R>, u64);

impl<R: Runtime> Drop for CheckEnds<'_, R> {
    fn drop(&mut self) {
        if let Some(over) = self.0.state::<AppState>().check_abandon(self.1) {
            emit_pages(self.0, LIBRARY_CHECK_EVENT, &over);
        }
    }
}

/// Cancel: the check stops after its batch, keeping the files left for Resume.
#[tauri::command]
pub async fn library_check_cancel<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    blocking(app, |state| state.check_cancel()).await
}

/// Resume: a cancelled check goes on with the files it left. Whether it
/// did (none left, or one runs: no).
#[tauri::command]
pub async fn library_check_resume<R: Runtime>(app: AppHandle<R>) -> Result<bool, CommandError> {
    let job = blocking(app.clone(), |state| state.check_resume()).await?;
    let resumed = job.is_some();
    if let Some(job) = job {
        run(&app, job);
    }
    Ok(resumed)
}

/// The rows the page shows now (`paths`): looked at first.
#[tauri::command]
pub async fn library_check_first<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
) -> Result<(), CommandError> {
    blocking(app, move |state| state.check_first(paths)).await
}

/// How looking at the files goes, or how the last check went (none since
/// the app started): for a page opened meanwhile.
#[tauri::command]
pub async fn library_check_progress<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<CheckProgress>, CommandError> {
    blocking(app, |state| state.check_progress()).await
}
