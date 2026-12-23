//! Commands for the open milonga (new, open, save, edit, undo and redo,
//! drop, write tags) and the recovery copy of unsaved changes.

use super::display::{close_display, follow_display};
use super::library::{milonga_into_library, renew_in_library};
use super::menu::{refresh_menu, show_undo_redo};
use super::state::Swap;
use super::*;
use crate::library::saved::dropped_id;
use crate::milonga::model::{ItemId, PathMove};
use crate::session::{Focus, read_files};
use crate::tracks::find::{Found, find_missing, written_name};

/// The open milonga.
#[tauri::command]
pub async fn milonga_view<R: Runtime>(app: AppHandle<R>) -> Result<MilongaView, CommandError> {
    blocking(app, |state| Ok(state.session()?.view())).await
}

/// What New or Open did.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Replaced {
    /// The other milonga is open. (Boxed: a `MilongaView` is large, and an
    /// enum is as big as its largest variant.)
    Done { view: Box<MilongaView> },
    /// Nothing changed: the milonga is playing and the DJ hasn't agreed to
    /// stop it. The UI asks, then calls again with `stop`.
    Playing,
}

/// Replaces the open milonga with an empty one. The UI asks about unsaved
/// changes first, and whether to stop the music (`stop`: see [`replace_milonga`]).
#[tauri::command]
pub async fn milonga_new<R: Runtime>(
    app: AppHandle<R>,
    stop: bool,
) -> Result<Replaced, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // The new milonga's fade time is the app's default now.
        let fade_ms = state.settings()?.get().preferences.default_fade_ms;
        let new = Session::with_fade_ms(fade_ms);
        // No files, so no tags read: it can't come back `None` (were it
        // to, an internal error, not a false "playing").
        replace_milonga(&handle, state, new, stop, None)?
            .ok_or_else(|| CommandError::Task("the new milonga wasn't put in place".into()))
    })
    .await
}

/// Opens a milonga file. The UI asks about unsaved changes first, and
/// whether to stop the music (`stop`: see [`replace_milonga`]).
#[tauri::command]
pub async fn milonga_open<R: Runtime>(
    app: AppHandle<R>,
    path: String,
    stop: bool,
) -> Result<Replaced, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // Read the file and its tracks' tags before locking, so the UI stays
        // responsive and a failed open leaves the current milonga (and the
        // music) untouched.
        let fade_ms = state.settings()?.get().preferences.default_fade_ms;
        loop {
            let mapping = state.tag_mapping()?;
            let opened = Session::open(Path::new(&path), &mapping, fade_ms)?;
            // None: the tag mapping changed while the files were read.
            if let Some(replaced) = replace_milonga(&handle, state, opened, stop, Some(&mapping))? {
                if let Replaced::Done { view } = &replaced
                    && let Some(path) = &view.path
                {
                    remember_recent(&handle, state, path);
                }
                return Ok(replaced);
            }
        }
    })
    .await
}

/// Saves the milonga: to `path` if given (Save As), else where it was last saved.
#[tauri::command]
pub async fn milonga_save<R: Runtime>(
    app: AppHandle<R>,
    path: Option<String>,
) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        if let Some(err) = session
            .save(path.as_deref().map(Path::new))?
            .previous_not_kept
        {
            state
                .problems()
                .record("keeping the milonga's previous version", err);
        }
        // Saved: no unsaved changes to keep.
        state.recovery().changed(session.unsaved());
        let view = session.view();
        drop(session);
        // Saved: recent, as an opened milonga is (as macOS apps do), by the
        // file actually written (`.milonga` added if it was left out).
        if let Some(saved) = &view.path {
            remember_recent(&handle, state, saved);
        }
        Ok(view)
    })
    .await
}

/// A milonga opened or saved: first in Open Recent, kept for the next start,
/// and the menu built again. Best effort (the open or save went through):
/// a failure is recorded. The settings are released before the menu is
/// built: that waits on the main thread, which may want them (its menu
/// handler), so never hold them while it does.
fn remember_recent<R: Runtime>(app: &AppHandle<R>, state: &AppState, path: &str) {
    match state.settings() {
        Ok(mut settings) => state.remember(&mut settings, "remembering a recent milonga", |s| {
            s.recent_milongas = crate::settings::recent::opened(&s.recent_milongas, path)
        }),
        Err(err) => state.problems().record("remembering a recent milonga", err),
    }
    refresh_menu(app);
}

/// Applies an edit made in the editor (move, remove, override...).
#[tauri::command]
pub async fn milonga_edit<R: Runtime>(
    app: AppHandle<R>,
    edit: Edit,
) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.apply(edit)?;
        milonga_changed(&handle, state, &session)?;
        Ok(session.view())
    })
    .await
}

/// What Undo or Redo did: the milonga now, and the change taken back or
/// made again ("Move Track"; none if there was nothing to undo or redo).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Undone {
    pub view: MilongaView,
    #[ts(optional = nullable)]
    pub action: Option<String>,
    /// Where the change shows, for the page to take the DJ there.
    #[ts(optional = nullable)]
    pub focus: Option<Focus>,
}

