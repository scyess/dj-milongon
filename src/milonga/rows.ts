import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { rowById, rowId, rowOrder, rowsSelection, type Row, type Selection } from "./selection";

export { rowOrder };

/**
 * Selecting several rows (the owner's rules, 2026-12-17): tracks and filled
 * cortina slots, never tandas. A plain click selects one row; ⌘-click
 * (Ctrl-click on Windows) adds or removes one; Shift-click selects every row
 * from the last one clicked to this one, in play order, across tandas (empty
 * cortina slots left out); ⌘A selects them all.
 */

/** How a row was clicked. */
import type { ClickMode } from "../shared/clickMode";

export type { ClickMode };

/** The selected rows (none for a tanda or nothing). */
export function rowsOf(selection: Selection): Row[] {
  if (!selection || selection.kind === "tanda") return [];
  return selection.kind === "rows" ? selection.rows : [selection];
}

export function sameRow(a: Row, b: Row): boolean {
  return a.kind === "track" && b.kind === "track"
    ? a.at.tanda === b.at.tanda && a.at.index === b.at.index
    : a.kind === "cortina" && b.kind === "cortina" && a.slot === b.slot;
}

export function isRowSelected(selection: Selection, row: Row): boolean {
  return rowsOf(selection).some((selected) => sameRow(selected, row));
}

/**
 * The selection after clicking `row` (`mode`), and the row later
 * Shift-clicks count from (`anchor`, by id: it follows the row through
 * edits).
 */
export function clickRow(
  view: MilongaView,
  selection: Selection,
  anchor: ItemId | null,
  row: Row,
  mode: ClickMode,
  folded: (tanda: number) => boolean = () => false,
): { selection: Selection; anchor: ItemId | null } {
  const order = shownRows(view, folded);
  const at = (r: Row) => order.findIndex((other) => sameRow(other, r));
  const inOrder = (rows: Row[]) => [...rows].sort((a, b) => at(a) - at(b));
  const from = anchor === null ? null : rowById(view, anchor);
  if (mode === "range" && from && at(from) >= 0 && at(row) >= 0) {
    const [first, last] = [at(from), at(row)].sort((a, b) => a - b);
    return { selection: rowsSelection(order.slice(first, last + 1)), anchor };
  }
  const id = rowId(view, row);
  if (mode === "toggle") {
    // Only rows that can be selected together: not an empty slot clicked alone.
    const rows = rowsOf(selection).filter((other) => at(other) >= 0);
    const next = isRowSelected(selection, row)
      ? rows.filter((other) => !sameRow(other, row))
      : inOrder([...rows, row]);
    return { selection: rowsSelection(next), anchor: id };
  }
  return { selection: row, anchor: id };
}

/** ⌘A: every track and filled cortina slot (but a folded tanda's tracks). */
export function allRows(
  view: MilongaView,
  folded: (tanda: number) => boolean = () => false,
): Selection {
  return rowsSelection(shownRows(view, folded));
}

/**
 * The rows in play order, but the tracks of the tandas `folded` says are
 * (milestone 18): a row that can't be seen is never selected, so never
 * removed or dragged unseen.
 */
function shownRows(view: MilongaView, folded: (tanda: number) => boolean): Row[] {
  return rowOrder(view).filter((row) => row.kind !== "track" || !folded(row.at.tanda));
}

/**
 * `selection` without the tracks of the tandas `folded` says are (a tanda
 * just folded); the same object if it has none of them.
 */
export function withoutFolded(selection: Selection, folded: (tanda: number) => boolean): Selection {
  const rows = rowsOf(selection);
  const kept = rows.filter((row) => row.kind !== "track" || !folded(row.at.tanda));
  return kept.length === rows.length ? selection : rowsSelection(kept);
}

/** The ids of the selected rows, for Rust (Delete). */
export function selectedIds(view: MilongaView, selection: Selection): ItemId[] {
  return rowsOf(selection).flatMap((row) => {
    const id = rowId(view, row);
    return id === null ? [] : [id];
  });
}
