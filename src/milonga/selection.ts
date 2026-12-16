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

/** The track, tanda or cortina slot with `id` in `view`; null if it isn't there. */
export function selectionOf(view: MilongaView, id: ItemId): Selection {
  return find(view, "track", id) ?? find(view, "tanda", id) ?? find(view, "cortina", id);
}

/**
 * Keeps the selection on the same track, tanda or cortina slot when the
 * milonga changes from `before` to `after` (an edit, a drop): Rust names
 * each item with an id that follows it through edits, so the page needs no
 * rules of its own about where things go. A track dragged into a cortina
 * slot is found there, and a cortina dragged into a tanda among its tracks.
 * Null if the item is gone.
 */
export function selectionAfter(
  before: MilongaView | null,
  after: MilongaView,
  selection: Selection,
): Selection {
  const id = before && selectedId(before, selection);
  if (!selection || id === null) return null;
  const other = { track: "cortina", cortina: "track", tanda: null } as const;
  const moved = other[selection.kind];
  return find(after, selection.kind, id) ?? (moved && find(after, moved, id));
}

/** A tab of the side panel: the milonga's, a tanda's, or a track's or cortina's. */
export type SideTab = "milonga" | "tanda" | "item";

/**
 * The side panel's tabs for the selection, in order: "Milonga" always, then
 * for a track its tanda's and its own (by title), for a tanda its own, for a
 * cortina its own (by title, or its number for an empty slot). The last is
 * the selection's own tab, the one opened when it's selected.
 */
export function sideTabs(
  view: MilongaView | null,
  selection: Selection,
): { key: SideTab; label: string }[] {
  const tabs: { key: SideTab; label: string }[] = [{ key: "milonga", label: "Milonga" }];
  if (!view || !selection) return tabs;
  switch (selection.kind) {
    case "track": {
      const track = view.tandas[selection.at.tanda]?.tracks[selection.at.index];
      if (track) {
        tabs.push(
          { key: "tanda", label: view.tandas[selection.at.tanda].label },
          { key: "item", label: track.track.title },
        );
      }
      break;
    }
    case "tanda":
      if (view.tandas[selection.index]) {
        tabs.push({ key: "tanda", label: view.tandas[selection.index].label });
      }
      break;
    case "cortina":
      if (selection.slot < view.cortinas.length) {
        const cortina = view.cortinas[selection.slot];
        tabs.push({ key: "item", label: cortina?.track.title ?? `Cortina ${selection.slot + 1}` });
      }
      break;
  }
  return tabs;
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
