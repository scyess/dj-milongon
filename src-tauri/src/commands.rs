//! Tauri commands: the IPC surface the UI calls through `src/ipc/`.
//!
//! Commands stay thin. They call into the domain modules and convert errors to
//! strings the UI can show.

use std::path::PathBuf;

use serde::{Serialize, Serializer};
use tauri::State;
use thiserror::Error;

use crate::tracks::tags::TagMapping;
use crate::tracks::{DroppedTracks, read_dropped};

/// App-wide state, registered with Tauri in `lib.rs` and handed to commands.
pub struct AppState {
    /// Hard-coded defaults until the settings UI (milestone 7).
    pub tag_mapping: TagMapping,
}

#[derive(Debug, Error)]
pub enum CommandError {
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

/// Returns the app version from Cargo.toml, so the UI can show it.
#[tauri::command]
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Reads the tags of files and folders dropped on the window.
///
/// Runs on a blocking thread pool: a big folder means a lot of disk reads, and
/// doing them on Tauri's async runtime would stall the UI.
#[tauri::command]
pub async fn read_tracks(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<DroppedTracks, CommandError> {
    // The closure must own its data ('static), because it runs on another
    // thread that may outlive this call; so clone the mapping in.
    let mapping = state.tag_mapping.clone();
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || read_dropped(&paths, &mapping))
        .await
        .map_err(|err| CommandError::Task(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_version_matches_cargo_manifest() {
        assert_eq!(app_version(), "0.1.0");
    }

    #[test]
    fn errors_serialize_as_their_message() {
        let err = CommandError::Task("boom".into());
        assert_eq!(
            serde_json::to_string(&err).unwrap(),
            r#""internal error: background task failed: boom""#
        );
    }
}
