import { create } from "zustand";
import type { Preferences } from "../ipc/bindings/Preferences";
import * as ipc from "../ipc/settings";
import { message } from "../shared/message";
import { DEFAULT_COLUMNS } from "../shared/trackColumns";

/** As in Rust, until Rust's answer arrives. */
export const DEFAULT_PREFERENCES: Preferences = {
  doubleClickToPlay: true,
  defaultFadeMs: 3000,
  defaultCortinaFadeAtMs: 40000,
  defaultTandaSizes: [],
  cortinaFolder: null,
  presetFolder: null,
  appearance: "system",
  sidePanelWidth: 300,
  libraryWidth: 380,
  libraryCollapsed: false,
  sidePanelCollapsed: false,
  cortinaListHeight: null,
  cortinaSort: null,
  trackColumns: [...DEFAULT_COLUMNS],
  trackColumnWidths: {},
  libraryColumns: [...DEFAULT_COLUMNS],
  libraryColumnWidths: {},
  librarySort: null,
  libraryHideMissing: false,
  genreColors: [],
};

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
   * so Rust keeps the last one, and only the last answer is shown. A change
   * to what they are already sends nothing.
   */
  change: (change: Partial<Preferences>) => Promise<void>;
  /** Asks for the cortina folder (Rust's dialog) and shows what Rust kept. */
  chooseCortinaFolder: () => Promise<void>;
  /** Asks for the equalizer presets' folder, as the cortina folder. */
  choosePresetFolder: () => Promise<void>;
  /**
   * The preferences as the other window showing the library changed them
   * (each window sends them whole: the next change here starts from these).
   */
  adopt: (preferences: Preferences) => void;
};

export const initialPreferencesState = {
  preferences: DEFAULT_PREFERENCES,
  error: null,
} satisfies Partial<PreferencesState>;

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

    adopt: (preferences) => {
      // An answer to a change sent before is older than these.
      latest += 1;
      set({ preferences });
    },

    change: (change) => {
      // Nothing new (a drag back to where it was, a reset of what's usual):
      // nothing to save.
      const current = get().preferences;
      const same = (Object.keys(change) as (keyof Preferences)[]).every(
        (key) => JSON.stringify(change[key] ?? null) === JSON.stringify(current[key] ?? null),
      );
      if (same) return queue;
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

    chooseCortinaFolder: () => choose(ipc.chooseCortinaFolder),
    choosePresetFolder: () => choose(ipc.choosePresetFolder),
  };

  /** A folder chosen in Rust's dialog by `ask`: the preferences Rust kept. */
  function choose(ask: () => Promise<Preferences>): Promise<void> {
    // In line with the other changes, so answers arrive in order.
    const mine = ++latest;
    queue = queue.then(async () => {
      try {
        const kept = await ask();
        if (mine === latest) set({ preferences: kept, error: null });
      } catch (err) {
        if (mine === latest) set({ error: message(err) });
      }
    });
    return queue;
  }
});
