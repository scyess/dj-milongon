import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { message, open } from "@tauri-apps/plugin-dialog";
import { fileName } from "../shared/path";
import type { CheckProgress } from "./bindings/CheckProgress";
import type { ImportProgress } from "./bindings/ImportProgress";
import type { LibraryChanged } from "./bindings/LibraryChanged";
import type { LibraryFilter } from "./bindings/LibraryFilter";
import type { LibraryRemoval } from "./bindings/LibraryRemoval";
import type { LibraryReveal } from "./bindings/LibraryReveal";
import type { LibrarySent } from "./bindings/LibrarySent";
import type { DropTarget } from "./bindings/DropTarget";
import type { RemoveMode } from "./bindings/RemoveMode";
import type { LibraryRepaired } from "./bindings/LibraryRepaired";
import type { LibraryUndone } from "./bindings/LibraryUndone";
import type { LibraryView } from "./bindings/LibraryView";

/**
 * Typed wrappers for the Playlist Library's commands and events
 * (`src-tauri/src/commands/library.rs`). Rust keeps the library; the page
 * shows it.
 */

export function getLibrary(): Promise<LibraryView> {
  return invoke<LibraryView>("library_view");
}

/** Whether the library has the file at `path` (the milonga's "Show in Library" is off otherwise). */
export function libraryHas(path: string): Promise<boolean> {
  return invoke<boolean>("library_has", { path });
}

/**
 * "Show in Library" from the milonga: where the track at `path` is shown
 * ("here": the main window's page shows it; "inItsWindow": Rust told the
 * library's own window, and brought it to the front).
 */
export function revealInLibrary(path: string): Promise<LibraryReveal> {
  return invoke<LibraryReveal>("library_reveal", { path });
}

/**
 * ➡ or ⌘↵ (milestone 21, item 6): the files at `paths` into the open
 * milonga, at `target` once the DJ chose a tanda, else where the main
 * window's selection says (a tanda's end, after a track, into a cortina
 * slot): "added", the milonga as it is now; or "choose", nothing selected
 * to go by, with the tandas to offer.
 */
export function sendToMilonga(
  paths: string[],
  target: DropTarget | null = null,
): Promise<LibrarySent> {
  return invoke<LibrarySent>("library_send", { paths, target });
}

/** In the library's own window: a track to show, from the milonga's "Show in Library". */
export function onLibraryReveal(handler: (path: string) => void): Promise<UnlistenFn> {
  return listen<string>("library-reveal", (event) => handler(event.payload));
}

/** The library changed (ask for it again), with how many tracks the open milonga added. */
export function onLibraryChanged(handler: (changed: LibraryChanged) => void): Promise<UnlistenFn> {
  return listen<LibraryChanged>("library", (event) => handler(event.payload));
}

/**
 * Adds files and folders (dropped or chosen) to the library: a folder's
 * tracks, and its subfolders' too with `subfolders`. In the background
 * (behind an add going on): how it goes is heard (`onAdding`).
 */
export function addToLibrary(paths: string[], subfolders: boolean): Promise<void> {
  return invoke<void>("library_add", { paths, subfolders });
}

/** Cancel: the add going on stops, keeping the tracks read so far; those waiting are dropped. */
export function cancelAdding(): Promise<void> {
  return invoke<void>("library_add_cancel");
}

/** How adding music goes, or how the last add went (none since the app started). */
export function getAddingProgress(): Promise<ImportProgress | null> {
  return invoke<ImportProgress | null>("library_add_progress");
}

/** Cancel: looking at the library's files stops after its batch, keeping the rest for Resume. */
export function cancelCheck(): Promise<void> {
  return invoke<void>("library_check_cancel");
}

/** Resume: a cancelled look at the library's files goes on with those it left; whether it did. */
export function resumeCheck(): Promise<boolean> {
  return invoke<boolean>("library_check_resume");
}

/** The rows the list shows (`paths`): looked at first, while a look goes on. */
export function checkFirst(paths: string[]): Promise<void> {
  return invoke<void>("library_check_first", { paths });
}

/** How looking at the library's files goes, or how the last look went (none since the start). */
export function getCheckProgress(): Promise<CheckProgress | null> {
  return invoke<CheckProgress | null>("library_check_progress");
}

