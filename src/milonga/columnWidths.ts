import { create } from "zustand";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { clampRound } from "../shared/resize";

/**
 * The tanda columns' widths: what can be resized, how a divider shares the
 * room between two columns, and the widths saved for the app
 * (`Preferences.trackColumnWidths`, the same in every tanda; Rust keeps
 * them within these limits). In CSS pixels.
 */

export type Widths = Partial<Record<TrackColumn, number>>;

/** A resized column's limits (the title, which isn't, keeps at least COLUMN_MIN). */
export const COLUMN_MIN = 30;
export const COLUMN_MAX = 800;

export function clampColumn(width: number): number {
  return clampRound(width, COLUMN_MIN, COLUMN_MAX);
}

/**
 * The columns that keep a width of their own: all but the title (it takes
 * the room left, so the table fills the pane) and 🎧 (its button's width).
 * Rust drops a width saved for either (`TrackColumn::has_own_width`).
 */
export function resizable(column: TrackColumn): boolean {
  return column !== "title" && column !== "preview";
}

/**
 * What gives way when the divider after `column` moves, so it stays under
 * the pointer (a splitter): the first column after it that can change
 * width. The title (`"title"`) takes the room left by itself; another
 * resizable column shrinks or grows by as much. 🎧 can't, so the search
 * goes past it. Null when nothing after it can (the divider then can't
 * move: the column grows to the left, the title giving way).
 */
export function partnerOf(order: readonly TrackColumn[], column: TrackColumn): TrackColumn | null {
  for (const next of order.slice(order.indexOf(column) + 1)) {
    if (next === "title" || resizable(next)) return next;
  }
  return null;
}

/**
 * Whether the divider after `column` can be dragged: a resizable column's,
 * and the title's when a resizable column follows it (that one gives way,
 * and the title takes the difference). Not 🎧's.
 */
export function draggableDivider(order: readonly TrackColumn[], column: TrackColumn): boolean {
  if (resizable(column)) return true;
  if (column !== "title") return false;
  const partner = partnerOf(order, column);
  return partner !== null && partner !== "title";
}

/** What a divider's drag starts from, measured at the press. */
export type Measured = {
  /** The column's width. */
  width: number;
  /** Its partner's, if that's a resizable column (null: the title, or none). */
  other: number | null;
  /** How far the title can shrink (its width less COLUMN_MIN), when it's the one giving way. */
  titleRoom: number;
};

/**
 * How far the divider can move (`by`) with the column at `width` and its
 * partner at `other` (null: the title, which can shrink by `titleRoom`),
 * both kept within their limits. 0 if they're already past them.
 */
export function splitterMove(
  by: number,
  width: number,
  other: number | null,
  titleRoom = Infinity,
): number {
  let low = COLUMN_MIN - width;
  let high = COLUMN_MAX - width;
  if (other === null) {
    high = Math.min(high, titleRoom);
  } else {
    low = Math.max(low, other - COLUMN_MAX);
    high = Math.min(high, other - COLUMN_MIN);
  }
  if (low > high) return 0;
  return Math.round(Math.min(Math.max(by, low), high));
}

/**
 * The widths to save when the divider after `column` moves `by` px from
 * `measured` (`partner`: `partnerOf`). Whole pixels: they're saved as such
 * (a fraction would be refused). The title's own width is never saved: it
 * takes the room left, and keeps at least COLUMN_MIN.
 */
export function splitWidths(
  column: TrackColumn,
  partner: TrackColumn | null,
  by: number,
  measured: Measured,
): Widths {
  const width = Math.round(measured.width);
  const other = measured.other === null ? null : Math.round(measured.other);
  if (column === "title") {
    // Only its partner changes (the title takes the difference).
    if (partner === null || partner === "title" || other === null) return {};
    const step = -splitterMove(-by, other, null, width - COLUMN_MIN);
    return { [partner]: other - step };
  }
  // The title, or nothing, gives way: the column alone.
  if (other === null || partner === null || partner === "title") {
    return { [column]: width + splitterMove(by, width, null, measured.titleRoom) };
  }
  const step = splitterMove(by, width, other);
  return { [column]: width + step, [partner]: other - step };
}

/** `saved` with `changes` (null: back to the usual width). */
export function withWidths(
  saved: Widths,
  changes: Partial<Record<TrackColumn, number | null>>,
): Widths {
  const next = { ...saved };
  for (const [column, width] of Object.entries(changes) as [TrackColumn, number | null][]) {
    if (width === null) delete next[column];
    else next[column] = width;
  }
  return next;
}

/**
 * The CSS variables that give the columns their widths (`--w-<column>`, read
 * by milonga.css): the dragged ones while a divider is dragged, else the
 * saved ones; none for a column at its usual width.
 */
export function widthVariables(saved: Widths, live: Widths | null): Record<string, string> {
  const widths = { ...saved, ...live };
  return Object.fromEntries(
    Object.entries(widths).map(([column, width]) => [`--w-${column}`, `${width}px`]),
  );
}

/**
 * The widths of the columns being resized while the DJ drags (every tanda
 * shows them live; they're saved once let go). Null otherwise.
 */
export const useColumnResize = create<Widths | null>(() => null);
