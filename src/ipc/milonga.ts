import { invoke } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import type { DropResult } from "./bindings/DropResult";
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

/** Asks before removing a tanda that still has tracks. */
export function confirmRemoveTanda(label: string, tracks: number): Promise<boolean> {
  return ask(
    `Remove ${label} and its ${tracks === 1 ? "track" : `${tracks} tracks`} from the milonga?`,
    {
      title: "Remove tanda?",
      kind: "warning",
      okLabel: "Remove",
      cancelLabel: "Cancel",
    },
  );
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

/** Asks whether to throw away unsaved changes. */
export function confirmDiscard(name: string): Promise<boolean> {
  return ask(`Your changes to “${name}” haven't been saved and will be lost.`, {
    title: "Discard unsaved changes?",
    kind: "warning",
    okLabel: "Discard",
    cancelLabel: "Cancel",
  });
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
