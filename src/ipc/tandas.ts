import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import type { DropTarget } from "./bindings/DropTarget";
import type { ItemId } from "./bindings/ItemId";
import type { MilongaView } from "./bindings/MilongaView";
import type { SavedTandaView } from "./bindings/SavedTandaView";
import type { TandaSaving } from "./bindings/TandaSaving";

/**
 * Typed wrappers for the library's saved tandas (its Tandas tab:
 * `src-tauri/src/commands/tandas.rs`). Rust keeps them; the page shows them.
 */

export function getSavedTandas(): Promise<SavedTandaView[]> {
  return invoke<SavedTandaView[]>("saved_tandas");
}

/** The saved tandas changed (ask for them again). */
export function onSavedTandasChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("saved-tandas", () => handler());
}

/** What the "Save to Library" dialog asks for: null orchestra or genre is the tracks'. */
export type TandaToSave = {
  tanda: ItemId;
  name: string;
  orchestra: string | null;
  genre: string | null;
};

/**
 * Saves a milonga's tanda to the library. Another saved tanda of the same
 * name is replaced only with `replace`: without it, Rust asks first ("ask").
 */
export function tandaToLibrary(saving: TandaToSave, replace: boolean): Promise<TandaSaving> {
  return invoke<TandaSaving>("tanda_to_library", { ...saving, replace });
}

/** Removes a saved tanda (the milonga's tandas linked to it are then unlinked: ask for it again). */
export function removeSavedTanda(id: string): Promise<void> {
  return invoke<void>("saved_tanda_remove", { id });
}

/** Puts a saved tanda in the milonga as a new tanda where it was dropped. */
export function insertSavedTanda(id: string, target: DropTarget): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_insert_saved", { id, target });
}

/** "Remove [tanda name] from the library?" */
export function askRemoveSavedTanda(name: string): Promise<boolean> {
  return ask(`Remove ${name} from the library?`, {
    title: "Remove saved tanda?",
    kind: "warning",
    okLabel: "Remove",
    cancelLabel: "Cancel",
  });
}

/** "Replace [tanda name]?": another saved tanda has the name. */
export function askReplaceSavedTanda(name: string): Promise<boolean> {
  return ask(`Replace ${name}?`, {
    title: "A saved tanda has this name",
    kind: "warning",
    okLabel: "Replace",
    cancelLabel: "Cancel",
  });
}

/** "Replace [tanda name] in the library with this tanda?" (writing changes back). */
export function askWriteBackTanda(name: string): Promise<boolean> {
  return ask(`Replace ${name} in the library with this tanda?`, {
    title: "Write changes back to library?",
    kind: "warning",
    okLabel: "Replace",
    cancelLabel: "Cancel",
  });
}
