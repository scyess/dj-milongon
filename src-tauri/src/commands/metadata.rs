//! Commands for the metadata dialog (milestone 15, step 9): a track's
//! file's metadata, all of it, and writing changes to it. The rules are in
//! `metadata_state.rs`.

use super::library::{LIBRARY_EVENT, LibraryChanged};
use super::metadata_state::Rewritten;
use super::milonga::milonga_changed;
use super::*;
use crate::tracks::metadata::{MetadataTag, TrackMetadata};
use crate::tracks::write::TagChange;

/// The metadata of the file at `path` (the open milonga's or the library's).
#[tauri::command]
pub async fn track_metadata<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<TrackMetadata, CommandError> {
    blocking(app, move |state| state.track_metadata(&path)).await
}

/// "Add Custom Tag" in the metadata dialog: the tag named `name` for the
/// file at `path` (its own, or a new one), or why it can't be.
#[tauri::command]
pub async fn track_metadata_custom<R: Runtime>(
    app: AppHandle<R>,
    path: String,
    name: String,
) -> Result<MetadataTag, CommandError> {
    blocking(app, move |state| state.track_metadata_custom(&path, &name)).await
}

/// "Write changes back to original file" from the metadata dialog: writes
/// `changes` into the file at `path`, then the milonga and the library show
/// what it says now. Only ever the DJ's explicit action, after the
/// question; never as a side effect. The milonga as it is then.
#[tauri::command]
pub async fn track_metadata_write<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    path: String,
    changes: Vec<TagChange>,
) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // No lock held while the file is written (see `metadata_state.rs`).
        let Rewritten {
            in_milonga,
            in_library,
        } = state.track_metadata_write(&path, &changes)?;
        if in_library {
            emit_pages(&handle, LIBRARY_EVENT, &LibraryChanged { added: 0 });
        }
        let session = state.session()?;
        if in_milonga {
            // Its rows, and the display, show what the file says now; from
            // the library's own window, the main window is told.
            milonga_changed(&handle, state, &session)?;
            library_window::tell_main(&handle, window.label());
        }
        Ok(session.view())
    })
    .await
}
