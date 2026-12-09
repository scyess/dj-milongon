import type { Preferences } from "../ipc/bindings/Preferences";

/** Answers the settings commands, starting from `preferences` (Rust's defaults). */
export function settingsHandlers(
  preferences: Preferences = { doubleClickToPlay: true, defaultFadeMs: 3000 },
) {
  let current = preferences;
  return {
    preferences: () => current,
    preferences_set: (args: Record<string, unknown>) => {
      current = args.preferences as Preferences;
      return current;
    },
  };
}
