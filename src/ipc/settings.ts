import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { CortinaFolder } from "./bindings/CortinaFolder";
import type { FoundTag } from "./bindings/FoundTag";
import type { Preferences } from "./bindings/Preferences";
import type { TagMapping } from "./bindings/TagMapping";

/**
 * Typed wrappers for the app's settings commands in
 * `src-tauri/src/commands/settings.rs`. These belong to the app (kept in its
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
 * Asks for the equalizer presets' folder (Rust shows the dialog, opened in
 * the folder used now) and saves it. Returns the preferences as Rust kept
 * them: unchanged if the DJ cancelled. (Back to the usual folder: the
 * preferences with `presetFolder` null.)
 */
export function choosePresetFolder(): Promise<Preferences> {
  return invoke<Preferences>("preset_folder_choose");
}

/** Where the equalizer presets are kept unless the DJ chose a folder. */
export function getUsualPresetFolder(): Promise<string> {
  return invoke<string>("preset_folder_usual");
}

/**
 * The audio files in `folder` (the cortina folder, as shown) and its
 * subfolders, with their tags, read anew each time.
 */
export function getCortinaFolder(folder: string | null): Promise<CortinaFolder> {
  return invoke<CortinaFolder>("cortina_folder", { folder });
}

/** Which tags each track field is read from. */
export function getTagMapping(): Promise<TagMapping> {
  return invoke<TagMapping>("tag_mapping");
}

/**
 * Changes the tag mapping (null: back to the defaults) and reads the open
 * milonga's files again with it; the DJ's overrides stay. Returns the
 * mapping as Rust kept it. Ask for the milonga again afterwards.
 */
export function setTagMapping(mapping: TagMapping | null): Promise<TagMapping> {
  return invoke<TagMapping>("tag_mapping_set", { mapping });
}

/** Every tag a mapping can read in `path`, a file of the open milonga. */
export function getTrackTags(path: string): Promise<FoundTag[]> {
  return invoke<FoundTag[]>("track_tags", { path });
}

/** Where the app records what went wrong (`problems.log`); null if it can't. */
export function getProblemLog(): Promise<string | null> {
  return invoke<string | null>("problem_log");
}

/** The DJ chose Settings… in the app's menu (or pressed ⌘,). */
export function onOpenSettings(handler: (section?: SettingsSection) => void): Promise<UnlistenFn> {
  return listen<SettingsSection | null>("open-settings", (event) =>
    handler(event.payload ?? undefined),
  );
}

/** A part of the Settings window the page can open it at. */
export type SettingsSection = "problem-log";

/** Opens Settings at its Problem log section (from the page, as the menu does). */
export function showProblemLog(): Promise<void> {
  // To every window, as `emit` does: only the main window listens for it.
  // (Not `emitTo("main", …)`: Tauri's test mocks don't support it.)
  return emit("open-settings", "problem-log" satisfies SettingsSection);
}

/**
 * The preferences changed in the other window showing the library (its
 * columns, the appearance...): the new ones.
 */
export function onPreferencesChanged(
  handler: (preferences: Preferences) => void,
): Promise<UnlistenFn> {
  return listen<Preferences>("preferences", (event) => handler(event.payload));
}
