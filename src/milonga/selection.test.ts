import { describe, expect, it } from "vitest";
import { indexAfterMove, selectionAfter, type Selection } from "./selection";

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
