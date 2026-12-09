import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { CortinaFolder } from "./bindings/CortinaFolder";
import type { Preferences } from "./bindings/Preferences";

/**
 * Typed wrappers for the app's settings commands in
 * `src-tauri/src/commands.rs`. These belong to the app (kept in its
 * settings file), not to a milonga.
 */

export function getPreferences(): Promise<Preferences> {
  return invoke<Preferences>("preferences");
}

/** Changes the DJ's preferences; Rust remembers them for the next launch. */
export function setPreferences(preferences: Preferences): Promise<Preferences> {
  return invoke<Preferences>("preferences_set", { preferences });
}

/**
 * Asks for the cortina folder (Rust shows the dialog, so the page gets no
 * access to the folder's files) and saves it. Returns the preferences as
 * Rust kept them: unchanged if the DJ cancelled.
 */
export function chooseCortinaFolder(): Promise<Preferences> {
  return invoke<Preferences>("cortina_folder_choose");
}

/**
 * The audio files in `folder` (the cortina folder, as shown) and its
 * subfolders, with their tags, read anew each time.
 */
export function getCortinaFolder(folder: string | null): Promise<CortinaFolder> {
  return invoke<CortinaFolder>("cortina_folder", { folder });
}

/** The DJ chose Settings… in the app's menu (or pressed ⌘,). */
export function onOpenSettings(handler: () => void): Promise<UnlistenFn> {
  return listen("open-settings", () => handler());
}
