import type { Edit } from "../ipc/bindings/Edit";
import type { TrackPos } from "../ipc/bindings/TrackPos";

/** What the side panel shows: a track, a tanda, or nothing. */
export type Selection = { kind: "track"; at: TrackPos } | { kind: "tanda"; index: number } | null;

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
 * Keeps the selection on the same track or tanda after an edit moves things
 * around, or clears it if that item was removed.
 */
export function selectionAfter(edit: Edit, selection: Selection): Selection {
  if (selection === null) return null;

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
      return selection;
  }
}
