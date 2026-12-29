import { create } from "zustand";
import type { Edit } from "../ipc/bindings/Edit";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { parseId } from "./dnd";

/**
 * The tandas folded into their header bars (milestone 18, item 1), by id:
 * only for the run, never saved (the owner's, 2026-12-27: how the DJ looks
 * at the milonga now, as the side panel's tab is). Ids are never reused, so
 * a milonga opened later starts with every tanda open; a removed tanda's id
 * left here is harmless.
 */
type FoldState = {
  folded: ReadonlySet<ItemId>;
  /** Folds (`fold`) or opens every one of `ids`. */
  setAll: (ids: readonly ItemId[], fold: boolean) => void;
  /** Opens a tanda, if folded (to show one of its tracks). */
  open: (id: ItemId) => void;
};

/** Every tanda open: how the store starts (and what tests reset it to). */
export const initialFoldState = { folded: new Set<ItemId>() as ReadonlySet<ItemId> };

export const useFoldStore = create<FoldState>((set, get) => ({
  ...initialFoldState,
  setAll: (ids, fold) => {
    const folded = new Set(get().folded);
    for (const id of ids) {
      if (fold) folded.add(id);
      else folded.delete(id);
    }
    set({ folded });
  },
  open: (id) => {
    if (!get().folded.has(id)) return;
    const folded = new Set(get().folded);
    folded.delete(id);
    set({ folded });
  },
}));

/**
 * The tanda (its id, in `view`) a drop within the milonga puts tracks
 * into, if any: a track, several rows or a cortina dragged into a tanda.
 * Folded, it opens (the owner's, 2026-12-27).
 */
export function tandaReceiving(view: MilongaView, edit: Edit): ItemId | null {
  let index: number | null = null;
  if (edit.kind === "moveTrack" || edit.kind === "moveCortinaToTrack") index = edit.to.tanda;
  else if (edit.kind === "moveItems" && edit.to.kind === "tanda") index = edit.to.tanda;
  return index === null ? null : (view.tandas[index]?.id ?? null);
}

/**
 * The milonga changed from outside (the library: ➡ sending tracks into it,
 * its undo putting rows back): a folded tanda with more tracks than before
 * opens, as a drop into it does, to show them.
 */
export function openGrown(before: MilongaView | null, after: MilongaView) {
  if (!before) return;
  const had = new Map(before.tandas.map((tanda) => [tanda.id, tanda.tracks.length]));
  for (const tanda of after.tandas) {
    const count = had.get(tanda.id);
    if (count !== undefined && tanda.tracks.length > count) {
      useFoldStore.getState().open(tanda.id);
    }
  }
}

/** Whether the tanda at `index` in `view` is folded. */
export function isFolded(view: MilongaView, index: number): boolean {
  const id = view.tandas[index]?.id;
  return id !== undefined && useFoldStore.getState().folded.has(id);
}

/** Whether a dnd-kit droppable (`id`) is a folded tanda's (its header, `tracks:T`). */
export function isFoldedTanda(view: MilongaView, id: string): boolean {
  const over = parseId(id);
  return over?.kind === "tracks" && isFolded(view, over.tanda);
}
