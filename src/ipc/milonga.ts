import { invoke } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import type { DropResult } from "./bindings/DropResult";
import type { DropTarget } from "./bindings/DropTarget";
import type { Edit } from "./bindings/Edit";
import type { MilongaView } from "./bindings/MilongaView";
import type { TrackPos } from "./bindings/TrackPos";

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