/** How looking at the library's files goes, as it goes, and once it's over. */
export function onCheck(handler: (progress: CheckProgress) => void): Promise<UnlistenFn> {
  return listen<CheckProgress>("library-check", (event) => handler(event.payload));
}

/** How adding music goes, as it goes, and once it's over (in both windows). */
export function onAdding(handler: (progress: ImportProgress) => void): Promise<UnlistenFn> {
  return listen<ImportProgress>("library-import", (event) => handler(event.payload));
}

/**
 * The audio files the app reads, by extension (as Rust's
 * `tracks::scan::AUDIO_EXTENSIONS`: a test keeps them alike).
 */
export const AUDIO_EXTENSIONS = ["mp3", "flac", "m4a", "aac", "wav", "ogg"];

/**
 * "Add Music" on the Mac: the system's Open panel, folders and audio files
 * together (Rust opens it); null if cancelled.
 */
export function chooseMusic(): Promise<string[] | null> {
  return invoke<string[] | null>("library_choose_music");
}

/** Which of `paths` are folders with subfolders (the library asks about those). */
export function nestedFolders(paths: string[]): Promise<string[]> {
  return invoke<string[]>("library_nested_folders", { paths });
}

/** "Add Tracks" (not on the Mac): asks which audio files to add; null if cancelled. */
export async function pickLibraryTracks(): Promise<string[] | null> {
  const chosen = await open({
    title: "Choose tracks to add to the library.",
    multiple: true,
    // Upper case too: Linux's dialogs may match them by case.
    filters: [
      {
        name: "Audio",
        extensions: [...AUDIO_EXTENSIONS, ...AUDIO_EXTENSIONS.map((ext) => ext.toUpperCase())],
      },
    ],
  });
  if (chosen === null) return null;
  return Array.isArray(chosen) ? chosen : [chosen];
}

const ONLY_THIS_FOLDER = "Only This Folder";
const ONLY_THESE_FOLDERS = "Only These Folders";
const WITH_SUBFOLDERS = "With Subfolders";

/** The question before adding folders whose subfolders have tracks (`nested`). */
export function subfolderQuestion(nested: string[]): string {
  if (nested.length === 1) {
    return `“${fileName(nested[0])}” has tracks in subfolders. Add only the tracks in this folder, or those in its subfolders too?`;
  }
  return `${nested.length} of the folders chosen have tracks in subfolders. Add only the tracks in those folders, or those in their subfolders too?`;
}

/**
 * Before adding folders whose subfolders have tracks (`nested`): the
 * folders' own tracks only, their subfolders' too, or nothing (the
 * owner's, 2026-12-26). True for the subfolders, false for the folders'
 * own, null if cancelled.
 */
export async function askSubfolders(nested: string[]): Promise<boolean | null> {
  const only = nested.length === 1 ? ONLY_THIS_FOLDER : ONLY_THESE_FOLDERS;
  const answer = await message(subfolderQuestion(nested), {
    title: "Add subfolders too?",
    kind: "info",
    // The default, as a drop adds them: the subfolders too.
    buttons: { yes: WITH_SUBFOLDERS, no: only, cancel: "Cancel" },
  });
  // Escape, or the dialog's close box, answers "Cancel".
  if (answer === WITH_SUBFOLDERS) return true;
  if (answer === only) return false;
  return null;
}

/**
 * Removes tracks from the library. Those in the open milonga leave it too
 * with `mode` "all", stay with "unused" (the milonga left as it is); with
 * "ask", Rust asks first if the milonga has any ("ask", nothing removed).
 */
export function removeFromLibrary(paths: string[], mode: RemoveMode): Promise<LibraryRemoval> {
  return invoke<LibraryRemoval>("library_remove", { paths, mode });
}

/**
 * The library's "Try to find missing files": looks for its missing files
 * (or only the track at `only`'s) in `folder` and its subfolders. Those
 * found take the missing ones' place; the open milonga's rows, their
 * comments and ratings, and the saved tandas follow them. Remembers the
 * folder.
 */
