import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import type { Exported } from "./bindings/Exported";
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
