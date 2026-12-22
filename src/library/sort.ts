import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { sortedBy, type Sort } from "../shared/sort";

/**
 * Sorting the library's tracks by a column (its header clicked; the rules
 * every sorted list shares: `shared/sort.ts`): text by its words, years and
 * times as numbers, a blank value last.
 */

/** The library's sort. */
export type LibrarySort = Sort<TrackColumn>;

/** Whether a column can be sorted by: all but 🎧 (as Rust's `TrackColumn::sortable`). */
export function sortable(column: TrackColumn): boolean {
  return column !== "preview";
}

/** A track's value to sort by (null: none, last). */
function valueFor(track: LibraryTrack, column: TrackColumn): string | number | null {
  switch (column) {
    case "title":
    case "orchestra":
    case "singer":
    case "genre":
      return track[column]?.trim() || null;
    case "year":
      return track.year;
    case "time":
      return track.durationMs;
    case "preview":
      return null;
  }
}

/** `tracks` (in path order) sorted by `sort`; as they are with none. */
export function sortTracks(tracks: LibraryTrack[], sort: LibrarySort | null): LibraryTrack[] {
  if (!sort || !sortable(sort.by)) return tracks;
  return sortedBy(tracks, (track) => valueFor(track, sort.by), sort.descending);
}
