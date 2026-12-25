import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type { DisplayLook } from "./bindings/DisplayLook";
import type { DisplaySetup } from "./bindings/DisplaySetup";
import type { DisplayView } from "./bindings/DisplayView";
import type { PlayPos } from "./bindings/PlayPos";
import type { SystemFonts } from "./bindings/SystemFonts";

/**
 * Typed wrappers for the display window's commands and events in
 * `src-tauri/src/commands/display.rs`. Rust works out what the display shows.
 */

/** What the display window shows now. */
export function getDisplay(): Promise<DisplayView> {
  return invoke<DisplayView>("display_view");
}

/**
 * What the display would show while the open milonga's item at `at` plays
 * (a tanda's track, or a cortina slot): for the preview of its own look.
 */
export function getDisplayPreview(at: PlayPos): Promise<DisplayView> {
  return invoke<DisplayView>("display_preview", { at });
}

/**
 * The fonts installed on this computer, by family name: those with the
 * Latin letters, then the others (other alphabets, symbols), each sorted;
 * null if the system couldn't be asked.
 */
export function getSystemFonts(): Promise<SystemFonts | null> {
  return invoke<SystemFonts | null>("system_fonts");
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

/** Takes the display window out of full screen (Esc, or a double-click). */
export function leaveDisplayFullscreen(): Promise<void> {
  return invoke<void>("display_leave_fullscreen");
}

/** How the display looks: the open milonga's look. */
export function getDisplayLook(): Promise<DisplayLook> {
  return invoke<DisplayLook>("display_look");
}

/** Rust sends the display window its new look when the milonga's look changes. */
export function onDisplayLook(handler: (look: DisplayLook) => void): Promise<UnlistenFn> {
  return listen<DisplayLook>("display-look", (event) => handler(event.payload));
}

/** Shows the Open dialog for a background image. Returns `null` if cancelled. */
export function pickDisplayImage(): Promise<string | null> {
  return open({
    title: "Choose a background image",
    filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp", "gif", "heic"] }],
    multiple: false,
    directory: false,
  });
}

/** A URL a window can load a local image file from (Rust allows each image the look uses). */
export function imageUrl(path: string): string {
  return convertFileSrc(path);
}
