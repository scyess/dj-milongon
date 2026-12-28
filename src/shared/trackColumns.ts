import type { TrackColumn } from "../ipc/bindings/TrackColumn";

/**
 * The track columns a tanda and the library show: each one's header, and
 * its cells' class (their widths: each table's own CSS).
 */
export const COLUMNS: Record<TrackColumn, { label: string; className: string }> = {
  title: { label: "Title", className: "col-title" },
  orchestra: { label: "Orchestra", className: "col-orchestra" },
  singer: { label: "Singer", className: "col-singer" },
  year: { label: "Year", className: "col-year" },
  genre: { label: "Genre", className: "col-genre" },
  time: { label: "Time", className: "col-duration" },
  preview: { label: "Preview", className: "col-actions" },
  album: { label: "Album", className: "col-album" },
  bitRate: { label: "Bit rate", className: "col-bitrate" },
  bpm: { label: "BpM", className: "col-bpm" },
  rating: { label: "Rating", className: "col-rating" },
  comments: { label: "Comments", className: "col-comments" },
  path: { label: "File", className: "col-path" },
};

/**
 * Every column, in the usual order (Rust's `TrackColumn::ALL`): the list to
 * show them from, and where one shown goes among the others (`showColumn`).
 */
export const ALL_COLUMNS: readonly TrackColumn[] = [
  "title",
  "orchestra",
  "singer",
  "album",
  "year",
  "genre",
  "time",
  "bitRate",
  "bpm",
  "rating",
  "comments",
  "path",
  "preview",
];

/**
 * The columns shown to start with, and after "Reset columns" (Rust's
 * `TrackColumn::DEFAULT_ORDER`): those before the new ones, which start
 * hidden.
 */
export const DEFAULT_COLUMNS: readonly TrackColumn[] = [
  "title",
  "orchestra",
  "singer",
  "year",
  "genre",
  "time",
  "preview",
];

/**
 * `shown` with `column` shown too: just after the nearest column before it
 * in the usual order that's shown (first, if none is).
 */
export function showColumn(shown: readonly TrackColumn[], column: TrackColumn): TrackColumn[] {
  if (shown.includes(column)) return [...shown];
  const before = ALL_COLUMNS.slice(0, ALL_COLUMNS.indexOf(column)).reverse();
  const after = before.map((other) => shown.indexOf(other)).find((at) => at >= 0);
  const at = after === undefined ? 0 : after + 1;
  return [...shown.slice(0, at), column, ...shown.slice(at)];
}

/** `shown` without `column`; never without the title. */
export function hideColumn(shown: readonly TrackColumn[], column: TrackColumn): TrackColumn[] {
  return column === "title" ? [...shown] : shown.filter((other) => other !== column);
}

/** Whether `name` is a track column (a check at run time, not a cast). */
export function isColumn(name: unknown): name is TrackColumn {
  return typeof name === "string" && Object.prototype.hasOwnProperty.call(COLUMNS, name);
}
