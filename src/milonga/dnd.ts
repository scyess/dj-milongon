import { sortableKeyboardCoordinates } from "@dnd-kit/sortable";
import {
  closestCenter,
  type KeyboardCoordinateGetter,
  closestCorners,
  pointerWithin,
  type CollisionDetection,
  type Modifier,
} from "@dnd-kit/core";
import type { Edit } from "../ipc/bindings/Edit";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { Row } from "./selection";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { moveItem } from "../shared/arrays";
import { moveOnto } from "../shared/arrays";
import { sidewaysOnly } from "../shared/columnDrag";
import { isColumn } from "../shared/trackColumns";
import { overTandaDrop } from "../shared/tandaDrop";

/**
 * Drag and drop inside the milonga, as pure functions over string ids
 * (the library's place on the page asked of `overTandaDrop`, which the
 * tests replace).
 *
 * dnd-kit identifies draggables and drop zones by id:
 * - `track:T:I` a track, by its position in the view when the drag started;
 * - `tracks:T`  the track area of tanda T (so you can drop into an empty tanda);
 * - `tanda:T`   a tanda, dragged by its handle;
 * - `newTanda`  the zone below the last tanda: a track dropped there starts a new tanda;
 * - `gap:T`     the gap above tanda T: a track dropped there starts a new tanda there;
 * - `cortina:S` the cortina in slot S, dragged into a tanda;
 * - `slot:S`    cortina slot S, where a track can be dropped (replacing its cortina);
 * - `column:T:C` the header of column C in tanda T, dragged among that tanda's headers.
 *
 * During a track drag, a "layout" (the track ids of each tanda, in display
 * order) is updated as the track crosses into other tandas, so the UI can
 * preview the move. When the drag ends, the layout is turned into one Edit
 * for Rust, which owns the milonga and applies it.
 */

export type DragId =
  | { kind: "track"; tanda: number; index: number }
  | { kind: "tracks"; tanda: number }
  | { kind: "tanda"; index: number }
  | { kind: "newTanda" }
  | { kind: "gap"; tanda: number }
  | { kind: "cortina"; slot: number }
  | { kind: "slot"; slot: number }
  | { kind: "column"; tanda: number; column: TrackColumn };

export const trackId = (tanda: number, index: number) => `track:${tanda}:${index}`;
export const tracksId = (tanda: number) => `tracks:${tanda}`;
export const tandaId = (index: number) => `tanda:${index}`;
export const NEW_TANDA_ID = "newTanda";
export const gapId = (tanda: number) => `gap:${tanda}`;
export const cortinaId = (slot: number) => `cortina:${slot}`;
export const slotId = (slot: number) => `slot:${slot}`;
export const columnId = (tanda: number, column: TrackColumn) => `column:${tanda}:${column}`;

export function parseId(id: string | number | null): DragId | null {
  if (id === NEW_TANDA_ID) return { kind: "newTanda" };
  const [kind, a, b] = String(id).split(":");
  const n = Number(a);
  const m = Number(b);
  if (kind === "track" && Number.isInteger(n) && Number.isInteger(m))
    return { kind, tanda: n, index: m };
  if ((kind === "tracks" || kind === "gap") && Number.isInteger(n)) return { kind, tanda: n };
  if (kind === "tanda" && Number.isInteger(n)) return { kind, index: n };
  if ((kind === "cortina" || kind === "slot") && Number.isInteger(n)) return { kind, slot: n };
  if (kind === "column" && Number.isInteger(n) && isColumn(b)) return { kind, tanda: n, column: b };
  return null;
}

/**
 * A tanda's drag over the library beside the milonga: no drop zone of the
 * milonga's (its tandas go back to their places meanwhile), and a drop
 * there goes into the library (`onLibrary`).
 */
export const LIBRARY_DROP_ID = "library";

/** Whether a drag's `collisions` say it's over the library (a tanda's). */
export function onLibrary(collisions: { id: string | number }[] | null): boolean {
  return collisions?.[0]?.id === LIBRARY_DROP_ID;
}

