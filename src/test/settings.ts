import type { Preferences } from "../ipc/bindings/Preferences";

/**
 * Answers the settings commands, starting from `preferences` (Rust's
 * defaults). `choose` stands in for the DJ in Rust's folder dialog: the
 * folder picked, or null for Cancel.
 */
export function settingsHandlers(
  preferences: Preferences = { doubleClickToPlay: true, defaultFadeMs: 3000, cortinaFolder: null },
  choose: () => string | null = () => null,
) {
  let current = preferences;
  return {
    preferences: () => current,
    cortina_folder: (args: Record<string, unknown>) => ({
      folder: args.folder ?? null,
      missing: false,
      error: null,
      tracks: [],
    }),
    cortina_folder_choose: () => {
      const folder = choose();
      if (folder) current = { ...current, cortinaFolder: folder };
      return current;
    },
    preferences_set: (args: Record<string, unknown>) => {
      current = args.preferences as Preferences;
      return current;
    },
  };
}
