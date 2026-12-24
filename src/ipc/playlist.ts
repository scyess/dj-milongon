import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Exported } from "./bindings/Exported";
import type { PlaylistImported } from "./bindings/PlaylistImported";
import type { PlaylistFormat } from "./bindings/PlaylistFormat";
import { fileNameFor } from "./milonga";

export type { PlaylistFormat };

/**
 * Typed wrappers for M3U and M3U8 playlists (milestone 12,
 * `src-tauri/src/commands/playlist.rs`).
 */

/**
 * Shows the Save dialog for a playlist of the milonga `name`, in `format`.
 * Returns `null` if cancelled.
 */
export function pickExportPath(name: string, format: PlaylistFormat): Promise<string | null> {
  return save({
    title: "Export playlist",
    defaultPath: `${fileNameFor(name)}.${format}`,
    filters: [{ name: `${format.toUpperCase()} playlist`, extensions: [format] }],
  });
}

/**
 * Writes the open milonga to `path` as a playlist in `format` (its
 * extension added if missing), its files named in full or (`relative`)
 * from the playlist's folder: where, and how many files it lists.
 */
export function exportPlaylist(
  path: string,
  format: PlaylistFormat,
  relative: boolean,
): Promise<Exported> {
  return invoke<Exported>("milonga_export", { path, format, relative });
}

/** Asks which playlist (M3U or M3U8) to import. Returns `null` if cancelled. */
export function pickPlaylistToImport(): Promise<string | null> {
  return open({
    title: "Import playlist",
    filters: [{ name: "Playlist", extensions: ["m3u8", "m3u"] }],
    multiple: false,
    directory: false,
  });
}

/**
 * Reads the playlist at `path` as a new, unsaved milonga in place of the
 * open one (refused while the music plays, unless `stop`): what it holds.
 */
export function importPlaylist(path: string, stop: boolean): Promise<PlaylistImported> {
  return invoke<PlaylistImported>("milonga_import", { path, stop });
}
