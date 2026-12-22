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
};

/** Every column, in the usual order (Rust's `TrackColumn::DEFAULT_ORDER`; "Reset columns"). */
export const USUAL_COLUMNS: readonly TrackColumn[] = [
  "title",
  "orchestra",
  "singer",
  "year",
  "genre",
  "time",
  "preview",
];

/** Whether `name` is a track column (a check at run time, not a cast). */
export function isColumn(name: unknown): name is TrackColumn {
  return typeof name === "string" && Object.prototype.hasOwnProperty.call(COLUMNS, name);
}
