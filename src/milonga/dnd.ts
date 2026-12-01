import type { Edit } from "../ipc/bindings/Edit";
import type { MilongaView } from "../ipc/bindings/MilongaView";

/**
 * Drag and drop inside the milonga, as pure functions over string ids.
 *
 * dnd-kit identifies draggables and drop zones by id:
 * - `track:T:I` a track, by its position in the view when the drag started;
 * - `tracks:T`  the track area of tanda T (so you can drop into an empty tanda);
 * - `tanda:T`   a tanda, dragged by its handle.
 *
 * During a track drag, a "layout" (the track ids of each tanda, in display
 * order) is updated as the track crosses into other tandas, so the UI can
 * preview the move. When the drag ends, the layout is turned into one Edit
 * for Rust, which owns the milonga and applies it.
 */

export type DragId =
  | { kind: "track"; tanda: number; index: number }
  | { kind: "tracks"; tanda: number }
  | { kind: "tanda"; index: number };

export const trackId = (tanda: number, index: number) => `track:${tanda}:${index}`;
export const tracksId = (tanda: number) => `tracks:${tanda}`;
export const tandaId = (index: number) => `tanda:${index}`;

export function parseId(id: string | number): DragId | null {
  const [kind, a, b] = String(id).split(":");
  const n = Number(a);
  const m = Number(b);
  if (kind === "track" && Number.isInteger(n) && Number.isInteger(m))
    return { kind, tanda: n, index: m };
  if (kind === "tracks" && Number.isInteger(n)) return { kind, tanda: n };
  if (kind === "tanda" && Number.isInteger(n)) return { kind, index: n };
  return null;
}

/** Track ids per tanda, in display order. */
export type Layout = string[][];

export function layoutOf(view: MilongaView): Layout {
  return view.tandas.map((tanda, t) => tanda.tracks.map((_, i) => trackId(t, i)));
}

/** Which tanda (in the layout) currently holds `id`, if any. */
function containerOf(layout: Layout, id: string): number | null {
  const parsed = parseId(id);
  if (parsed?.kind === "tracks") return parsed.tanda;
  const t = layout.findIndex((ids) => ids.includes(id));
  return t === -1 ? null : t;
}

/**
 * While dragging: if the track is over another tanda, move it there in the
 * layout (before the track it's over, or at the end of an empty area).
 * Moves within one tanda are left to dnd-kit's own animation until the drop.
 */
export function moveAcross(layout: Layout, activeId: string, overId: string): Layout {
  const from = containerOf(layout, activeId);
  const to = containerOf(layout, overId);
  if (from === null || to === null || from === to) return layout;

  const next = layout.map((ids) => ids.filter((id) => id !== activeId));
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
  const moved = [...ids];
  moved.splice(to, 0, ...moved.splice(from, 1));
  next[t] = moved;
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

/** The edit for a tanda dropped over another tanda, or null. */
export function tandaMoveEdit(activeId: string, overId: string | null): Edit | null {
  const from = parseId(activeId);
  const over = overId === null ? null : parseId(overId);
  if (from?.kind !== "tanda" || over === null) return null;
  const to = over.kind === "tanda" ? over.index : over.tanda;
  return from.index === to ? null : { kind: "moveTanda", from: from.index, to };
}
