import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ask, message } from "@tauri-apps/plugin-dialog";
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

/** What the "Add New to Library" dialog asks for: null orchestra or genre is the tracks'. */
export type TandaToSave = {
  tanda: ItemId;
  name: string;
  orchestra: string | null;
  genre: string | null;
  /** A new saved tanda, even for one linked ("Add New to Library…"). */
  asNew?: boolean;
};

/**
 * Saves a milonga's tanda to the library: over the saved tanda it's linked
 * to, else as a new one (with `asNew`, a new one even for a linked tanda).
 * Another saved tanda of the same name is replaced only with `replace`:
 * without it, Rust asks first ("ask").
 */
export function tandaToLibrary(saving: TandaToSave, replace: boolean): Promise<TandaSaving> {
  return invoke<TandaSaving>("tanda_to_library", {
    ...saving,
    replace,
    asNew: saving.asNew ?? false,
  });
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

const UPDATE_EXISTING = "Update Existing Tanda";
const ADD_NEW = "Add New Tanda";

/**
 * A tanda linked to the saved tanda `name` dropped on the library's Tandas
 * tab: its changes written over that one, or added as a new one, or
 * nothing (Escape, the close box).
 */
export async function askTandaDrop(name: string): Promise<"update" | "addNew" | "cancel"> {
  const answer = await message(
    `This tanda is saved in the library as ${name}. Update ${name} with it, or add it as a new tanda?`,
    {
      title: "Add to Library",
      kind: "info",
      // Left to right: Cancel, Add New Tanda, then Update Existing Tanda.
      buttons: { yes: UPDATE_EXISTING, no: ADD_NEW, cancel: "Cancel" },
    },
  );
  if (answer === UPDATE_EXISTING) return "update";
  if (answer === ADD_NEW) return "addNew";
  return "cancel";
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
