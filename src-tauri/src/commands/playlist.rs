//! Commands for M3U and M3U8 playlists (milestone 12): exporting the open
//! milonga (File → Export Playlist…). Thin wiring: the format is
//! `playlist.rs`, the milonga's files in play order `Session::playlist`.

use super::*;
use crate::playlist::{self, Paths, PlaylistFormat};

/// What exporting did.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Exported {
    /// Where it was written: the path asked for, with the format's
    /// extension if it had no playlist's.
    pub path: String,
    /// The files listed.
    pub files: u32,
    /// Files left out: their names have a line break, which no playlist
    /// can hold.
    pub left_out: u32,
}

/// Writes the open milonga to `path` as a playlist in `format` (both
/// UTF-8), its files named in full or, with `relative`, from the
/// playlist's folder (a file on another drive in full). Written safely: a
/// playlist already there is replaced only once all of it is written.
#[tauri::command]
pub async fn milonga_export<R: Runtime>(
    app: AppHandle<R>,
    path: String,
    format: PlaylistFormat,
    relative: bool,
) -> Result<Exported, CommandError> {
    blocking(app, move |state| {
        let (name, entries) = state.session()?.playlist();
        let file = playlist::with_extension(Path::new(&path), format);
        let folder = file.parent().unwrap_or(Path::new(""));
        let paths = if relative {
            Paths::Relative
        } else {
            Paths::Full
        };
        let written = playlist::write(&name, &entries, paths, folder, playlist::same_volume);
        playlist::save(&file, &written.text).map_err(CommandError::Export)?;
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Ok(Exported {
            path: file.to_string_lossy().into_owned(),
            files: count(entries.len() - written.left_out),
            left_out: count(written.left_out),
        })
    })
    .await
}
