import { describe, expect, it } from "vitest";
import { makeTanda, makeTrackView, makeView } from "../test/milonga";
import {
  indexAfterMove,
  playStart,
  selectedFile,
  selectionAfter,
  type Selection,
} from "./selection";

const track = (tanda: number, index: number): Selection => ({
  kind: "track",
  at: { tanda, index },
});
const tanda = (index: number): Selection => ({ kind: "tanda", index });

describe("indexAfterMove", () => {
  it("follows the moved item and shifts the ones in between", () => {
    // [a b c d], move a (0) to 2 → [b c a d]
    expect([0, 1, 2, 3].map((i) => indexAfterMove(i, 0, 2))).toEqual([2, 0, 1, 3]);
    // [a b c d], move d (3) to 1 → [a d b c]
    expect([0, 1, 2, 3].map((i) => indexAfterMove(i, 3, 1))).toEqual([0, 2, 3, 1]);
  });
});

describe("cortina slots", () => {
  it("stay put through moves and edits, and empty slots stay selected", () => {
    const cortina = { kind: "cortina", slot: 1 } as const;
    expect(selectionAfter({ kind: "moveTanda", from: 0, to: 2 }, cortina, 2)).toEqual(cortina);
    expect(selectionAfter({ kind: "clearCortina", slot: 1 }, cortina, 2)).toEqual(cortina);
  });

  it("follow the merge when a tanda is removed", () => {
    // Tandas T0 C0 T1 C1 T2 C2 T3: three slots.
    const after = (slot: number, index: number) =>
      selectionAfter({ kind: "removeTanda", index }, { kind: "cortina", slot }, 3);
    expect(after(0, 0)).toBeNull(); // the first tanda takes the slot after it
    expect(after(1, 0)).toEqual({ kind: "cortina", slot: 0 });
    expect(after(2, 3)).toBeNull(); // the last tanda takes the slot before it
    expect(after(0, 3)).toEqual({ kind: "cortina", slot: 0 });
    expect(after(1, 1)).toEqual({ kind: "cortina", slot: 0 }); // merged into the earlier slot
    expect(after(0, 1)).toEqual({ kind: "cortina", slot: 0 });
    expect(after(2, 1)).toEqual({ kind: "cortina", slot: 1 });
  });
});

describe("selectionAfter", () => {
  it("follows a moved track, within and across tandas", () => {
    const within = {
      kind: "moveTrack",
      from: { tanda: 0, index: 0 },
      to: { tanda: 0, index: 2 },
    } as const;
    expect(selectionAfter(within, track(0, 0))).toEqual(track(0, 2));
    expect(selectionAfter(within, track(0, 1))).toEqual(track(0, 0));
    expect(selectionAfter(within, track(0, 3))).toEqual(track(0, 3));

    const across = {
      kind: "moveTrack",
      from: { tanda: 0, index: 1 },
      to: { tanda: 1, index: 0 },
    } as const;
    expect(selectionAfter(across, track(0, 2)), "closes the gap").toEqual(track(0, 1));
    expect(selectionAfter(across, track(1, 0)), "makes room").toEqual(track(1, 1));
    expect(selectionAfter(across, tanda(1))).toEqual(tanda(1));
  });

  it("follows a track moved to a new tanda, after the last one", () => {
    const move = { kind: "moveTrackToNewTanda", from: { tanda: 0, index: 1 } } as const;
    // Two slots before the edit: three tandas, so the new one is tanda 3.
    expect(selectionAfter(move, track(0, 1), 2)).toEqual(track(3, 0));
    expect(selectionAfter(move, track(0, 2), 2), "closes the gap").toEqual(track(0, 1));
    expect(selectionAfter(move, track(0, 0), 2)).toEqual(track(0, 0));
    expect(selectionAfter(move, track(1, 2), 2)).toEqual(track(1, 2));
    expect(selectionAfter(move, tanda(0), 2)).toEqual(tanda(0));
  });

  it("follows tandas when they move", () => {
    const move = { kind: "moveTanda", from: 0, to: 2 } as const;
    expect(selectionAfter(move, tanda(0))).toEqual(tanda(2));
    expect(selectionAfter(move, track(1, 3))).toEqual(track(0, 3));
  });

  it("clears the selection when the selected item is removed", () => {
    expect(
      selectionAfter({ kind: "removeTrack", at: { tanda: 1, index: 2 } }, track(1, 2)),
    ).toBeNull();
    expect(selectionAfter({ kind: "removeTanda", index: 1 }, tanda(1))).toBeNull();
    expect(selectionAfter({ kind: "removeTanda", index: 1 }, track(1, 0))).toBeNull();
  });

  it("shifts the selection past a removed item", () => {
    expect(
      selectionAfter({ kind: "removeTrack", at: { tanda: 1, index: 0 } }, track(1, 2)),
    ).toEqual(track(1, 1));
    expect(
      selectionAfter({ kind: "removeTrack", at: { tanda: 0, index: 0 } }, track(1, 2)),
    ).toEqual(track(1, 2));
    expect(selectionAfter({ kind: "removeTanda", index: 0 }, tanda(2))).toEqual(tanda(1));
  });

  it("leaves the selection alone for edits that don't move anything", () => {
    expect(selectionAfter({ kind: "clearCortina", slot: 0 }, track(0, 0))).toEqual(track(0, 0));
    expect(selectionAfter({ kind: "moveTanda", from: 0, to: 1 }, null)).toBeNull();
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
