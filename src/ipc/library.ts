import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { LibraryChanged } from "./bindings/LibraryChanged";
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
