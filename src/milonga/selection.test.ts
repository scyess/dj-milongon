import { describe, expect, it } from "vitest";
import type { TrackView } from "../ipc/bindings/TrackView";
import { makeTanda, makeTrackView, makeView, nextId } from "../test/milonga";
import {
  describeRows,
  playStart,
  selectedFile,
  selectionAfter,
  sideTabs,
  type Selection,
} from "./selection";

const track = (tanda: number, index: number): Selection => ({
  kind: "track",
  at: { tanda, index },
});
const tanda = (index: number): Selection => ({ kind: "tanda", index });

describe("selectionAfter", () => {
  // The views Rust sends before and after an edit: the same items (the same
  // ids), wherever Rust's rules put them. The page has no rules of its own.
  const [a, b, c] = ["A", "B", "C"].map((title) => makeTrackView({ title }));
  const tandaOf = (...tracks: TrackView[]) => ({ ...makeTanda([]), tracks });
  const [first, second] = [tandaOf(a, b), tandaOf(c)];
  const cortina = makeTrackView({ title: "Rock around" });
  const before = makeView({ tandas: [first, second], cortinas: [cortina] });

  it("follows a track wherever Rust moved it", () => {
    const after = makeView({
      tandas: [tandaOf(a), tandaOf(b, c)].map((t, i) => ({ ...t, id: [first, second][i].id })),
      cortinas: [cortina],
    });
    expect(selectionAfter(before, after, track(0, 1))).toEqual(track(1, 0));
    expect(selectionAfter(before, after, track(1, 0))).toEqual(track(1, 1));
    expect(selectionAfter(before, after, track(0, 0))).toEqual(track(0, 0));
  });

  it("follows a track into a cortina slot, and a cortina into a tanda", () => {
    // B dragged into the slot: the slot takes B's id.
    const intoSlot = makeView({
      tandas: [{ ...tandaOf(a), id: first.id }, second],
      cortinas: [b],
      cortinaIds: [b.id],
    });
    expect(selectionAfter(before, intoSlot, track(0, 1))).toEqual({ kind: "cortina", slot: 0 });
    // The cortina dragged into the second tanda: its id goes with it.
    const intoTanda = makeView({
      tandas: [first, { ...tandaOf(cortina, c), id: second.id }],
      cortinas: [null],
      cortinaIds: [nextId()],
    });
    expect(selectionAfter(before, intoTanda, { kind: "cortina", slot: 0 })).toEqual(track(1, 0));
  });

  it("follows a tanda, and a cortina slot, wherever Rust moved them", () => {
    const slot = before.cortinaIds[0];
    const after = makeView({
      tandas: [makeTanda(["New"]), second, first],
      cortinas: [null, cortina],
      cortinaIds: [nextId(), slot],
    });
    expect(selectionAfter(before, after, tanda(0))).toEqual(tanda(2));
    expect(selectionAfter(before, after, tanda(1))).toEqual(tanda(1));
    expect(selectionAfter(before, after, { kind: "cortina", slot: 0 })).toEqual({
      kind: "cortina",
      slot: 1,
    });
  });

  it("clears the selection when Rust removed the item", () => {
    const after = makeView({ tandas: [tandaOf(a)] });
    expect(selectionAfter(before, after, track(0, 1))).toBeNull();
    expect(selectionAfter(before, after, track(1, 0))).toBeNull();
    expect(selectionAfter(before, after, tanda(1))).toBeNull();
    expect(selectionAfter(before, after, { kind: "cortina", slot: 0 })).toBeNull();
  });

  it("keeps nothing it can't find before, and nothing selected stays so", () => {
    expect(selectionAfter(before, before, track(5, 0))).toBeNull();
    expect(selectionAfter(before, before, { kind: "cortina", slot: 3 })).toBeNull();
    expect(selectionAfter(null, before, tanda(0))).toBeNull();
    expect(selectionAfter(before, before, null)).toBeNull();
    expect(selectionAfter(before, before, tanda(1))).toEqual(tanda(1));
  });
});

