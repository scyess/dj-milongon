import { create } from "zustand";
import type { Preferences } from "../ipc/bindings/Preferences";
import * as ipc from "../ipc/settings";

/** As in Rust, until Rust's answer arrives. */
export const DEFAULT_PREFERENCES: Preferences = { doubleClickToPlay: true, defaultFadeMs: 3000 };

/**
 * The DJ's preferences (the Settings window). They belong to the app, not
 * to a milonga: Rust keeps them in the app's settings file.
 */
export type PreferencesState = {
  preferences: Preferences;
  error: string | null;
  load: () => Promise<void>;
  /**
   * Changes some preferences: shown at once, then sent to Rust. Changes go
   * one at a time, in order (a quick double-click on the checkbox sends two),
   * so Rust keeps the last one, and only the last answer is shown.
   */
  change: (change: Partial<Preferences>) => Promise<void>;
};

export const initialPreferencesState = {
  preferences: DEFAULT_PREFERENCES,
  error: null,
} satisfies Partial<PreferencesState>;

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export const usePreferencesStore = create<PreferencesState>()((set, get) => {
  /** Changes on their way to Rust, one after the other. */
  let queue: Promise<void> = Promise.resolve();
  /** Counts changes: an answer to any but the latest is out of date. */
  let latest = 0;

  return {
    ...initialPreferencesState,

    load: async () => {
      try {
        set({ preferences: await ipc.getPreferences(), error: null });
      } catch (err) {
        set({ error: message(err) });
      }
    },

    change: (change) => {
      const mine = ++latest;
      const wanted = { ...get().preferences, ...change };
      set({ preferences: wanted, error: null });
      queue = queue.then(async () => {
        try {
          const kept = await ipc.setPreferences(wanted);
          if (mine === latest) set({ preferences: kept });
        } catch (err) {
          if (mine !== latest) return;
          set({ error: message(err) });
          // Show what Rust has now, rather than guess.
          try {
            set({ preferences: await ipc.getPreferences() });
          } catch {
            // The error above already says something is wrong.
          }
        }
      });
      return queue;
    },
  };
});
