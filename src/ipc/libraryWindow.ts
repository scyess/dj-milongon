import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * Typed wrappers for the library's own window (the library popped out of
 * the main window: `src-tauri/src/commands/library_window.rs`), and the
 * system drag of files out of it.
 */

export function isLibraryWindowOpen(): Promise<boolean> {
  return invoke<boolean>("library_window_is_open");
}

/** Pops the library out into its own window (or brings it forward). */
export function openLibraryWindow(): Promise<void> {
  return invoke<void>("library_window_open");
}

/** Puts the library back in the main window: its own window closes. */
export function closeLibraryWindow(): Promise<void> {
  return invoke<void>("library_window_close");
}

/** The library's own window opened (true) or closed (false). */
export function onLibraryWindow(handler: (open: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("library-window", (event) => handler(event.payload));
}

/** A change in the library's own window changed the milonga too: ask for it again. */
export function onMilongaChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("milonga-changed", () => handler());
}

/** The small file a saved tanda is dragged out of the library's own window as. */
export function savedTandaDragFile(id: string): Promise<string> {
  return invoke<string>("saved_tanda_drag_file", { id });
}

/**
 * A system drag of `paths` out of this window (the main window takes it as
 * a drop from Finder), showing `image` (a PNG, as a data URL) under the
 * pointer; `ended` once it's let go or cancelled.
 */
export function dragFiles(paths: string[], image: string, ended: () => void): Promise<void> {
  // The plugin's own command (tauri-plugin-drag, Rust): its npm wrapper is
  // these few lines, without a license file to list.
  const onEvent = new Channel<{
    result: "Dropped" | "Cancel";
    cursorPos: { x: number; y: number };
  }>();
  onEvent.onmessage = () => ended();
  return invoke<void>("plugin:drag|start_drag", { item: paths, image, onEvent });
}
