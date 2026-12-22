//! Commands for the library's saved tandas (its Tandas tab, milestone 11):
//! listing them, saving a milonga's tanda as one ("💾→📚"), removing one,
//! putting one in the milonga. Thin wiring: the rules are in
//! `tandas_state.rs`.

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

/// Saves the milonga's tanda `tanda` to the library ("💾→📚", after its
/// dialog): its name, and orchestra and genre as overrides (null: as
/// derived). Another saved tanda of that name is replaced only with
/// `replace` (else "ask").
#[tauri::command]
pub async fn tanda_to_library<R: Runtime>(
    app: AppHandle<R>,
    tanda: ItemId,
    name: String,
    orchestra: Option<String>,
    genre: Option<String>,
    replace: bool,
) -> Result<TandaSaving, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let as_saved = AsSaved {
            name,
            orchestra,
            genre,
        };
        let saving = state.save_tanda(&mut session, tanda, &as_saved, replace)?;
        if matches!(saving, TandaSaving::Done { .. }) {
            milonga_changed(&handle, state, &session)?;
            emit(&handle, SAVED_TANDAS_EVENT, &());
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
    id: String,
) -> Result<(), CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        state.remove_saved(&mut session, &id)?;
        emit(&handle, SAVED_TANDAS_EVENT, &());
        Ok(())
    })
    .await
}

/// Puts a saved tanda in the milonga as a new tanda, where it was dropped
/// (`target`). Its files' tags are read with no lock held.
#[tauri::command]
pub async fn milonga_insert_saved<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    target: DropTarget,
) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let tanda = state.saved_tanda(&id)?;
        let paths: Vec<&str> = tanda.tracks.iter().map(|t| t.path.as_str()).collect();
        let (read, mut session) =
            state.read_then_lock(|mapping| read_files(paths.iter().copied(), mapping))?;
        session.insert_saved(&tanda, &id, target, read)?;
        milonga_changed(&handle, state, &session)?;
        Ok(session.view())
    })
    .await
}
