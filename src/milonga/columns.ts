import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { DEFAULT_PREFERENCES } from "../settings/preferencesStore";

/**
 * A tanda's track columns, after the track number (which stays first). The
 * DJ drags their headers into another order, the same in every tanda (an
 * app preference, `Preferences.trackColumns`, which Rust keeps whole).
 */

/** Each column's header and its cells' class (widths: milonga.css). */
export const COLUMNS: Record<TrackColumn, { label: string; className: string }> = {
  title: { label: "Title", className: "col-title" },
  orchestra: { label: "Orchestra", className: "col-orchestra" },
  singer: { label: "Singer", className: "col-singer" },
  year: { label: "Year", className: "col-year" },
  genre: { label: "Genre", className: "col-genre" },
  time: { label: "Time", className: "col-duration" },
  preview: { label: "Preview", className: "col-actions" },
};

/** The usual order (Rust's default; "Reset columns"). */
export const DEFAULT_COLUMNS: readonly TrackColumn[] = DEFAULT_PREFERENCES.trackColumns;

/** `order` with `column` moved to where `onto` is (before it if moving left, after if right). */
export function moveColumn(
  order: readonly TrackColumn[],
  column: TrackColumn,
  onto: TrackColumn,
): readonly TrackColumn[] {
  const from = order.indexOf(column);
  const to = order.indexOf(onto);
  if (from === -1 || to === -1 || from === to) return order;
  const next = [...order];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}
