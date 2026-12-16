import type { CortinaColumn } from "../../ipc/bindings/CortinaColumn";
import type { CortinaSort } from "../../ipc/bindings/CortinaSort";
import type { Track } from "../../ipc/bindings/Track";

/** Titles compared as a person would: case and accents aside ("Ángel" with the A's). */
const titles = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

/**
 * The cortina folder's files in the DJ's order: by title or time, either
 * way; `null`, the folder's own (as Rust lists them). Files with no known
 * time come last either way; ties keep the folder's order.
 */
export function sortCortinas(tracks: Track[], sort: CortinaSort | null): Track[] {
  if (!sort) return tracks;
  const way = sort.descending ? -1 : 1;
  const compare =
    sort.by === "title"
      ? (a: Track, b: Track) => way * titles.compare(a.title, b.title)
      : (a: Track, b: Track) => {
          if (a.durationMs === null || b.durationMs === null)
            return (a.durationMs === null ? 1 : 0) - (b.durationMs === null ? 1 : 0);
          return way * (a.durationMs - b.durationMs);
        };
  // Array.prototype.sort is stable: ties keep the folder's order.
  return [...tracks].sort(compare);
}

/**
 * A column header clicked: another column sorts ascending; the sorted one
 * turns descending, then back to the folder's own order.
 */
export function nextSort(current: CortinaSort | null, column: CortinaColumn): CortinaSort | null {
  if (current?.by !== column) return { by: column, descending: false };
  return current.descending ? null : { by: column, descending: true };
}
