//! Commands for the library's saved tandas (its Tandas tab, milestone 11):
//! listing them, saving a milonga's tanda as one (its menu, or a drop into
//! the library), removing one, putting one in the milonga. Thin wiring:
//! the rules are in `tandas_state.rs`.

use super::milonga::milonga_changed;
use super::tandas_state::{SavedTandaView, TandaSaving};
use super::*;
use crate::milonga::model::ItemId;
use crate::session::AsSaved;

/// Sent to the main window when the saved tandas changed: the Tandas tab
/// asks for them again.
pub const SAVED_TANDAS_EVENT: &str = "saved-tandas";

/// The saved tandas, for the Tandas tab.
#[tauri::command]
pub async fn saved_tandas<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Vec<SavedTandaView>, CommandError> {
    blocking(app, |state| state.saved_tandas_view()).await
}

/// Saves the milonga's tanda `tanda` to the library (after "Add New to
/// Library", or "Update in Library"): its name, and orchestra and genre as overrides (null: as
/// derived). Another saved tanda of that name is replaced only with
/// `replace` (else "ask"). `as_new`: a new saved tanda, even for one
/// linked ("Add New to Library…").
#[tauri::command]
pub async fn tanda_to_library<R: Runtime>(
    app: AppHandle<R>,
    tanda: ItemId,
    name: String,
    orchestra: Option<String>,
    genre: Option<String>,
    replace: bool,
    as_new: bool,
) -> Result<TandaSaving, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let as_saved = AsSaved {
            name,
            orchestra,
            genre,
        };
        let saving = state.save_tanda(&mut session, tanda, &as_saved, replace, as_new)?;
        if matches!(saving, TandaSaving::Done { .. }) {
            milonga_changed(&handle, state, &session)?;
            emit_pages(&handle, SAVED_TANDAS_EVENT, &());
        }
        Ok(saving)
    })
    .await
}

/// Removes a saved tanda (the page asked first, and asks for the milonga
/// again: its tandas linked to it are as if never saved).
#[tauri::command]
pub async fn saved_tanda_remove<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    id: String,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        state.remove_saved(&mut session, &id)?;
        emit_pages(&handle, SAVED_TANDAS_EVENT, &());
        library_window::tell_main(&handle, window.label());
        Ok(())
    })
    .await
}

/// Puts a saved tanda in the milonga as a new tanda, where it was dropped
/// (`target`), dragged within the main window.
#[tauri::command]
pub async fn milonga_insert_saved<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    target: DropTarget,
) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        insert_saved(&handle, state, &id, target).map(|(view, _)| view)
    })
    .await
}

/// Puts the saved tanda `id` in the milonga as a new tanda at `target`
/// (dragged within the main window, or from the library's own window as
/// its file): the milonga now, and how many tracks it brought. Its files'
/// tags are read with no lock held.
pub(super) fn insert_saved<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    id: &str,
    target: DropTarget,
) -> Result<(MilongaView, usize), CommandError> {
    let tanda = state.saved_tanda(id)?;
    let paths: Vec<&str> = tanda.tracks.iter().map(|t| t.path.as_str()).collect();
    let (read, mut session) =
        state.read_then_lock(|mapping| read_files(paths.iter().copied(), mapping))?;
    session.insert_saved(&tanda, id, target, read)?;
    milonga_changed(app, state, &session)?;
    Ok((session.view(), tanda.tracks.len()))
}
