//! Commands for M3U and M3U8 playlists (milestone 12): exporting the open
//! milonga (File → Export Playlist…), and importing one as a new milonga
//! (File → Import Playlist…). Thin wiring: the format is `playlist.rs`,
//! the milonga's files in play order `Session::playlist`, an imported
//! one's milonga `Session::imported`.

use super::milonga::{Replaced, replace_milonga};
use super::*;
use crate::playlist::{self, Paths, PlaylistFormat};
use crate::session::ImportCounts;

/// The largest playlist read (a playlist of 20,000 files is about 3 MB).
const MAX_PLAYLIST_BYTES: u64 = 16 * 1024 * 1024;

/// What importing did: the milonga replaced (or not: the music plays), and
/// what the new one holds.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistImported {
    pub replaced: Replaced,
    pub counts: ImportCounts,
}

/// Reads the playlist at `path` (M3U or M3U8) as a new, unsaved milonga in
/// place of the open one: its files grouped into tandas and cortinas by
/// their orchestras. As Open: the page asks about unsaved changes first,
/// and whether to stop the music (`stop`; see `replace_milonga`). The
/// playlist and its files' tags are read before any lock is taken.
#[tauri::command]
pub async fn milonga_import<R: Runtime>(
    app: AppHandle<R>,
    path: String,
    stop: bool,
) -> Result<PlaylistImported, CommandError> {
    let handle = app.clone();
    blocking(app, move |state| {
        let file = Path::new(&path);
        let bytes = read_playlist(file).map_err(CommandError::Import)?;
        let folder = file.parent().unwrap_or(Path::new(""));
        let read = playlist::read::read(&bytes, folder);
        if read.entries.is_empty() {
            return Err(CommandError::EmptyPlaylist);
        }
        let name = read.name_or_file(file);
        let defaults = state.settings()?.get().preferences.milonga_defaults();
        loop {
            let mapping = state.tag_mapping()?;
            let tags = read_files(read.entries.iter().map(|e| e.path.as_str()), &mapping);
            let (session, counts) = Session::imported(&read, &name, &defaults, tags);
            // None: the tag mapping changed while the files were read.
            if let Some(replaced) = replace_milonga(&handle, state, session, stop, Some(&mapping))?
            {
                return Ok(PlaylistImported { replaced, counts });
            }
        }
    })
    .await
}

/// The playlist file's bytes, refusing one too big to be a playlist.
fn read_playlist(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_PLAYLIST_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_PLAYLIST_BYTES {
        return Err(std::io::Error::other("it's too big to be a playlist"));
    }
    Ok(bytes)
}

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
