import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ask, message, open, save } from "@tauri-apps/plugin-dialog";
import type { ItemId } from "./bindings/ItemId";
import type { Repaired } from "./bindings/Repaired";
import type { DropResult } from "./bindings/DropResult";
import type { FileMenu } from "./bindings/FileMenu";
import type { EditMenu } from "./bindings/EditMenu";
import type { Undone } from "./bindings/Undone";
import type { DropTarget } from "./bindings/DropTarget";
import type { Edit } from "./bindings/Edit";
import type { MilongaView } from "./bindings/MilongaView";
import type { RecoveryOffer } from "./bindings/RecoveryOffer";
import type { Replaced } from "./bindings/Replaced";
import type { TrackPos } from "./bindings/TrackPos";

/**
 * Typed wrappers for the milonga commands in `src-tauri/src/commands/milonga.rs`.
 * The types come from Rust via ts-rs (`src/ipc/bindings/`), so a renamed
 * field on either side fails the TypeScript build.
 */

const FILE_FILTER = { name: "Milonga", extensions: ["milonga"] };

export function getMilonga(): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_view");
}

/**
 * Starts a new milonga. `stop`: the DJ agreed to stop the music, so Rust
 * stops playback and closes the display window. Without it, Rust refuses
 * (`{ kind: "playing" }`) while the music plays.
 */
export function newMilonga(stop: boolean): Promise<Replaced> {
  return invoke<Replaced>("milonga_new", { stop });
}

/** Opens a milonga file; `stop` as for {@link newMilonga}. */
export function openMilonga(path: string, stop: boolean): Promise<Replaced> {
  return invoke<Replaced>("milonga_open", { path, stop });
}

/** Saves to `path` (Save As), or with `null` to where it was last saved. */
export function saveMilonga(path: string | null): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_save", { path });
}

/** Adds files and folders dropped from Finder at `target`. */
export function dropOnMilonga(paths: string[], target: DropTarget): Promise<DropResult> {
  return invoke<DropResult>("milonga_drop", { paths, target });
}

/** Applies an edit (move, remove, override...). */
export function editMilonga(edit: Edit): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_edit", { edit });
}

/** Takes back the milonga's last change; `action` names it (none: nothing to undo). */
export function undoMilonga(): Promise<Undone> {
  return invoke<Undone>("milonga_undo");
}

/** Makes the last undone change again; `action` names it (none: nothing to redo). */
export function redoMilonga(): Promise<Undone> {
  return invoke<Undone>("milonga_redo");
}

/** Edit → Undo or Redo, chosen in the menu. */
export function onEditMenu(handle: (action: EditMenu) => void): Promise<UnlistenFn> {
  return listen<EditMenu>("edit-menu", (event) => handle(event.payload));
}

/**
 * "Try to find missing files": looks for the milonga's missing files (or
 * only the row `only`'s) in `folder` and its subfolders, putting those
 * found in their place; remembers the folder.
 */
export function repairMilonga(folder: string, only: ItemId | null = null): Promise<Repaired> {
  return invoke<Repaired>("milonga_repair", { folder, only });
}

/** The folder "Try to find missing files" last searched, if it's still there. */
export function getRepairFolder(): Promise<string | null> {
  return invoke<string | null>("repair_folder");
}

/** Asks which folder to look for missing files in, starting in `start` (if any). */
export function pickRepairFolder(start: string | null): Promise<string | null> {
  return open({
    title: "Choose a place to look for missing files.",
    directory: true,
    multiple: false,
    defaultPath: start ?? undefined,
  });
}

/** "Write changes back to original file": saves a track's overrides into its audio file's tags. */
export function writeTags(at: TrackPos): Promise<MilongaView> {
  return invoke<MilongaView>("milonga_write_tags", { at });
}

/** Asks before changing an audio file. */
export function confirmWriteTags(fileName: string, changes: number): Promise<boolean> {
  const what = changes === 1 ? "1 change" : `${changes} changes`;
  return ask(`Write ${what} into the tags of “${fileName}”? This changes the audio file itself.`, {
    title: "Write changes back to original file?",
    kind: "warning",
    okLabel: "Write",
    cancelLabel: "Cancel",
  });
}

/** Asks before changing several audio files, saying how many. */
export function confirmWriteTagsOf(files: number, changes: number): Promise<boolean> {
  const what = changes === 1 ? "1 change" : `${changes} changes`;
  return ask(
    `Write ${what} into the tags of ${files} files? This changes each of these audio files itself.`,
    {
      title: `Write changes back to ${files} original files?`,
      kind: "warning",
      okLabel: "Write",
      cancelLabel: "Cancel",
    },
  );
}

