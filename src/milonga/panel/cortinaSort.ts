import type { CortinaColumn } from "../../ipc/bindings/CortinaColumn";
import type { Track } from "../../ipc/bindings/Track";
import { nextSort, sortedBy, type Sort } from "../../shared/sort";

export { nextSort };

/**
 * The cortina folder's files in the DJ's order: by title or time, either
 * way; `null`, the folder's own (as Rust lists them). The rules every
 * sorted list shares: `shared/sort.ts`.
 */
export function sortCortinas(tracks: Track[], sort: Sort<CortinaColumn> | null): Track[] {
  if (!sort) return tracks;
  const valueOf = (track: Track) => (sort.by === "title" ? track.title : track.durationMs);
  return sortedBy(tracks, valueOf, sort.descending);
}
