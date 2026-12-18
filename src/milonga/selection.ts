import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import type { TrackPos } from "../ipc/bindings/TrackPos";
import type { TrackView } from "../ipc/bindings/TrackView";

/** A row of the list: a track, or a cortina slot. */
export type Row = { kind: "track"; at: TrackPos } | { kind: "cortina"; slot: number };

/**
 * What the side panel shows: a track, a tanda, a cortina slot, several rows
 * (tracks and filled cortina slots, in play order: `rows.ts`), or nothing.
 */
export type Selection =
  Row | { kind: "tanda"; index: number } | { kind: "rows"; rows: Row[] } | null;

/** The id Rust gave a row, in `view`; null if it isn't there. */
export function rowId(view: MilongaView, row: Row): ItemId | null {
  return row.kind === "track"
    ? (view.tandas[row.at.tanda]?.tracks[row.at.index]?.id ?? null)
    : (view.cortinaIds[row.slot] ?? null);
}

/** The row (a track, or a cortina slot) with `id` in `view`; null if it isn't there. */
export function rowById(view: MilongaView, id: ItemId): Row | null {
  const row = find(view, "track", id) ?? find(view, "cortina", id);
  return row?.kind === "track" || row?.kind === "cortina" ? row : null;
}

/** Where the item with `id` of this kind is in `view`; null if it's gone. */
function find(view: MilongaView, kind: "track" | "tanda" | "cortina", id: ItemId): Selection {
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
  if (!before || !selection) return null;
  if (selection.kind === "tanda") {
    const id = before.tandas[selection.index]?.id;
    return id === undefined ? null : find(after, "tanda", id);
  }
  // A row: followed by its id (into a slot or a tanda too).
  if (selection.kind !== "rows") {
    const id = rowId(before, selection);
    return id === null ? null : rowById(after, id);
  }
  // Several: each followed by its id; those gone, or slots emptied, left
  // out; in play order as they are now.
  const ids = new Set(selection.rows.map((row) => rowId(before, row)));
  return rowsSelection(rowOrder(after).filter((row) => ids.has(rowId(after, row))));
}

/** Every row that can be selected together, in play order: tracks and filled cortina slots. */
export function rowOrder(view: MilongaView): Row[] {
  return view.tandas.flatMap((tanda, t): Row[] => [
    ...tanda.tracks.map((_, index): Row => ({ kind: "track", at: { tanda: t, index } })),
    ...(view.cortinas[t] ? [{ kind: "cortina", slot: t } satisfies Row] : []),
  ]);
}

/** Rows as a selection: none, one row, or several. */
export function rowsSelection(rows: Row[]): Selection {
  if (rows.length === 0) return null;
  return rows.length === 1 ? rows[0] : { kind: "rows", rows };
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
    case "rows":
      tabs.push({ key: "item", label: describeRows(selection.rows) });
      break;
  }
  return tabs;
}

/** "3 tracks", "2 tracks, 1 cortina", "2 cortinas". */
export function describeRows(rows: Row[]): string {
  const count = (kind: Row["kind"], one: string) => {
    const n = rows.filter((row) => row.kind === kind).length;
    return n === 0 ? null : `${n} ${one}${n === 1 ? "" : "s"}`;
  };
  return [count("track", "track"), count("cortina", "cortina")].filter(Boolean).join(", ");
}

/**
 * Where Play starts when nothing is playing: the selected track (the first
 * of several), the selected tanda's first track, or the top.
 */
export function playStart(selection: Selection): PlayPos {
  if (selection?.kind === "track") return { kind: "track", ...selection.at };
  // Several rows: the first track of them.
  const first = selection?.kind === "rows" && selection.rows.find((row) => row.kind === "track");
  if (first) return { kind: "track", ...first.at };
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
    case "rows":
      return null;
  }
}