export function repairLibrary(
  folder: string,
  only: string | null = null,
): Promise<LibraryRepaired> {
  return invoke<LibraryRepaired>("library_repair", { folder, only });
}

export function undoLibrary(): Promise<LibraryUndone> {
  return invoke<LibraryUndone>("library_undo");
}

export function redoLibrary(): Promise<LibraryUndone> {
  return invoke<LibraryUndone>("library_redo");
}

/**
 * The keyboard went into the library (or left it): the Edit menu's Undo
 * follows. `seq` numbers the messages, so a late one is ignored.
 */
export function setLibraryFocus(focused: boolean, seq: number): Promise<void> {
  return invoke<void>("library_focus", { focused, seq });
}

/** "Add Folder" (not on the Mac): asks which folders to add; null if cancelled. */
export async function pickLibraryFolders(): Promise<string[] | null> {
  const chosen = await open({
    title: "Choose folders to add to the library.",
    directory: true,
    multiple: true,
  });
  if (chosen === null) return null;
  return Array.isArray(chosen) ? chosen : [chosen];
}

/**
 * The question before removing tracks the open milonga has: `count`
 * removed, `inMilonga` of them in the milonga.
 */
export function removalQuestion(count: number, inMilonga: number): string {
  if (count === 1) return "Removing this track will remove it from the milonga. Proceed?";
  if (inMilonga === count) {
    return "Removing these tracks will remove them from the milonga. Proceed?";
  }
  const others = count - inMilonga;
  return (
    `${inMilonga} of these ${count} tracks ${inMilonga === 1 ? "is" : "are"} in the milonga. ` +
    `Remove All removes ${inMilonga === 1 ? "it" : "them"} from the milonga too; ` +
    `Remove Unused removes only the other ${others === 1 ? "one" : others}, ` +
    "leaving the milonga as it is."
  );
}

/** The DJ's answer before removing tracks the open milonga has. */
export type RemovalChoice = "all" | "unused" | "cancel";

const REMOVE_ALL = "Remove All";
const REMOVE_UNUSED = "Remove Unused";

/**
 * Asks before removing tracks the milonga has: Cancel, Remove All (from
 * the milonga too) or, when some aren't in it, Remove Unused (only those;
 * the owner's, 2026-12-26). One track, or all of them in the milonga:
 * Cancel or remove ("Remove", "Remove All").
 */
export async function confirmRemoval(count: number, inMilonga: number): Promise<RemovalChoice> {
  const all = count === 1 ? "Remove" : REMOVE_ALL;
  const answer = await message(removalQuestion(count, inMilonga), {
    title: count === 1 ? "Remove track?" : "Remove tracks?",
    kind: "warning",
    // Left to right: Cancel, Remove All, then Remove Unused, the default
    // (the milonga left alone).
    buttons:
      inMilonga < count
        ? { yes: REMOVE_UNUSED, no: REMOVE_ALL, cancel: "Cancel" }
        : { ok: all, cancel: "Cancel" },
  });
  // Escape, or the dialog's close box, answers "Cancel".
  if (answer === all) return "all";
  if (answer === REMOVE_UNUSED) return "unused";
  return "cancel";
}

/** Every file the open milonga refers to: the library marks them. */
export function getMilongaFiles(): Promise<string[]> {
  return invoke<string[]>("library_milonga_files");
}

/** The open milonga changed: every file it refers to now (perhaps the same as before). */
export function onMilongaFiles(handler: (paths: string[]) => void): Promise<UnlistenFn> {
  return listen<string[]>("milonga-files", (event) => handler(event.payload));
}

/** What the Tracks tab's filter asks for (the same in both windows showing the library, for this run). */
export function getLibraryFilter(): Promise<LibraryFilter> {
  return invoke<LibraryFilter>("library_filter");
}

/** The Tracks tab's filter changed here: Rust keeps it, and tells the other window. */
export function setLibraryFilter(filter: LibraryFilter): Promise<void> {
  return invoke<void>("library_filter_set", { filter });
}

/** The filter changed in the other window showing the library. */
export function onLibraryFilter(handler: (filter: LibraryFilter) => void): Promise<UnlistenFn> {
  return listen<LibraryFilter>("library-filter", (event) => handler(event.payload));
}
