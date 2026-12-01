import { invoke } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import type { DropResult } from "./bindings/DropResult";
import type { DropTarget } from "./bindings/DropTarget";
import type { MilongaView } from "./bindings/MilongaView";

/**
 * Typed wrappers for the milonga commands in `src-tauri/src/commands.rs`.
 * The types come from Rust via ts-rs (`src/ipc/bindings/`), so a renamed
 * field on either side fails the TypeScript build.
 */

const FILE_FILTER = { name: "Milonga", extensions: ["milonga"] };

export function getMilonga(): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_view");
}

export function newMilonga(): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_new");
}

export function openMilonga(path: string): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_open", { path });
}

/** Saves to `path` (Save As), or with `null` to where it was last saved. */
export function saveMilonga(path: string | null): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_save", { path });
}

/** Adds files and folders dropped from Finder at `target`. */
export function dropOnMilonga(paths: string[], target: DropTarget): Promise<DropResult> {
  return invoke<DropResult>("milonga_drop", { paths, target });
}

/** Shows the Open dialog. Returns `null` if cancelled. */
export function pickMilongaToOpen(): Promise<string | null> {
  return open({ title: "Open milonga", filters: [FILE_FILTER], multiple: false, directory: false });
}

/** Shows the Save dialog. Returns `null` if cancelled. */
export function pickSavePath(suggestedName: string): Promise<string | null> {
  return save({
    title: "Save milonga",
    defaultPath: `${suggestedName}.milonga`,
    filters: [FILE_FILTER],
  });
}

/** Asks whether to throw away unsaved changes. */
export function confirmDiscard(name: string): Promise<boolean> {
  return ask(`Your changes to “${name}” haven't been saved and will be lost.`, {
    title: "Discard unsaved changes?",
    kind: "warning",
    okLabel: "Discard",
    cancelLabel: "Cancel",
  });
}
