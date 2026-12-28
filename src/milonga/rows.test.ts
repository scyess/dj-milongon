import { describe, expect, it } from "vitest";
import { makeTanda, makeTrackView, makeView } from "../test/milonga";
import { allRows, clickRow, rowOrder, selectedIds, withoutFolded } from "./rows";
import { rowId, type Row, type Selection } from "./selection";

// Tanda 1: A, B | slot 0: K (a cortina) | Tanda 2: C | slot 1: empty | Tanda 3: D
const view = makeView({
  tandas: [makeTanda(["A", "B"]), makeTanda(["C"]), makeTanda(["D"])],
  cortinas: [makeTrackView({ title: "K" }), null],
});
const track = (tanda: number, index: number): Row => ({ kind: "track", at: { tanda, index } });
const slot = (n: number): Row => ({ kind: "cortina", slot: n });
const id = (row: Row) => rowId(view, row);

describe("rows", () => {
  it("are the tracks and filled cortina slots, in play order", () => {
    expect(rowOrder(view)).toEqual([track(0, 0), track(0, 1), slot(0), track(1, 0), track(2, 0)]);
    expect(allRows(view)).toEqual({ kind: "rows", rows: rowOrder(view) });
  });

  it("a plain click selects one row, and counts from it", () => {
    const click = clickRow(view, null, null, track(0, 1), "only");
    expect(click).toEqual({ selection: track(0, 1), anchor: id(track(0, 1)) });
  });

  it("⌘-click adds or takes out a row, kept in play order", () => {
    let { selection, anchor } = clickRow(view, track(1, 0), null, track(0, 0), "toggle");
    expect(selection).toEqual({ kind: "rows", rows: [track(0, 0), track(1, 0)] });
    expect(anchor).toBe(id(track(0, 0)));
    ({ selection, anchor } = clickRow(view, selection, anchor, slot(0), "toggle"));
    expect(selection).toEqual({ kind: "rows", rows: [track(0, 0), slot(0), track(1, 0)] });
    ({ selection } = clickRow(view, selection, anchor, track(0, 0), "toggle"));
    ({ selection } = clickRow(view, selection, anchor, slot(0), "toggle"));
    expect(selection, "down to one: a single selection").toEqual(track(1, 0));
    ({ selection } = clickRow(view, selection, anchor, track(1, 0), "toggle"));
    expect(selection).toBeNull();
  });

  it("⌘-click from an empty slot selected alone leaves the slot out", () => {
    const { selection } = clickRow(view, slot(1), id(slot(1)), track(0, 0), "toggle");
    expect(selection).toEqual(track(0, 0));
  });

  it("Shift-click selects every row between, across tandas, empty slots left out", () => {
    const anchor = id(track(2, 0));
    const { selection } = clickRow(view, track(2, 0), anchor, track(0, 1), "range");
    expect(selection).toEqual({
      kind: "rows",
      rows: [track(0, 1), slot(0), track(1, 0), track(2, 0)],
    });
    // Without a row to count from: just this one.
    expect(clickRow(view, null, null, track(0, 1), "range").selection).toEqual(track(0, 1));
  });

  it("leave a folded tanda's tracks out of Shift-click and ⌘A, but not its cortina", () => {
    const secondFolded = (tanda: number) => tanda === 1;
    const anchor = id(track(2, 0));
    const { selection } = clickRow(view, track(2, 0), anchor, track(0, 1), "range", secondFolded);
    expect(selection).toEqual({ kind: "rows", rows: [track(0, 1), slot(0), track(2, 0)] });
    expect(allRows(view, (tanda) => tanda === 0)).toEqual({
      kind: "rows",
      rows: [slot(0), track(1, 0), track(2, 0)],
    });
  });

  it("leave a selection when their tanda folds", () => {
    const rows: Selection = { kind: "rows", rows: [track(0, 0), slot(0), track(1, 0)] };
    expect(withoutFolded(rows, (tanda) => tanda === 0)).toEqual({
      kind: "rows",
      rows: [slot(0), track(1, 0)],
    });
    expect(withoutFolded(track(0, 1), (tanda) => tanda === 0)).toBeNull();
    // Nothing of it folded, or a tanda selected (its header still shows): unchanged.
    expect(withoutFolded(rows, (tanda) => tanda === 2)).toBe(rows);
    const tanda: Selection = { kind: "tanda", index: 0 };
    expect(withoutFolded(tanda, () => true)).toBe(tanda);
  });

  it("gives Rust the selected rows' ids", () => {
    const rows: Selection = { kind: "rows", rows: [track(0, 0), slot(0)] };
    expect(selectedIds(view, rows)).toEqual([id(track(0, 0)), id(slot(0))]);
    expect(selectedIds(view, { kind: "tanda", index: 0 })).toEqual([]);
  });
});
