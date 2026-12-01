import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { DroppedTracks } from "./bindings/DroppedTracks";

/**
 * Typed wrappers for reading tracks. The types come from Rust via ts-rs
 * (`src/ipc/bindings/`), so a renamed field on either side fails the build.
 */

/** Reads the tags of dropped files and folders (folders are searched recursively). */
export function readTracks(paths: string[]): Promise<DroppedTracks> {
  return invoke<DroppedTracks>("read_tracks", { paths });
}

export type FileDropHandlers = {
  /** Files are being dragged over the window. */
  onEnter: () => void;
  /** The drag left the window, or was cancelled. */
  onLeave: () => void;
  /** Files were dropped; `paths` are absolute, in Finder's order. */
  onDrop: (paths: string[]) => void;
};

/**
 * Listens for files dragged from Finder onto the window.
 *
 * This is Tauri's native drag and drop, not the browser's: the browser's
 * version doesn't expose file paths, and we need paths, not file contents.
 */
export function onFileDrop(handlers: FileDropHandlers): Promise<UnlistenFn> {
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    // `payload.type` narrows the union type, like pattern matching on a
    // sealed interface in Java: inside each case TypeScript knows which fields exist.
    switch (payload.type) {
      case "enter":
        handlers.onEnter();
        break;
      case "leave":
        handlers.onLeave();
        break;
      case "drop":
        handlers.onDrop(payload.paths);
        break;
      case "over":
        break;
    }
  });
}
