import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ask, open } from "@tauri-apps/plugin-dialog";
import type { LibraryAdded } from "./bindings/LibraryAdded";
import type { LibraryChanged } from "./bindings/LibraryChanged";
import type { LibraryFilter } from "./bindings/LibraryFilter";
import type { LibraryRemoval } from "./bindings/LibraryRemoval";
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

/** The library changed (ask for it again), with how many tracks the open milonga added. */
export function onLibraryChanged(handler: (changed: LibraryChanged) => void): Promise<UnlistenFn> {
  return listen<LibraryChanged>("library", (event) => handler(event.payload));
}

/** Adds files and folders (dropped or chosen) to the library. */
export function addToLibrary(paths: string[]): Promise<LibraryAdded> {
  return invoke<LibraryAdded>("library_add", { paths });
}

/**
 * Removes tracks from the library. Those in the open milonga leave it too,
 * but only with `proceed`: without it, Rust asks first ("ask").
 */
export function removeFromLibrary(paths: string[], proceed: boolean): Promise<LibraryRemoval> {
  return invoke<LibraryRemoval>("library_remove", { paths, proceed });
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

/** Asks which folders to add to the library; null if cancelled. */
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
  const which = inMilonga === count ? "them" : `${inMilonga} of them`;
  return `Removing these tracks will remove ${which} from the milonga. Proceed?`;
}

export function confirmRemoval(count: number, inMilonga: number): Promise<boolean> {
  return ask(removalQuestion(count, inMilonga), {
    title: count === 1 ? "Remove track?" : "Remove tracks?",
    kind: "warning",
    okLabel: "Remove",
    cancelLabel: "Cancel",
  });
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
