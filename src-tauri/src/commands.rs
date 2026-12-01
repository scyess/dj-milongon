//! Tauri commands: the IPC surface the UI calls through `src/ipc/`.
//!
//! Commands stay thin. They lock state, call into the domain modules, and
//! convert errors to strings the UI can show.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Serialize, Serializer};
use tauri::{AppHandle, Manager};
use thiserror::Error;

use crate::milonga::session::{
    DropResult, DropTarget, Edit, MilongaView, Session, SessionError, TrackPos,
};
use crate::tracks::read_dropped;
use crate::tracks::tags::TagMapping;

/// App-wide state, registered with Tauri in `lib.rs` and looked up by commands.
pub struct AppState {
    /// Hard-coded defaults until the settings UI (milestone 7).
    tag_mapping: TagMapping,
    // A Mutex, like a `synchronized` block guarding the field. Unlike Java,
    // the data is *inside* the lock, so it can't be touched without locking.
    session: Mutex<Session>,
}

impl AppState {
    pub fn new(tag_mapping: TagMapping) -> Self {
        Self {
            tag_mapping,
            session: Mutex::new(Session::new()),
        }
    }

    fn session(&self) -> Result<MutexGuard<'_, Session>, CommandError> {
        // The lock is "poisoned" only if a thread panicked while holding it.
        self.session.lock().map_err(|_| CommandError::Poisoned)
    }
}

#[derive(Debug, Error)]
pub enum CommandError {
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error("internal error: the milonga lock was poisoned by an earlier crash")]
    Poisoned,
    #[error("internal error: background task failed: {0}")]
    Task(String),
}

/// Tauri sends command errors to the UI as JSON. We send the message string,
/// which the UI shows as-is; `invoke()` rejects its promise with it.
impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// Runs `work` on a blocking thread pool, so disk work never stalls Tauri's
/// async runtime (which also serves the UI).
async fn blocking<T, F>(app: AppHandle, work: F) -> Result<T, CommandError>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T, CommandError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || work(app.state::<AppState>().inner()))
        .await
        .map_err(|err| CommandError::Task(err.to_string()))?
}

/// Returns the app version from Cargo.toml, so the UI can show it.
#[tauri::command]
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The open milonga.
#[tauri::command]
pub async fn milonga_view(app: AppHandle) -> Result<MilongaView, CommandError> {
    blocking(app, |state| Ok(state.session()?.view())).await
}

/// Replaces the open milonga with an empty one. The UI asks about unsaved changes first.
#[tauri::command]
pub async fn milonga_new(app: AppHandle) -> Result<MilongaView, CommandError> {
    blocking(app, |state| {
        let mut session = state.session()?;
        *session = Session::new();
        Ok(session.view())
    })
    .await
}

/// Opens a milonga file. The UI asks about unsaved changes first.
#[tauri::command]
pub async fn milonga_open(app: AppHandle, path: String) -> Result<MilongaView, CommandError> {
    blocking(app, move |state| {
        // Read the file and its tracks' tags before locking, so the UI stays
        // responsive and a failed open leaves the current milonga untouched.
        let opened = Session::open(Path::new(&path), &state.tag_mapping)?;
        let mut session = state.session()?;
        *session = opened;
        Ok(session.view())
    })
    .await
}

/// Saves the milonga: to `path` if given (Save As), else where it was last saved.
#[tauri::command]
pub async fn milonga_save(
    app: AppHandle,
    path: Option<String>,
) -> Result<MilongaView, CommandError> {
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.save(path.as_deref().map(Path::new))?;
        Ok(session.view())
    })
    .await
}

/// Applies an edit made in the editor (move, remove, override...).
#[tauri::command]
pub async fn milonga_edit(app: AppHandle, edit: Edit) -> Result<MilongaView, CommandError> {
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.apply(edit)?;
        Ok(session.view())
    })
    .await
}

/// "Write changes back to original file": saves a track's overrides into its audio file's tags.
/// Only ever called from the DJ's explicit action; never as a side effect.
#[tauri::command]
pub async fn milonga_write_tags(app: AppHandle, at: TrackPos) -> Result<MilongaView, CommandError> {
    blocking(app, move |state| {
        let mut session = state.session()?;
        session.write_tags(at, &state.tag_mapping)?;
        Ok(session.view())
    })
    .await
}

/// Adds files and folders dropped from Finder to the milonga.
#[tauri::command]
pub async fn milonga_drop(
    app: AppHandle,
    paths: Vec<String>,
    target: DropTarget,
) -> Result<DropResult, CommandError> {
    blocking(app, move |state| {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        // Reading tags is the slow part; do it before taking the lock.
        let dropped = read_dropped(&paths, &state.tag_mapping);
        let mut session = state.session()?;
        let (added, unused) = session.add_tracks(dropped.tracks, target)?;
        Ok(DropResult {
            view: session.view(),
            added,
            skipped: dropped.skipped,
            unused,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::milonga::model::EditError;

    #[test]
    fn app_version_matches_cargo_manifest() {
        assert_eq!(app_version(), "0.1.0");
    }

    #[test]
    fn errors_serialize_as_their_message() {
        let err = CommandError::Session(SessionError::Edit(EditError::NoSuchTanda(2)));
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#""there is no tanda 3""#
        );
    }
}
