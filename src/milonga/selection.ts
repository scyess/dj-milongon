import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import type { TrackPos } from "../ipc/bindings/TrackPos";
import type { TrackView } from "../ipc/bindings/TrackView";

/** What the side panel shows: a track, a tanda, a cortina slot, or nothing. */
export type Selection =
  | { kind: "track"; at: TrackPos }
  | { kind: "tanda"; index: number }
  | { kind: "cortina"; slot: number }
  | null;

/** The id Rust gave the selected item, in `view`; null if it isn't there. */
function selectedId(view: MilongaView, selection: Selection): ItemId | null {
  if (selection === null) return null;
  switch (selection.kind) {
    case "track":
      return view.tandas[selection.at.tanda]?.tracks[selection.at.index]?.id ?? null;
    case "tanda":
      return view.tandas[selection.index]?.id ?? null;
    case "cortina":
      return view.cortinaIds[selection.slot] ?? null;
  }
}

/** Where the item with `id` of the selection's kind is in `view`; null if it's gone. */
function find(view: MilongaView, kind: NonNullable<Selection>["kind"], id: ItemId): Selection {
  switch (kind) {
    case "track":
      for (const [tanda, { tracks }] of view.tandas.entries()) {
        const index = tracks.findIndex((track) => track.id === id);
        if (index >= 0) return { kind: "track", at: { tanda, index } };
      }
      return null;
    case "tanda": {
      const index = view.tandas.findIndex((tanda) => tanda.id === id);
      return index >= 0 ? { kind: "tanda", index } : null;
    }
    case "cortina": {
      const slot = view.cortinaIds.indexOf(id);
      return slot >= 0 ? { kind: "cortina", slot } : null;
    }
  }
}

/**
 * Keeps the selection on the same track, tanda or cortina slot when the
 * milonga changes from `before` to `after` (an edit, a drop): Rust names
 * each item with an id that follows it through edits, so the page needs no
 * rules of its own about where things go. Null if the item is gone.
 */
export function selectionAfter(
  before: MilongaView | null,
  after: MilongaView,
  selection: Selection,
): Selection {
  const id = before && selectedId(before, selection);
  return selection && id !== null ? find(after, selection.kind, id) : null;
}

/** Where Play starts when nothing is playing: the selected track, the selected tanda's first track, or the top. */
export function playStart(selection: Selection): PlayPos {
  if (selection?.kind === "track") return { kind: "track", ...selection.at };
  if (selection?.kind === "tanda") return { kind: "track", tanda: selection.index, index: 0 };
  return { kind: "track", tanda: 0, index: 0 };
}

/**
 * The file the selection stands for: the selected track or cortina, or a
 * selected tanda's first track. Null if there's none.
 */
export function selectedFile(view: MilongaView | null, selection: Selection): TrackView | null {
  if (!view || !selection) return null;
  switch (selection.kind) {
    case "track":
      return view.tandas[selection.at.tanda]?.tracks[selection.at.index] ?? null;
    case "tanda":
      return view.tandas[selection.index]?.tracks[0] ?? null;
    case "cortina":
      return view.cortinas[selection.slot] ?? null;
  }
}
