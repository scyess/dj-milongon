import type { ClientRect, CollisionDetection } from "@dnd-kit/core";
import { describe, expect, it } from "vitest";
import { makeTanda, makeView } from "../test/milonga";
import {
  collision,
  finishMove,
  layoutOf,
  moveAcross,
  parseId,
  NEW_TANDA_ID,
  tandaMoveEdit,
  trackDrop,
  trackMoveEdit,
  tracksId,
} from "./dnd";

const view = makeView({ tandas: [makeTanda(["a", "b", "c"]), makeTanda(["x"]), makeTanda([])] });

describe("ids", () => {
  it("parse back to what they name", () => {
    expect(parseId("track:1:2")).toEqual({ kind: "track", tanda: 1, index: 2 });
    expect(parseId("tracks:3")).toEqual({ kind: "tracks", tanda: 3 });
    expect(parseId("tanda:0")).toEqual({ kind: "tanda", index: 0 });
    expect(parseId(NEW_TANDA_ID)).toEqual({ kind: "newTanda" });
    expect(parseId(null)).toBeNull();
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

describe("trackDrop", () => {
  it("shows the track where it landed and sends the move", () => {
    const drop = trackDrop(layoutOf(view), "track:0:0", "track:0:2");
    expect(drop.layout[0]).toEqual(["track:0:1", "track:0:2", "track:0:0"]);
    expect(drop.edit).toEqual({
      kind: "moveTrack",
      from: { tanda: 0, index: 0 },
      to: { tanda: 0, index: 2 },
    });
    expect(trackDrop(layoutOf(view), "track:0:0", "track:0:0").edit).toBeNull();
    expect(trackDrop(layoutOf(view), "tanda:0", "track:0:0").edit).toBeNull();
  });

  it("starts a new tanda when dropped on the new-tanda zone, even after crossing tandas", () => {
    const crossed = moveAcross(layoutOf(view), "track:0:1", "track:1:0");
    const drop = trackDrop(crossed, "track:0:1", NEW_TANDA_ID);
    expect(drop.layout).toEqual([["track:0:0", "track:0:2"], ["track:1:0"], []]);
    expect(drop.edit).toEqual({ kind: "moveTrackToNewTanda", from: { tanda: 0, index: 1 } });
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
    expect(tandaMoveEdit("tanda:1", NEW_TANDA_ID)).toBeNull();
  });
});

describe("collision", () => {
  const rect = (top: number, height = 20): ClientRect => ({
    top,
    bottom: top + height,
    left: 0,
    right: 200,
    width: 200,
    height,
  });
  // Tanda 1 with one track at the top, then the new-tanda zone below it.
  const rects = new Map<string, ClientRect>([
    ["tanda:0", rect(0, 60)],
    ["tracks:0", rect(30, 30)],
    ["track:0:0", rect(30)],
    ["newTanda", rect(100, 100)],
  ]);
  const collide = (active: string, pointerY: number) =>
    collision({
      active: { id: active },
      collisionRect: rect(pointerY - 10),
      droppableRects: rects,
      droppableContainers: [...rects.keys()].map((id) => ({ id })),
      pointerCoordinates: { x: 50, y: pointerY },
    } as unknown as Parameters<CollisionDetection>[0]).map((c) => c.id);

  it("drops a track in the new-tanda zone only while the pointer is in it", () => {
    expect(collide("track:0:0", 150)).toEqual(["newTanda"]);
    expect(collide("track:0:0", 40)[0]).toMatch(/^track/);
    expect(collide("track:0:0", 40)).not.toContain("newTanda");
  });

  it("drops a tanda only among tandas", () => {
    expect(collide("tanda:0", 150)).toEqual(["tanda:0"]);
  });
});
