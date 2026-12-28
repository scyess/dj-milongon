import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { Note } from "../ipc/bindings/Note";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { sortedBy, type Sort } from "../shared/sort";

/**
 * Sorting the library's tracks by a column (its header clicked; the rules
 * every sorted list shares: `shared/sort.ts`): text by its words, years and
 * times as numbers, a blank value last.
 */

/** The library's sort. */
export type LibrarySort = Sort<TrackColumn>;

/** Whether a column can be sorted by: all but 🎧 and the comments (as Rust's `TrackColumn::sortable`). */
export function sortable(column: TrackColumn): boolean {
  return column !== "preview" && column !== "comments";
}

/** A track's value to sort by (null: none, last); its rating from `notes`. */
function valueFor(
  track: LibraryTrack,
  column: TrackColumn,
  notes: Record<string, Note>,
): string | number | null {
  switch (column) {
    case "title":
    case "orchestra":
    case "singer":
    case "genre":
    case "album":
      return track[column]?.trim() || null;
    case "path":
      return track.path;
    case "year":
      return track.year;
    case "time":
      return track.durationMs;
    case "bitRate":
      return track.bitrateKbps ?? null;
    case "bpm":
      return track.bpm;
    case "rating":
      return notes[track.path]?.rating ?? null;
    case "preview":
    case "comments":
      return null;
  }
}

/** `tracks` (in path order) sorted by `sort` (ratings from `notes`); as they are with none. */
export function sortTracks(
  tracks: LibraryTrack[],
  sort: LibrarySort | null,
  notes: Record<string, Note> = {},
): LibraryTrack[] {
  if (!sort || !sortable(sort.by)) return tracks;
  return sortedBy(tracks, (track) => valueFor(track, sort.by, notes), sort.descending);
}
