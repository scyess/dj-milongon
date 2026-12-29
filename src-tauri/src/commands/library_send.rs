//! Commands for ➡ and ⌘↵ in the library (milestone 21, item 6; the
//! owner's, 2026-12-28): library tracks sent into the open milonga, where
//! the main window's selection says, from either window. The rules are
//! the session's (`session/library_send.rs`); this is thin wiring.

use super::milonga::milonga_changed;
use super::*;
use crate::milonga::model::ItemId;
use crate::session::{Sent, TandaChoice};
use crate::tracks::read_dropped;

/// What became of the tracks ➡ sent.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum LibrarySent {
    /// In the milonga: as it is now, and how many went in (a cortina slot
    /// takes one). Boxed: the view is large, the other answer small.
    Added { result: Box<DropResult> },
    /// Nothing selected in the milonga to go by: the tandas to choose from,
    /// in order (the page adds "New Tanda"); nothing was read or changed.
    Choose { tandas: Vec<TandaChoice> },
}

/// The main window's selection changed: one item's id (a tanda, a track, a
/// cortina slot), or none (nothing, or several rows). Where ➡ sends next.
/// `seq` numbers the page's messages, so a late one is ignored.
#[tauri::command]
pub async fn milonga_select<R: Runtime>(
    app: AppHandle<R>,
    id: Option<ItemId>,
    seq: u64,
) -> Result<(), CommandError> {
    blocking(app, move |state| {
        state.session()?.select(id, seq);
        Ok(())
    })
    .await
}

/// ➡ or ⌘↵ in the library: the files at `paths` into the open milonga, at
/// `target` once the DJ chose one of the tandas offered, else where the
/// main window's selection says. One step of the milonga's undo; from the
/// library's own window, the main window is told.
#[tauri::command]
pub async fn library_send<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    paths: Vec<String>,
    target: Option<DropTarget>,
) -> Result<LibrarySent, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // Nothing to go by: the DJ chooses, before any file is read.
        if let Err(tandas) = state.session()?.send_target_or(target) {
            return Ok(LibrarySent::Choose { tandas });
        }
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        // Reading tags is the slow part; done before taking the lock.
        let (dropped, mut session) =
            state.read_then_lock(|mapping| read_dropped(&paths, mapping))?;
        // Where is decided again under the lock: the milonga may have changed.
        let (added, unused) = match session.send(dropped.tracks, target)? {
            Sent::Choose(tandas) => return Ok(LibrarySent::Choose { tandas }),
            Sent::Added { added, unused } => (added, unused),
        };
        milonga_changed(&handle, state, &session)?;
        library_window::tell_main(&handle, window.label());
        Ok(LibrarySent::Added {
            result: Box::new(DropResult {
                view: session.view(),
                added,
                skipped: dropped.skipped,
                unused,
            }),
        })
    })
    .await
}
