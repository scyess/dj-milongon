import { describe, expect, it } from "vitest";
import { makeTanda, makeView } from "../test/milonga";
import {
  finishMove,
  layoutOf,
  moveAcross,
  parseId,
  tandaMoveEdit,
  trackMoveEdit,
  tracksId,
} from "./dnd";

const view = makeView({ tandas: [makeTanda(["a", "b", "c"]), makeTanda(["x"]), makeTanda([])] });

describe("ids", () => {
  it("parse back to what they name", () => {
    expect(parseId("track:1:2")).toEqual({ kind: "track", tanda: 1, index: 2 });
    expect(parseId("tracks:3")).toEqual({ kind: "tracks", tanda: 3 });
    expect(parseId("tanda:0")).toEqual({ kind: "tanda", index: 0 });
    expect(parseId("cortina:0")).toBeNull();
    expect(parseId("track:x:1")).toBeNull();
  });
});

describe("track drags", () => {
  it("starts from the view's layout", () => {
    expect(layoutOf(view)).toEqual([["track:0:0", "track:0:1", "track:0:2"], ["track:1:0"], []]);
  });

  it("reorders within a tanda on drop", () => {
    const layout = finishMove(layoutOf(view), "track:0:0", "track:0:2");
    expect(layout[0]).toEqual(["track:0:1", "track:0:2", "track:0:0"]);
    expect(trackMoveEdit(layout, "track:0:0")).toEqual({
      kind: "moveTrack",
      from: { tanda: 0, index: 0 },
      to: { tanda: 0, index: 2 },
    });
  });

  it("moves into another tanda while dragging, before the track it's over", () => {
    const layout = moveAcross(layoutOf(view), "track:0:1", "track:1:0");
    expect(layout).toEqual([["track:0:0", "track:0:2"], ["track:0:1", "track:1:0"], []]);
    expect(trackMoveEdit(finishMove(layout, "track:0:1", "track:0:1"), "track:0:1")).toEqual({
      kind: "moveTrack",
      from: { tanda: 0, index: 1 },
      to: { tanda: 1, index: 0 },
    });
  });

  it("can drop into an empty tanda", () => {
    const layout = moveAcross(layoutOf(view), "track:1:0", tracksId(2));
    expect(layout[2]).toEqual(["track:1:0"]);
    expect(trackMoveEdit(layout, "track:1:0")).toEqual({
      kind: "moveTrack",
      from: { tanda: 1, index: 0 },
      to: { tanda: 2, index: 0 },
    });
  });

  it("produces no edit when the track ends where it started", () => {
    expect(
      trackMoveEdit(finishMove(layoutOf(view), "track:0:1", "track:0:1"), "track:0:1"),
    ).toBeNull();
    expect(trackMoveEdit(finishMove(layoutOf(view), "track:0:1", null), "track:0:1")).toBeNull();
  });
});

describe("tanda drags", () => {
  it("moves to the position of the tanda it's dropped on", () => {
    expect(tandaMoveEdit("tanda:0", "tanda:2")).toEqual({ kind: "moveTanda", from: 0, to: 2 });
    expect(tandaMoveEdit("tanda:2", "tracks:0")).toEqual({ kind: "moveTanda", from: 2, to: 0 });
  });

  it("produces no edit for a drop in place or nowhere", () => {
    expect(tandaMoveEdit("tanda:1", "tanda:1")).toBeNull();
    expect(tandaMoveEdit("tanda:1", null)).toBeNull();
  });
});