/**
 * Only consider drop zones of the kind being dragged: tandas land among
 * tandas, unless the pointer is over the library (`onLibrary`); tracks among tracks and track areas, or in a cortina slot, the
 * new-tanda zone or a gap above a tanda when the pointer is in it (otherwise
 * the nearest track would always win); cortinas among tracks too, but only
 * while the pointer is in a tanda: let go anywhere else (its own slot, say,
 * after a slip of the mouse), a cortina stays where it is. Several rows
 * (`several`: the dragged row is one of several selected) go into a tanda
 * the pointer is in, or a new tanda; never a slot (it holds one).
 */
export const collisionFor =
  (
    several: boolean,
    /** Whether a point in the window is over the library (the page's: `overTandaDrop`). */
    overLibrary: (x: number, y: number) => boolean = overTandaDrop,
  ): CollisionDetection =>
  (args) => {
    const dragging = parseId(args.active.id)?.kind;
    const only = (...kinds: string[]) =>
      args.droppableContainers.filter((c) => kinds.includes(parseId(c.id)?.kind ?? ""));
    if (several) {
      // Several rows: into a new tanda (a gap, the zone below) while the
      // pointer is in it; else among a tanda's tracks while it's in one.
      // Moved with the keyboard there's no pointer: among the tracks.
      if (!args.pointerCoordinates) {
        return closestCorners({ ...args, droppableContainers: only("track", "tracks") });
      }
      const within = pointerWithin({ ...args, droppableContainers: only("newTanda", "gap") });
      if (within.length > 0) return within;
      const inTanda = pointerWithin({ ...args, droppableContainers: only("tanda") });
      if (inTanda.length === 0) return [];
      return closestCorners({ ...args, droppableContainers: only("track", "tracks") });
    }
    if (dragging === "tanda") {
      const pointer = args.pointerCoordinates;
      if (pointer && overLibrary(pointer.x, pointer.y)) return [{ id: LIBRARY_DROP_ID }];
      return closestCenter({ ...args, droppableContainers: only("tanda") });
    }
    if (dragging === "column") {
      // Among its own tanda's headers.
      const headers = args.droppableContainers.filter((c) => sameHeaderRow(args.active.id, c.id));
      return closestCenter({ ...args, droppableContainers: headers });
    }
    if (dragging === "track") {
      const within = pointerWithin({
        ...args,
        droppableContainers: only("slot", "newTanda", "gap"),
      });
      if (within.length > 0) return within;
    }
    if (dragging === "cortina") {
      const inTanda = pointerWithin({ ...args, droppableContainers: only("tanda") });
      if (inTanda.length === 0) return [];
    }
    return closestCorners({ ...args, droppableContainers: only("track", "tracks") });
  };

/** Track ids per tanda, in display order. */
export type Layout = string[][];

export function layoutOf(view: MilongaView): Layout {
  return view.tandas.map((tanda, t) => tanda.tracks.map((_, i) => trackId(t, i)));
}

/** `layout` without the track `id` (it went elsewhere: a slot, a new tanda). */
function without(layout: Layout, id: string): Layout {
  return layout.map((ids) => ids.filter((other) => other !== id));
}

/** Which tanda (in the layout) currently holds `id`, if any. */
function containerOf(layout: Layout, id: string): number | null {
  const parsed = parseId(id);
  // A tanda the layout doesn't have (the view changed meanwhile): none.
  if (parsed?.kind === "tracks") return parsed.tanda < layout.length ? parsed.tanda : null;
  const t = layout.findIndex((ids) => ids.includes(id));
  return t === -1 ? null : t;
}

/**
 * While dragging: if the track is over another tanda, move it there in the
 * layout (before the track it's over, or at the end of an empty area).
 * Moves within one tanda are left to dnd-kit's own animation until the drop.
 * Over anything else (a cortina slot, a gap above a tanda, the new-tanda
 * zone) the layout stays as it is: taking the track out of it would shift
 * the rows under the pointer, and lose the track for the rest of the drag.
 */