describe("several rows", () => {
  it("follow their items through a change, those gone left out", () => {
    const before = makeView({ tandas: [makeTanda(["A", "B"]), makeTanda(["C"])] });
    const [a, b] = before.tandas[0].tracks;
    // B removed, A moved into tanda 2.
    const after = makeView({
      tandas: [makeTanda([]), { ...before.tandas[1], tracks: [before.tandas[1].tracks[0], a] }],
    });
    const rows: Selection = {
      kind: "rows",
      rows: [
        { kind: "track", at: { tanda: 0, index: 0 } },
        { kind: "track", at: { tanda: 0, index: 1 } },
        { kind: "track", at: { tanda: 1, index: 0 } },
      ],
    };
    // In play order as they are now.
    expect(selectionAfter(before, after, rows)).toEqual({
      kind: "rows",
      rows: [
        { kind: "track", at: { tanda: 1, index: 0 } },
        { kind: "track", at: { tanda: 1, index: 1 } },
      ],
    });
    expect(b.id).not.toBe(a.id);
    // Down to one: a single selection.
    const two: Selection = { kind: "rows", rows: rows.rows.slice(0, 2) };
    expect(selectionAfter(before, after, two)).toEqual({
      kind: "track",
      at: { tanda: 1, index: 1 },
    });
  });

  it("leave out a cortina slot that was emptied", () => {
    const cortina = makeTrackView({ title: "K" });
    const before = makeView({ tandas: [makeTanda(["A"]), makeTanda(["B"])], cortinas: [cortina] });
    const after = { ...before, cortinas: [null] };
    const rows: Selection = {
      kind: "rows",
      rows: [
        { kind: "track", at: { tanda: 0, index: 0 } },
        { kind: "cortina", slot: 0 },
        { kind: "track", at: { tanda: 1, index: 0 } },
      ],
    };
    expect(selectionAfter(before, after, rows)).toEqual({
      kind: "rows",
      rows: [rows.rows[0], rows.rows[2]],
    });
    // One empty slot selected alone stays so.
    const slot: Selection = { kind: "cortina", slot: 0 };
    expect(selectionAfter(before, after, slot)).toEqual(slot);
  });

  it("are named by count, in their own tab, and play from the first track", () => {
    const view = makeView({ tandas: [makeTanda(["A", "B"]), makeTanda(["C"])] });
    const rows: Selection = {
      kind: "rows",
      rows: [
        { kind: "cortina", slot: 0 },
        { kind: "track", at: { tanda: 1, index: 0 } },
        { kind: "track", at: { tanda: 0, index: 1 } },
      ],
    };
    expect(describeRows(rows.rows)).toBe("2 tracks, 1 cortina");
    expect(describeRows(rows.rows.slice(0, 1))).toBe("1 cortina");
    expect(sideTabs(view, rows).map((tab) => tab.label)).toEqual([
      "Milonga",
      "2 tracks, 1 cortina",
    ]);
    expect(playStart(rows)).toEqual({ kind: "track", tanda: 1, index: 0 });
    expect(selectedFile(view, rows)).toBeNull();
  });
});

describe("playStart", () => {
  it("starts from the selected track, the selected tanda's first track, or the top", () => {
    expect(playStart(track(1, 2))).toEqual({ kind: "track", tanda: 1, index: 2 });
    expect(playStart(tanda(3))).toEqual({ kind: "track", tanda: 3, index: 0 });
    expect(playStart({ kind: "cortina", slot: 1 })).toEqual({ kind: "track", tanda: 0, index: 0 });
    expect(playStart(null)).toEqual({ kind: "track", tanda: 0, index: 0 });
  });
});

describe("selectedFile", () => {
  it("is the selected track or cortina, or a tanda's first track", () => {
    const cortina = makeTrackView({ title: "Rock around" });
    const view = makeView({ tandas: [makeTanda(["A", "B"]), makeTanda([])], cortinas: [cortina] });
    expect(selectedFile(view, track(0, 1))?.tags.title).toBe("B");
    expect(selectedFile(view, tanda(0))?.tags.title).toBe("A");
    expect(selectedFile(view, { kind: "cortina", slot: 0 })).toBe(cortina);
  });

  it("is null without one", () => {
    const view = makeView({ tandas: [makeTanda([])], cortinas: [null] });
    expect(selectedFile(view, null)).toBeNull();
    expect(selectedFile(null, track(0, 0))).toBeNull();
    expect(selectedFile(view, tanda(0))).toBeNull();
    expect(selectedFile(view, track(3, 0))).toBeNull();
    expect(selectedFile(view, { kind: "cortina", slot: 0 })).toBeNull();
  });
});

describe("sideTabs", () => {
  const view = makeView({
    tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Uno"])],
    cortinas: [makeTrackView({ title: "Fly me to the moon" })],
  });
  const tabs = (selection: Selection) => sideTabs(view, selection).map((t) => [t.key, t.label]);

  it("is the milonga's tab, then the selection's own, in order", () => {
    expect(tabs(null)).toEqual([["milonga", "Milonga"]]);
    expect(tabs(tanda(1))).toEqual([
      ["milonga", "Milonga"],
      ["tanda", "Tanda 2"],
    ]);
    expect(tabs(track(0, 1))).toEqual([
      ["milonga", "Milonga"],
      ["tanda", "Tanda 1"],
      ["item", "La yumba"],
    ]);
    expect(tabs({ kind: "cortina", slot: 0 })).toEqual([
      ["milonga", "Milonga"],
      ["item", "Fly me to the moon"],
    ]);
  });

  it("names an empty cortina slot by its number", () => {
    const empty = makeView({ tandas: view.tandas, cortinas: [null] });
    expect(sideTabs(empty, { kind: "cortina", slot: 0 }).map((t) => t.label)).toEqual([
      "Milonga",
      "Cortina 1",
    ]);
  });

  it("is the milonga's alone for a selection no longer in the milonga, or no milonga", () => {
    expect(tabs(track(5, 0))).toEqual([["milonga", "Milonga"]]);
    expect(tabs({ kind: "cortina", slot: 3 })).toEqual([["milonga", "Milonga"]]);
    expect(sideTabs(null, tanda(0)).map((t) => t.key)).toEqual(["milonga"]);
  });
});
