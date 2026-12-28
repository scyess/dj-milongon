import type { TandaView } from "../ipc/bindings/TandaView";
import { askTandaDrop } from "../ipc/tandas";
import { requestAddNew, updateInLibrary } from "./SaveToLibrary";

/**
 * A tanda dropped into the library (milestone 18, item 3): not saved yet,
 * the dialog to add it (as the tanda's menu opens); saved already, the
 * choice of "Update Existing Tanda" (its changes written over its saved
 * one) or "Add New Tanda" (the dialog, for a new one). An empty tanda
 * can't be saved: nothing.
 */
export async function dropIntoLibrary(tanda: TandaView) {
  if (tanda.tracks.length === 0) return;
  const link = tanda.libraryLink ?? null;
  if (link === null) {
    requestAddNew(tanda.id);
    return;
  }
  const choice = await askTandaDrop(link.name);
  if (choice === "update") await updateInLibrary(tanda, link);
  else if (choice === "addNew") requestAddNew(tanda.id);
}