export function moveAcross(layout: Layout, activeId: string, overId: string): Layout {
  const from = containerOf(layout, activeId);
  const to = containerOf(layout, overId);
  if (from === null || to === null || from === to) return layout;

  const next = without(layout, activeId);
  const overIndex = next[to].indexOf(overId);
  next[to].splice(overIndex === -1 ? next[to].length : overIndex, 0, activeId);
  return next;
}

/** At the drop: apply the final move within the track's (current) tanda. */
export function finishMove(layout: Layout, activeId: string, overId: string | null): Layout {
  if (overId === null) return layout;
  const t = containerOf(layout, activeId);
  if (t === null || containerOf(layout, overId) !== t) return layout;
  const ids = layout[t];
  const from = ids.indexOf(activeId);
  const to = parseId(overId)?.kind === "tracks" ? ids.length - 1 : ids.indexOf(overId);
  if (from === to || to === -1) return layout;
  const next = [...layout];
  next[t] = [...moveItem(ids, from, to)];
  return next;
}

/** The edit that turns the original milonga into `layout`, or null if the track didn't move. */
export function trackMoveEdit(layout: Layout, activeId: string): Edit | null {
  const original = parseId(activeId);
  if (original?.kind !== "track") return null;
  const tanda = containerOf(layout, activeId);
  if (tanda === null) return null;
  const index = layout[tanda].indexOf(activeId);
  if (tanda === original.tanda && index === original.index) return null;
  return {
    kind: "moveTrack",
    from: { tanda: original.tanda, index: original.index },
    to: { tanda, index },
  };
}

/**
 * At the drop: the layout to show until Rust's new view arrives (so the list
 * doesn't jump back meanwhile), and the edit for Rust, or null if the track
 * didn't move.
 */
export function trackDrop(
  layout: Layout,
  activeId: string,
  overId: string | null,
): { layout: Layout; edit: Edit | null } {
  const original = parseId(activeId);
  if (original?.kind !== "track") return { layout, edit: null };
  const over = parseId(overId);
  if (over?.kind === "slot") {
    // It shows in the slot with Rust's view; until then it's just gone.
    return {
      layout: without(layout, activeId),
      edit: {
        kind: "moveTrackToCortina",
        from: { tanda: original.tanda, index: original.index },
        slot: over.slot,
      },
    };
  }
  if (over?.kind === "newTanda" || over?.kind === "gap") {
    // The new tanda appears with Rust's view; until then the track is just gone.
    return {
      layout: without(layout, activeId),
      edit: {
        kind: "moveTrackToNewTanda",
        from: { tanda: original.tanda, index: original.index },
        // In the gap above a tanda: there; otherwise at the end.
        ...(over.kind === "gap" && { at: over.tanda }),
      },
    };
  }
  const final = finishMove(layout, activeId, overId);
  return { layout: final, edit: trackMoveEdit(final, activeId) };
}

/**
 * The column order after a header (`activeId`) is dropped on another of
 * its tanda's headers (`overId`), or null if nothing moved.
 */
export function columnDrop(
  order: readonly TrackColumn[],
  activeId: string,
  overId: string | null,
): readonly TrackColumn[] | null {
  const from = parseId(activeId);
  const onto = parseId(overId);
  if (from?.kind !== "column" || onto?.kind !== "column") return null;
  return moveOnto(order, from.column, onto.column);
}

/** The edit for a tanda dropped over another tanda, or null. */
export function tandaMoveEdit(activeId: string, overId: string | null): Edit | null {
  const from = parseId(activeId);
  const over = overId === null ? null : parseId(overId);
  if (from?.kind !== "tanda" || over === null) return null;
  if (over.kind !== "tanda" && over.kind !== "track" && over.kind !== "tracks") return null;
  const to = over.kind === "tanda" ? over.index : over.tanda;
  return from.index === to ? null : { kind: "moveTanda", from: from.index, to };
}

/** Where a cortina, or several rows, dragged into a tanda would land. */
export type Insertion = { tanda: number; index: number };

