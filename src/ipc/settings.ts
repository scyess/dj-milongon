import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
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

/** The DJ chose Settings… in the app's menu (or pressed ⌘,). */
export function onOpenSettings(handler: () => void): Promise<UnlistenFn> {
  return listen("open-settings", () => handler());
}
