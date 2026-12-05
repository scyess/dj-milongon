import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type { DisplayLook } from "./bindings/DisplayLook";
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

/** Whether the display window is full screen. */
export function isDisplayFullscreen(): Promise<boolean> {
  return invoke<boolean>("display_is_fullscreen");
}

/** Makes the display window full screen on the monitor it's on, and remembers that monitor. */
export function makeDisplayFullscreen(): Promise<void> {
  return invoke<void>("display_fullscreen");
}

/** How the display looks (kept in the app settings). */
export function getDisplayLook(): Promise<DisplayLook> {
  return invoke<DisplayLook>("display_look");
}

/** Changes how the display looks; returns the look as saved. */
export function setDisplayLook(look: DisplayLook): Promise<DisplayLook> {
  return invoke<DisplayLook>("display_set_look", { look });
}

/** Rust sends the display window its new look when the DJ changes it. */
export function onDisplayLook(handler: (look: DisplayLook) => void): Promise<UnlistenFn> {
  return listen<DisplayLook>("display-look", (event) => handler(event.payload));
}

/** Shows the Open dialog for a background image. Returns `null` if cancelled. */
export function pickBackgroundImage(): Promise<string | null> {
  return open({
    title: "Choose a background image",
    filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp", "gif", "heic"] }],
    multiple: false,
    directory: false,
  });
}

/** A URL the display window can load a local image file from. */
export function imageUrl(path: string): string {
  return convertFileSrc(path);
}
