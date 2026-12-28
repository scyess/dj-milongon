import type { ClientRect, CollisionDetection, Modifier } from "@dnd-kit/core";
import { describe, expect, it } from "vitest";
import { makeTanda, makeView } from "../test/milonga";
import {
  columnsSideways,
  collisionFor,
  draggedRow,
  rowsDrop,
  isBelow,
  keyboardCoordinates,
  sameHeaderRow,
  cortinaDrop,
  insertionAt,
  finishMove,
  layoutOf,
  moveAcross,
  parseId,
  NEW_TANDA_ID,
  onLibrary,
  tandaMoveEdit,
  trackDrop,
  trackMoveEdit,
  tracksId,
  gapId,
  slotId,
} from "./dnd";

const view = makeView({ tandas: [makeTanda(["a", "b", "c"]), makeTanda(["x"]), makeTanda([])] });

describe("ids", () => {
  it("parse back to what they name", () => {
    expect(parseId("track:1:2")).toEqual({ kind: "track", tanda: 1, index: 2 });
    expect(parseId("tracks:3")).toEqual({ kind: "tracks", tanda: 3 });
    expect(parseId("tanda:0")).toEqual({ kind: "tanda", index: 0 });
    expect(parseId(NEW_TANDA_ID)).toEqual({ kind: "newTanda" });
    expect(parseId(null)).toBeNull();
    expect(parseId("cortina:0")).toEqual({ kind: "cortina", slot: 0 });
    expect(parseId("slot:2")).toEqual({ kind: "slot", slot: 2 });
    expect(parseId(gapId(1))).toEqual({ kind: "gap", tanda: 1 });
    expect(parseId("lane:0")).toBeNull();
    expect(parseId("column:2:time")).toEqual({ kind: "column", tanda: 2, column: "time" });
    expect(parseId("column:2:mood")).toBeNull();
    expect(parseId("column:2:toString")).toBeNull();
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

  it("leaves the layout as it is over a slot, a gap or the new-tanda zone", () => {
    // Taking the track out there would lose it for the rest of the drag.
    const layout = layoutOf(view);
    for (const over of [slotId(0), gapId(1), NEW_TANDA_ID, tracksId(9)]) {
      expect(moveAcross(layout, "track:0:0", over)).toBe(layout);
    }
  });

  it("starts a new tanda when dropped on the new-tanda zone, even after crossing tandas", () => {
    const crossed = moveAcross(layoutOf(view), "track:0:1", "track:1:0");
    const drop = trackDrop(crossed, "track:0:1", NEW_TANDA_ID);
    expect(drop.layout).toEqual([["track:0:0", "track:0:2"], ["track:1:0"], []]);
    expect(drop.edit).toEqual({ kind: "moveTrackToNewTanda", from: { tanda: 0, index: 1 } });
  });

  it("starts a new tanda above another when dropped in the gap above it", () => {
    const drop = trackDrop(layoutOf(view), "track:1:0", gapId(0));
    expect(drop.layout).toEqual([["track:0:0", "track:0:1", "track:0:2"], [], []]);
    expect(drop.edit).toEqual({
      kind: "moveTrackToNewTanda",
      from: { tanda: 1, index: 0 },
      at: 0,
    });
  });
});

describe("between tandas and cortina slots", () => {
  it("moves a track into a cortina slot, gone from its tanda meanwhile", () => {
    // Even after crossing into another tanda while dragging.
    const crossed = moveAcross(layoutOf(view), "track:0:1", "track:1:0");
    expect(trackDrop(crossed, "track:0:1", "slot:1")).toEqual({
      layout: [["track:0:0", "track:0:2"], ["track:1:0"], []],
      edit: { kind: "moveTrackToCortina", from: { tanda: 0, index: 1 }, slot: 1 },
    });
  });

  it("puts a cortina before or after the track it's over, or at the end of a tanda", () => {
    const layout = layoutOf(view);
    expect(insertionAt(layout, "track:0:1", false)).toEqual({ tanda: 0, index: 1 });
    expect(insertionAt(layout, "track:0:1", true)).toEqual({ tanda: 0, index: 2 });
    expect(insertionAt(layout, "tracks:2", false)).toEqual({ tanda: 2, index: 0 });
    expect(insertionAt(layout, "tracks:0", true)).toEqual({ tanda: 0, index: 3 });
    expect(insertionAt(layout, "slot:0", true)).toBeNull();
    expect(insertionAt(layout, null, true)).toBeNull();
  });

  it("moves a cortina into a tanda where it's dropped, or nowhere", () => {
    expect(cortinaDrop("cortina:1", { tanda: 0, index: 2 })).toEqual({
      kind: "moveCortinaToTrack",
      slot: 1,
      to: { tanda: 0, index: 2 },
    });
    expect(cortinaDrop("cortina:1", null)).toBeNull();
    expect(cortinaDrop("track:0:0", { tanda: 0, index: 2 })).toBeNull();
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
    ["slot:0", rect(70)],
    ["gap:1", rect(92, 8)],
    ["newTanda", rect(100, 100)],
  ]);
  const collide = (active: string, pointerY: number, several = false) =>
    collisionFor(several)({
      active: { id: active },
      collisionRect: rect(pointerY - 10),
      droppableRects: rects,
      droppableContainers: [...rects.keys()].map((id) => ({ id })),
      pointerCoordinates: { x: 50, y: pointerY },
    } as unknown as Parameters<CollisionDetection>[0]).map((c) => c.id);

  it("leaves a tanda dragged over the library to it", () => {
    // The library, beside the milonga on its right here.
    const overLibrary = (x: number) => x >= 300;
    const at = (x: number, y: number | null = 50, active = "tanda:1") =>
      collisionFor(
        false,
        overLibrary,
      )({
        active: { id: active },
        collisionRect: rect(40),
        droppableRects: rects,
        droppableContainers: [...rects.keys()].map((id) => ({ id })),
        pointerCoordinates: y === null ? null : { x, y },
      } as unknown as Parameters<CollisionDetection>[0]);
    expect(onLibrary(at(350))).toBe(true);
    // None of the milonga's: its tandas go back meanwhile.
    expect(at(350).map((c) => c.id)).not.toContain("tanda:0");
    expect(onLibrary(at(150))).toBe(false);
    expect(at(150).map((c) => c.id)).toEqual(["tanda:0"]);
    // Moved with the keyboard, there's no pointer: among the tandas.
    expect(onLibrary(at(350, null))).toBe(false);
    // A track is never dropped into the library.
    expect(onLibrary(at(350, 50, "track:0:0"))).toBe(false);
    expect(onLibrary(null)).toBe(false);
  });

  it("drops a track in the new-tanda zone only while the pointer is in it", () => {
    expect(collide("track:0:0", 150)).toEqual(["newTanda"]);
    expect(collide("track:0:0", 40)[0]).toMatch(/^track/);
    expect(collide("track:0:0", 40)).not.toContain("newTanda");
  });

  it("moves several rows with the keyboard among the tracks (there's no pointer)", () => {
    const hit = collisionFor(true)({
      active: { id: "track:0:0" },
      collisionRect: rect(30),
      droppableRects: rects,
      droppableContainers: [...rects.keys()].map((id) => ({ id })),
      pointerCoordinates: null,
    } as unknown as Parameters<CollisionDetection>[0]).map((c) => c.id);
    expect(hit[0]).toMatch(/^track/);
  });

  it("drops several rows in a tanda the pointer is in, or a new tanda, never a slot", () => {
    expect(collide("track:0:0", 95, true)).toEqual(["gap:1"]);
    expect(collide("track:0:0", 150, true)).toEqual(["newTanda"]);
    expect(collide("cortina:0", 40, true)[0]).toMatch(/^track/);
    expect(collide("track:0:0", 75, true), "a slot: nowhere").toEqual([]);
  });

  it("drops a track in the gap above a tanda only while the pointer is in it", () => {
    expect(collide("track:0:0", 95)).toEqual(["gap:1"]);
    expect(collide("track:0:0", 40)).not.toContain("gap:1");
    expect(collide("tanda:0", 95)).not.toContain("gap:1");
  });

  it("drops a track in a cortina slot only while the pointer is in it", () => {
    expect(collide("track:0:0", 75)).toEqual(["slot:0"]);
    expect(collide("track:0:0", 40)).not.toContain("slot:0");
  });

  it("drops a cortina only among tracks, while the pointer is in a tanda", () => {
    expect(collide("cortina:0", 40)[0]).toMatch(/^track/);
    // Its own slot (a slip of the mouse) or the new-tanda zone: nowhere.
    expect(collide("cortina:0", 75)).toEqual([]);
    expect(collide("cortina:0", 150)).toEqual([]);
  });

  it("moves a column header only among its own tanda's headers", () => {
    const headers = new Map<string, ClientRect>([
      ["column:0:title", rect(10, 20)],
      ["column:0:time", { ...rect(10, 20), left: 300, right: 400 }],
      ["column:1:title", rect(40, 20)],
      ["track:0:0", rect(30)],
    ]);
    const hit = collisionFor(false)({
      active: { id: "column:0:time" },
      collisionRect: rect(35, 20),
      droppableRects: headers,
      droppableContainers: [...headers.keys()].map((id) => ({ id })),
      pointerCoordinates: null,
    } as unknown as Parameters<CollisionDetection>[0]).map((c) => c.id);
    expect(hit[0]).toBe("column:0:title");
    expect(hit).not.toContain("column:1:title");
    expect(hit).not.toContain("track:0:0");
    expect(sameHeaderRow("column:0:time", "column:0:year")).toBe(true);
    expect(sameHeaderRow("column:0:time", "column:1:year")).toBe(false);
    expect(sameHeaderRow("track:0:0", "column:0:year")).toBe(false);
  });

  it("ignores ↑ and ↓ while a column header is picked up from the keyboard", () => {
    const event = new KeyboardEvent("keydown", { code: "ArrowDown", cancelable: true });
    const moved = keyboardCoordinates(event, {
      active: "column:0:time",
      currentCoordinates: { x: 0, y: 0 },
      context: { active: { id: "column:0:time" } },
    } as unknown as Parameters<typeof keyboardCoordinates>[1]);
    expect(moved).toBeUndefined();
    expect(event.defaultPrevented).toBe(true);
  });

  it("drops a tanda only among tandas", () => {
    expect(collide("tanda:0", 150)).toEqual(["tanda:0"]);
  });
});

describe("isBelow", () => {
  it("compares the middles, and is false without rectangles", () => {
    expect(isBelow({ top: 15, height: 20 }, { top: 0, height: 20 })).toBe(true);
    expect(isBelow({ top: -5, height: 20 }, { top: 0, height: 20 })).toBe(false);
    expect(isBelow(null, { top: 0, height: 20 })).toBe(false);
  });
});

describe("several rows dropped", () => {
  it("go into a tanda at the line, or a new tanda in a gap or below the last", () => {
    expect(rowsDrop([4, 7], "track:1:0", { tanda: 1, index: 1 })).toEqual({
      kind: "moveItems",
      ids: [4, 7],
      to: { kind: "tanda", tanda: 1, index: 1 },
    });
    expect(rowsDrop([4], gapId(2), null)).toEqual({
      kind: "moveItems",
      ids: [4],
      to: { kind: "newTanda", at: 2 },
    });
    expect(rowsDrop([4], NEW_TANDA_ID, null)).toEqual({
      kind: "moveItems",
      ids: [4],
      to: { kind: "newTanda" },
    });
    expect(rowsDrop([4], slotId(0), null)).toBeNull();
    expect(rowsDrop([], NEW_TANDA_ID, null)).toBeNull();
  });

  it("are dragged by a track or a cortina", () => {
    expect(draggedRow("track:1:2")).toEqual({ kind: "track", at: { tanda: 1, index: 2 } });
    expect(draggedRow("cortina:0")).toEqual({ kind: "cortina", slot: 0 });
    expect(draggedRow("tanda:0")).toBeNull();
  });
});

describe("dragging in the milonga", () => {
  const moved = (id: string) =>
    columnsSideways({
      active: { id },
      transform: { x: 30, y: 50, scaleX: 1, scaleY: 1 },
    } as unknown as Parameters<Modifier>[0]);

  it("keeps a column header in its row, and lets tandas and tracks move freely", () => {
    expect(moved("column:0:orchestra")).toMatchObject({ x: 30, y: 0 });
    expect(moved("track:1:2")).toMatchObject({ x: 30, y: 50 });
    expect(moved("tanda:0")).toMatchObject({ x: 30, y: 50 });
    const none = columnsSideways({
      active: null,
      transform: { x: 30, y: 50, scaleX: 1, scaleY: 1 },
    } as unknown as Parameters<Modifier>[0]);
    expect(none).toMatchObject({ x: 30, y: 50 });
  });
});
