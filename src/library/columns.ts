import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { createLiveWidths, type ColumnSet } from "../shared/columnSet";
import { USUAL_COLUMNS } from "../shared/trackColumns";

/**
 * The library's own columns (the owner's call, 2026-12-21): the same ones
 * a tanda has, but which show, their order and their widths are the
 * library's, kept with the app's preferences (`libraryColumns`,
 * `libraryColumnWidths`), the same for every milonga.
 */
export const LIBRARY_COLUMNS: ColumnSet = {
  orderKey: "libraryColumns",
  widthsKey: "libraryColumnWidths",
  live: createLiveWidths(),
  where: "in the library",
};

/**
 * `shown` with `column` shown too: just after the nearest column before it
 * in the usual order that's shown (first, if none is). Rust's
 * `usual_place` follows the same rule.
 */
export function showColumn(shown: readonly TrackColumn[], column: TrackColumn): TrackColumn[] {
  if (shown.includes(column)) return [...shown];
  const before = USUAL_COLUMNS.slice(0, USUAL_COLUMNS.indexOf(column)).reverse();
  const after = before.map((other) => shown.indexOf(other)).find((at) => at >= 0);
  const at = after === undefined ? 0 : after + 1;
  return [...shown.slice(0, at), column, ...shown.slice(at)];
}

/** `shown` without `column`; never without the title. */
export function hideColumn(shown: readonly TrackColumn[], column: TrackColumn): TrackColumn[] {
  return column === "title" ? [...shown] : shown.filter((other) => other !== column);
}