/// What "Try to find missing files" did, for the page's notice. Counted in
/// files (one used in several rows counts once); named by file name.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Repaired {
    pub view: MilongaView,
    /// The missing files looked for.
    pub missing: u32,
    /// Those found, now in the milonga.
    pub found: u32,
    /// Those with no file of their name in the folder.
    pub not_found: Vec<String>,
    /// Those with several files of their name, none a better match: left alone.
    pub unclear: Vec<String>,
}

/// "Try to find missing files": looks for the milonga's missing files (or
/// only the row `only`'s) in `folder` and its subfolders, and puts those
/// found in their place, one step to undo. The folder is remembered for
/// next time. The search and the tags are read with no lock held.
#[tauri::command]
pub async fn milonga_repair<R: Runtime>(
    app: AppHandle<R>,
    folder: String,
    only: Option<ItemId>,
) -> Result<Repaired, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let root = PathBuf::from(&folder);
        if !root.is_dir() {
            return Err(CommandError::NoFolder);
        }
        let asked = state.session()?.to_repair(only);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        if asked.missing.is_empty() {
            // Nothing to look for: no folder searched, none remembered.
            return Ok(Repaired {
                view: state.session()?.view(),
                missing: 0,
                found: 0,
                not_found: Vec::new(),
                unclear: Vec::new(),
            });
        }
        {
            let mut settings = state.settings()?;
            state.remember(&mut settings, "remembering the repair folder", |s| {
                s.repair_folder = Some(folder);
            });
        }
        let mapping = state.tag_mapping()?;
        let Found {
            moves,
            not_found,
            unclear,
        } = find_missing(&asked.missing, &root);
        let found = |mapping| read_files(moves.iter().map(|(_, to)| to.as_str()), mapping);
        let mut read = found(&mapping);
        let mut session = state.session()?;
        // The DJ changed the tag mapping meanwhile, and its re-read may
        // already be done: read them again with it (rare, so under the lock).
        let now = state.tag_mapping()?;
        if now != mapping {
            read = found(&now);
        }
        // Their comments and ratings follow (kept at the old paths too).
        let followed = moves.clone();
        let moves = (moves.into_iter())
            .map(|(from, to)| PathMove { from, to })
            .collect();
        let repaired = session.repair(&asked, moves, only, read)?;
        if repaired > 0
            && let Err(err) = state.notes_follow(&followed)
        {
            state
                .problems()
                .record("copying comments to a repaired file", err);
        }
        milonga_changed(&handle, state, &session)?;
        if repaired > 0 {
            // Their comments and ratings at the new paths, in the library's
            // own window too.
            emit_others(&handle, Some(MAIN_WINDOW), library::NOTES_EVENT, &());
        }
        let names = |paths: Vec<String>| paths.iter().map(|p| written_name(p)).collect();
        Ok(Repaired {
            view: session.view(),
            missing: count(asked.missing.len()),
            found: count(repaired),
            not_found: names(not_found),
            unclear: names(unclear),
        })
    })
    .await
}

/// Where "Try to find missing files" starts its folder dialog: the folder
/// it last searched, if it's still there.
#[tauri::command]
pub async fn repair_folder<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, CommandError> {
    blocking(app, |state| {
        let folder = state.settings()?.get().repair_folder.clone();
        Ok(folder.filter(|folder| Path::new(folder).is_dir()))
    })
    .await
}

/// Takes back the milonga's last change (Edit → Undo, ⌘Z).
#[tauri::command]
pub async fn milonga_undo<R: Runtime>(app: AppHandle<R>) -> Result<Undone, CommandError> {
    history_step(app, Session::undo).await
}

/// Makes the last undone change again (Edit → Redo, ⇧⌘Z).
#[tauri::command]
pub async fn milonga_redo<R: Runtime>(app: AppHandle<R>) -> Result<Undone, CommandError> {
    history_step(app, Session::redo).await
}

async fn history_step<R: Runtime>(
    app: AppHandle<R>,
    step: fn(&mut Session) -> Option<(&'static str, Focus)>,
) -> Result<Undone, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut session = state.session()?;
        let done = step(&mut session);
        if done.is_some() {
            milonga_changed(&handle, state, &session)?;
        }
        Ok(Undone {
            view: session.view(),
            action: done.map(|(action, _)| action.to_owned()),
            focus: done.map(|(_, focus)| focus),
        })
    })
    .await
}

/// "Write changes back to original file": saves a track's overrides into its audio file's tags.
/// Only ever called from the DJ's explicit action; never as a side effect.
#[tauri::command]
pub async fn milonga_write_tags<R: Runtime>(
    app: AppHandle<R>,
    at: TrackPos,
) -> Result<MilongaView, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        // In the lock order: the mapping (settings) is copied after the session.
        let mut session = state.session()?;
        if let Some(path) = session.write_tags(at, &state.tag_mapping()?)? {
            renew_in_library(&handle, state, &session, &path);
        }
        // What the file now says can differ from the edit (a field cleared
        // may come from a later tag), and the display shows it too.
        milonga_changed(&handle, state, &session)?;
        Ok(session.view())
    })
    .await
}

