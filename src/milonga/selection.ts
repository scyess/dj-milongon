import type { Edit } from "../ipc/bindings/Edit";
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

/**
 * Where cortina slot `slot` ends up when tanda `index` is removed, given how
 * many slots there were. The two gaps around the tanda become one (see
 * `Milonga::remove_tanda` in Rust). Null if the slot itself is gone.
 */
export function slotAfterTandaRemoved(slot: number, index: number, slots: number): number | null {
  if (slots === 0) return slot;
  if (index === 0) return slot === 0 ? null : slot - 1; // the slot after the first tanda goes
  if (index === slots) return slot === index - 1 ? null : slot; // the slot before the last goes
  // A middle tanda: its two slots merge into the earlier one.
  return slot >= index ? slot - 1 : slot;
}

/**
 * Where item `i` of a list ends up when the item at `from` moves to `to`
 * (the same rule as Rust's `Vec::remove` + `insert`).
 */
export function indexAfterMove(i: number, from: number, to: number): number {
  if (i === from) return to;
  let j = i > from ? i - 1 : i; // closing the gap left at `from`
  if (j >= to) j += 1; // making room at `to`
  return j;
}

/**
 * Keeps the selection on the same track, tanda or cortina slot after an edit
 * moves things around, or clears it if that item was removed. `slots` is how
 * many cortina slots there were before the edit.
 */
export function selectionAfter(edit: Edit, selection: Selection, slots = 0): Selection {
  if (selection === null) return null;

  if (selection.kind === "cortina") {
    // Cortina slots stay in place; only removing a tanda changes them.
    if (edit.kind !== "removeTanda") return selection;
    const slot = slotAfterTandaRemoved(selection.slot, edit.index, slots);
    return slot === null ? null : { kind: "cortina", slot };
  }

  switch (edit.kind) {
    case "moveTanda": {
      const remap = (i: number) => indexAfterMove(i, edit.from, edit.to);
      return selection.kind === "tanda"
        ? { kind: "tanda", index: remap(selection.index) }
        : { kind: "track", at: { ...selection.at, tanda: remap(selection.at.tanda) } };
    }

    case "removeTanda": {
      const index = selection.kind === "tanda" ? selection.index : selection.at.tanda;
      if (index === edit.index) return null;
      const shifted = index > edit.index ? index - 1 : index;
      return selection.kind === "tanda"
        ? { kind: "tanda", index: shifted }
        : { kind: "track", at: { ...selection.at, tanda: shifted } };
    }

    case "moveTrack": {
      if (selection.kind !== "track") return selection;
      const { from, to } = edit;
      const at = selection.at;
      if (at.tanda === from.tanda && at.index === from.index) return { kind: "track", at: to };
      let index = at.index;
      if (at.tanda === from.tanda && index > from.index) index -= 1; // gap closed
      if (at.tanda === to.tanda && index >= to.index) index += 1; // room made
      return { kind: "track", at: { tanda: at.tanda, index } };
    }

    case "moveTrackToNewTanda": {
      // The new tanda goes after the last one; there was one more tanda than slots.
      if (selection.kind !== "track") return selection;
      const { from } = edit;
      const at = selection.at;
      if (at.tanda === from.tanda && at.index === from.index)
        return { kind: "track", at: { tanda: slots + 1, index: 0 } };
      if (at.tanda === from.tanda && at.index > from.index)
        return { kind: "track", at: { tanda: at.tanda, index: at.index - 1 } };
      return selection;
    }

    case "removeTrack": {
      if (selection.kind !== "track" || selection.at.tanda !== edit.at.tanda) return selection;
      if (selection.at.index === edit.at.index) return null;
      const index =
        selection.at.index > edit.at.index ? selection.at.index - 1 : selection.at.index;
      return { kind: "track", at: { ...selection.at, index } };
    }

    case "clearCortina":
    case "setTrackOverrides":
    case "setTandaOverrides":
    case "setFadeMs":
    case "setTrackGap":
    case "setDisplayLook":
    case "setTitle":
      return selection;
  }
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
