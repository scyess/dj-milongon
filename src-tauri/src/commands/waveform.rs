//! The waveform the player bar draws for the playing (or selected) track:
//! wiring around `waveform.rs`.

use std::sync::Arc;

use super::*;
use crate::waveform::{FileWaveforms, WaveformLookup, WaveformStore};

/// Sent to the main window when a waveform it asked for is ready (or found
/// unmeasurable): `WaveformReady`.
pub const WAVEFORM_EVENT: &str = "waveform";

/// Starts the waveforms' store, kept in `waveforms/` in the app's data
/// folder (from startup: `lib.rs`).
pub fn use_waveforms<R: Runtime>(app: &AppHandle<R>, data: &Path) {
    let state = app.state::<AppState>();
    let tell = app.clone();
    let problems = state.problems().clone();
    let store = WaveformStore::start(
        data.join("waveforms"),
        Arc::new(FileWaveforms),
        state.problems().clone(),
        Box::new(move |ready| {
            if let Err(err) = tell.emit_to(MAIN_WINDOW, WAVEFORM_EVENT, ready) {
                problems.record("telling the page a waveform is ready", err);
            }
        }),
    );
    // Set once; a second start of the setup (never) keeps the first.
    let _ = state.waveforms.set(store);
}

/// The waveform of a file of the open milonga or the library, or the one
/// the preview plays (a file of the cortina folder may be neither): ready, or being measured (the page is told when it's
/// ready), or unavailable (no file, or one that can't be decoded).
#[tauri::command]
pub async fn waveform<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<WaveformLookup, CommandError> {
    blocking(app, move |state| {
        // One lock at a time (each let's lock ends with it), in the order:
        // session, library, preview.
        let in_milonga = state.session()?.has_file(&path);
        let in_library = !in_milonga
            && state
                .library()
                .lock()
                .is_some_and(|library| library.contains(&path));
        let previewed = !in_milonga
            && !in_library
            && state
                .preview()?
                .view()
                .is_some_and(|previewed| previewed.path == path);
        if !(in_milonga || in_library || previewed) {
            return Err(CommandError::NotInMilonga);
        }
        let store = state
            .waveforms
            .get()
            .ok_or_else(|| CommandError::Task("the waveforms aren't ready yet".into()))?;
        Ok(store.look(&path))
    })
    .await
}
