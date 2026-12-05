import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DisplaySetup } from "./bindings/DisplaySetup";
import type { DisplayView } from "./bindings/DisplayView";

/**
 * Typed wrappers for the display window's commands and events in
 * `src-tauri/src/commands.rs`. Rust works out what the display shows.
 */

/** What the display window shows now. */
export function getDisplay(): Promise<DisplayView> {
  return invoke<DisplayView>("display_view");
}

/** Rust sends the display window a new view whenever what it shows changes. */
export function onDisplay(handler: (view: DisplayView) => void): Promise<UnlistenFn> {
  return listen<DisplayView>("display", (event) => handler(event.payload));
}

/** The connected monitors, the one to offer first, and whether the display is open. */
export function getDisplaySetup(): Promise<DisplaySetup> {
  return invoke<DisplaySetup>("display_setup");
}

/** Opens the display full screen on the monitor named `screen`, or in a window if null. */
export function openDisplay(screen: string | null): Promise<DisplaySetup> {
  return invoke<DisplaySetup>("display_open", { screen });
}

export function closeDisplay(): Promise<void> {
  return invoke<void>("display_close");
}

/** Rust says whether the display window is open (it can also be closed directly). */
export function onDisplayOpen(handler: (open: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("display-open", (event) => handler(event.payload));
}