/// Adds files and folders dropped from Finder to the milonga.
#[tauri::command]
pub async fn milonga_drop<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    target: DropTarget,
) -> Result<DropResult, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        // A saved tanda dragged from the library's own window: it goes in
        // as itself, a new tanda.
        if let Some(id) = dropped_id(&paths) {
            let (view, added) = tandas::insert_saved(&handle, state, &id, target)?;
            let added = u32::try_from(added).unwrap_or(u32::MAX);
            return Ok(DropResult {
                view,
                added,
                skipped: 0,
                unused: 0,
            });
        }
        // Reading tags is the slow part; done before taking the lock.
        let (dropped, mut session) =
            state.read_then_lock(|mapping| read_dropped(&paths, mapping))?;
        let (added, unused) = session.add_tracks(dropped.tracks, target)?;
        milonga_changed(&handle, state, &session)?;
        Ok(DropResult {
            view: session.view(),
            added,
            skipped: dropped.skipped,
            unused,
        })
    })
    .await
}

/// The milonga changed: the player re-checks what's next, and the UI gets
/// positions that match the new layout.
pub(super) fn milonga_changed<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    session: &Session,
) -> Result<(), CommandError> {
    // Unsaved changes are kept for after a crash (written later, off the lock).
    state.recovery().changed(session.unsaved());
    milonga_into_library(app, state, session);
    show_undo_redo(app, state.undo_labels(session));
    let mut player = state.player()?;
    player.refresh(session.milonga());
    let view = state.playback_view(&player, session.milonga());
    emit(app, PLAYBACK_EVENT, &view);
    follow_display(app, state, session, &view, true)
}

/// Puts `milonga` in place of the open one, as [`AppState::swap_session`]
/// decides (it says why not), then tells the windows; with `stop`, the
/// display window closes too.
///
/// `read_with` is the tag mapping `milonga`'s files were read with. `None`
/// back (nothing changed) if the DJ has changed the mapping since: the
/// caller reads them again. (Checked under the session's lock, so a change
/// saved later re-reads this milonga's files.)
fn replace_milonga<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    milonga: Session,
    stop: bool,
    read_with: Option<&TagMapping>,
) -> Result<Option<Replaced>, CommandError> {
    let view = {
        let mut session = state.session()?;
        match state.swap_session(&mut session, milonga, stop, read_with)? {
            Swap::MappingChanged => return Ok(None),
            Swap::Playing => return Ok(Some(Replaced::Playing)),
            Swap::Done => {}
        }
        milonga_changed(app, state, &session)?;
        session.view()
    };
    if stop {
        close_display(app);
    }
    Ok(Some(Replaced::Done {
        view: Box::new(view),
    }))
}

/// Unsaved changes an earlier run left (it ended without saving them: a
/// crash, a forced quit), offered back at startup.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecoveryOffer {
    /// The milonga's name, as the window shows it.
    pub name: String,
}

/// What the last run left unsaved, if anything (see `recovery.rs`).
#[tauri::command]
pub async fn recovery_offer<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<RecoveryOffer>, CommandError> {
    blocking(app, |state| {
        Ok(state.recovery().offer().map(|snapshot| {
            // Named as it will be once restored: without its file if that's gone.
            let path = snapshot.path.filter(|path| path.is_file());
            RecoveryOffer {
                name: milonga_name(&snapshot.milonga, path.as_deref()),
            }
        }))
    })
    .await
}

/// Opens the unsaved changes the last run left, as unsaved changes to the
/// milonga they belong to (see `Session::recovered`); the DJ agreed
/// (`recovery_offer`). `stop` as for Open. The copy offered goes only once
/// they're open.
#[tauri::command]
pub async fn recovery_restore<R: Runtime>(
    app: AppHandle<R>,
    stop: bool,
) -> Result<Replaced, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        loop {
            let mapping = state.tag_mapping()?;
            let snapshot = state.recovery().offer().ok_or(CommandError::NoRecovery)?;
            let session = Session::recovered(snapshot.milonga, snapshot.path, &mapping);
            // None: the tag mapping changed while the files were read.
            match replace_milonga(&handle, state, session, stop, Some(&mapping))? {
                Some(Replaced::Playing) => return Ok(Replaced::Playing),
                Some(done) => {
                    state.recovery().discard_offer();
                    return Ok(done);
                }
                None => {}
            }
        }
    })
    .await
}

/// Removes the unsaved changes the last run left: the DJ discarded them.
#[tauri::command]
pub async fn recovery_discard<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    blocking(app, |state| {
        state.recovery().discard_offer();
        Ok(())
    })
    .await
}

/// Removes this run's copy of unsaved changes: the window is closing, and
/// the DJ discarded them (or there were none).
#[tauri::command]
pub async fn recovery_clear<R: Runtime>(app: AppHandle<R>) -> Result<(), CommandError> {
    blocking(app, |state| {
        state.recovery().clear_now();
        Ok(())
    })
    .await
}