/**
 * Where a cortina (or several rows) being dragged would land: before the track it's over, or
 * after it when it's over the track's lower half (`below`); at the end of a
 * tanda's track area. Null over anything else.
 */
export function insertionAt(
  layout: Layout,
  overId: string | null,
  below: boolean,
): Insertion | null {
  const over = parseId(overId);
  if (over?.kind === "tracks") return { tanda: over.tanda, index: layout[over.tanda]?.length ?? 0 };
  if (over?.kind !== "track" || overId === null) return null;
  const index = layout[over.tanda]?.indexOf(overId) ?? -1;
  if (index === -1) return null;
  return { tanda: over.tanda, index: below ? index + 1 : index };
}

/**
 * The edit for several rows (`ids`, Rust's) dropped: into a new tanda in the
 * gap above a tanda or the zone below the last, or at `insertion` in a
 * tanda (counted as the milonga is before the move). Null anywhere else.
 */
export function rowsDrop(
  ids: ItemId[],
  overId: string | null,
  insertion: Insertion | null,
): Edit | null {
  const over = parseId(overId);
  if (ids.length === 0) return null;
  if (over?.kind === "gap")
    return { kind: "moveItems", ids, to: { kind: "newTanda", at: over.tanda } };
  if (over?.kind === "newTanda") return { kind: "moveItems", ids, to: { kind: "newTanda" } };
  if (!insertion) return null;
  return { kind: "moveItems", ids, to: { kind: "tanda", ...insertion } };
}

/** The row a dragged item stands for: a track, or a cortina. */
export function draggedRow(id: string | number | null): Row | null {
  const dragged = parseId(id);
  if (dragged?.kind === "track") {
    return { kind: "track", at: { tanda: dragged.tanda, index: dragged.index } };
  }
  return dragged?.kind === "cortina" ? { kind: "cortina", slot: dragged.slot } : null;
}

/** The edit for a cortina dropped at `insertion`, or null. */
export function cortinaDrop(activeId: string, insertion: Insertion | null): Edit | null {
  const from = parseId(activeId);
  if (from?.kind !== "cortina" || insertion === null) return null;
  return { kind: "moveCortinaToTrack", slot: from.slot, to: insertion };
}

/** Whether the dragged item's middle is below the middle of what it's over. */
export function isBelow(
  dragged: { top: number; height: number } | null | undefined,
  over: { top: number; height: number } | null | undefined,
): boolean {
  if (!dragged || !over) return false;
  return dragged.top + dragged.height / 2 > over.top + over.height / 2;
}

/** Whether `id` is a column header in the same tanda as the header `activeId`. */
export function sameHeaderRow(activeId: string | number, id: string | number): boolean {
  const from = parseId(activeId);
  const at = parseId(id);
  return from?.kind === "column" && at?.kind === "column" && at.tanda === from.tanda;
}

/**
 * The arrow keys during a keyboard drag: dnd-kit's own, except that a column
 * header moves only ←/→, among its own tanda's headers (dnd-kit would aim at
 * the nearest target of any kind: ↓ would land on a track row).
 */
export const keyboardCoordinates: KeyboardCoordinateGetter = (event, args) => {
  const { active, droppableContainers } = args.context;
  if (!active || parseId(active.id)?.kind !== "column") {
    return sortableKeyboardCoordinates(event, args);
  }
  if (event.code === "ArrowUp" || event.code === "ArrowDown") {
    event.preventDefault();
    return undefined;
  }
  const headers = {
    getEnabled: () =>
      droppableContainers.getEnabled().filter((c) => sameHeaderRow(active.id, c.id)),
    get: (id: string | number) => droppableContainers.get(id),
  } as typeof droppableContainers;
  return sortableKeyboardCoordinates(event, {
    ...args,
    context: { ...args.context, droppableContainers: headers },
  });
};

/**
 * A dragged column header stays in its row (sideways only); tandas and
 * tracks, dragged in the same list, move freely.
 */
export const columnsSideways: Modifier = (args) =>
  parseId(args.active?.id ?? null)?.kind === "column" ? sidewaysOnly(args) : args.transform;
