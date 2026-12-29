import { useEffect } from "react";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { selectInMilonga } from "../ipc/milonga";
import { useMilongaStore } from "./milongaStore";
import { rowId, type Selection } from "./selection";

/**
 * The one item `selection` is in `view`: a tanda's, a track's or a cortina
 * slot's id; null for nothing, or several rows.
 */
export function selectedId(view: MilongaView | null, selection: Selection): ItemId | null {
  if (!view || !selection) return null;
  switch (selection.kind) {
    case "tanda":
      return view.tandas[selection.index]?.id ?? null;
    case "track":
    case "cortina":
      return rowId(view, selection);
    case "rows":
      return null;
  }
}

/** Numbers the selection's messages to Rust, for the run. */
let seq = 0;

/**
 * Tells Rust what the milonga has selected, as it changes (only then): the
 * library's ➡ sends tracks there (milestone 21, item 6), from its own
 * window too. The main window's.
 */
export function useTellSelection() {
  useEffect(() => {
    let told: ItemId | null | undefined;
    const tell = ({ view, selection }: { view: MilongaView | null; selection: Selection }) => {
      const id = selectedId(view, selection);
      if (id === told) return;
      told = id;
      // Numbered: each runs on a thread of its own in Rust, so one may
      // arrive after a later one, which then wins.
      void selectInMilonga(id, ++seq).catch((err: unknown) => {
        // Told again at the next change, whatever it is.
        told = undefined;
        console.error("The milonga's selection couldn't be told:", err);
      });
    };
    tell(useMilongaStore.getState());
    return useMilongaStore.subscribe(tell);
  }, []);
}