/**
 * The question before removing a tanda: it mentions its cortina only if one
 * would be lost (`losesCortina`, from Rust: the slots on either side merge,
 * keeping a cortina if either had one). The owner's wording (2026-12-16).
 */
export function removeTandaQuestion(label: string, losesCortina: boolean): string {
  return losesCortina
    ? `Remove ${label} and its cortina from the milonga?`
    : `Remove ${label} from the milonga?`;
}

/** Asks before removing a tanda that still has tracks. */
export function confirmRemoveTanda(label: string, losesCortina: boolean): Promise<boolean> {
  return ask(removeTandaQuestion(label, losesCortina), {
    title: "Remove tanda?",
    kind: "warning",
    okLabel: "Remove",
    cancelLabel: "Cancel",
  });
}

/** Shows the Open dialog. Returns `null` if cancelled. */
export function pickMilongaToOpen(): Promise<string | null> {
  return open({ title: "Open milonga", filters: [FILE_FILTER], multiple: false, directory: false });
}

/**
 * A milonga's name as a file name: the characters macOS or Windows refuse
 * in file names become "-", and Windows also refuses trailing dots and spaces.
 */
export function fileNameFor(name: string): string {
  const safe = name.replace(/[\\/:*?"<>|]/g, "-").replace(/[. ]+$/, "");
  return safe === "" ? "Untitled milonga" : safe;
}

/**
 * Shows the Save dialog, suggesting the milonga's name as the file name.
 * Returns `null` if cancelled.
 */
export function pickSavePath(suggestedName: string): Promise<string | null> {
  return save({
    title: "Save milonga",
    defaultPath: `${fileNameFor(suggestedName)}.milonga`,
    filters: [FILE_FILTER],
  });
}

/** Asks whether to stop the milonga that's playing, before New (`"new"`) or Open (`"open"`). */
export function confirmStopPlaying(then: "new" | "open"): Promise<boolean> {
  const action = then === "new" ? "create a new one" : "open another one";
  return ask(`The current milonga is playing. Stop and ${action}?`, {
    title: "Stop the milonga?",
    kind: "warning",
    okLabel: "Yes",
    cancelLabel: "Cancel",
  });
}

/** The DJ's answer about unsaved changes, before the milonga is closed. */
export type CloseChoice = "save" | "discard" | "cancel";

export const SAVE_AND_CLOSE = "Save Milonga and Close";
export const DISCARD_CHANGES = "Discard Changes";

/**
 * Before the open milonga is closed (New, Open, quitting) with unsaved
 * changes: save them first, throw them away, or don't close (owner's
 * wording, 2026-12-15). The dialog gives back the label clicked.
 */
export async function confirmClose(name: string): Promise<CloseChoice> {
  const answer = await message(`Your changes to “${name}” haven't been saved and will be lost.`, {
    title: "Close Milonga",
    kind: "warning",
    buttons: { yes: SAVE_AND_CLOSE, no: DISCARD_CHANGES, cancel: "Cancel" },
  });
  // Escape, or the dialog's close box, answers "Cancel".
  if (answer === SAVE_AND_CLOSE) return "save";
  if (answer === DISCARD_CHANGES) return "discard";
  return "cancel";
}

/** Unsaved changes an earlier run left (it ended without saving them), if any. */
export function getRecoveryOffer(): Promise<RecoveryOffer | null> {
  return invoke<RecoveryOffer | null>("recovery_offer");
}

/** Opens those changes, as unsaved changes to their milonga (`stop` as for Open). */
export function restoreRecovery(stop: boolean): Promise<Replaced> {
  return invoke<Replaced>("recovery_restore", { stop });
}

/** Removes the unsaved changes the last run left: the DJ discarded them. */
export function discardRecovery(): Promise<void> {
  return invoke<void>("recovery_discard");
}

/** Removes this run's copy of unsaved changes: the window is closing, and they were discarded. */
export function clearRecovery(): Promise<void> {
  return invoke<void>("recovery_clear");
}

/** Asks whether to restore the unsaved changes an earlier run left. */
export function confirmRestore(name: string): Promise<boolean> {
  return ask(`DJ Milongón closed without saving your changes to “${name}”. Restore them?`, {
    title: "Restore unsaved changes?",
    kind: "warning",
    okLabel: "Restore",
    cancelLabel: "Discard",
  });
}

/** Runs `handle` for each File menu item chosen (New, Open, Open Recent, Save, Save As). */
export function onFileMenu(handle: (action: FileMenu) => void): Promise<UnlistenFn> {
  return listen<FileMenu>("file-menu", (event) => handle(event.payload));
}
