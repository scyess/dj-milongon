import { create } from "zustand";
import type { ImportProgress } from "../ipc/bindings/ImportProgress";
import { cancelAdding, getAddingProgress } from "../ipc/library";
import { message } from "../shared/message";
import { useLibraryStore, whenAdding } from "./libraryStore";

/** How long an add goes before its strip shows: a small one is over sooner, with only its notice. */
export const SHOW_AFTER_MS = 500;

/**
 * Adding music to the library (milestone 21, items 10 and 11), by Rust in
 * the background; this window's view of it. Both windows hear how it goes.
 */
type ImportState = {
  /** The add going on (none: nothing to show). */
  progress: ImportProgress | null;
  /** It has gone on long enough to show its strip (`SHOW_AFTER_MS`). */
  shown: boolean;
  /** Cancel was pressed: waiting for it to stop. */
  cancelling: boolean;
  /** The newest progress heard (its `seq`): an older one arriving late is left out. */
  newest: number;
  /** How it goes, from Rust (the newest only); once over, the library's notice says what it did. */
  take: (progress: ImportProgress) => void;
  /** Asks Rust how it goes: a window opening meanwhile shows an add going on. */
  load: () => Promise<void>;
  cancel: () => Promise<void>;
};

export const initialImportState = { progress: null, shown: false, cancelling: false, newest: 0 };

export const useImportStore = create<ImportState>()((set, get) => {
  let showTimer: ReturnType<typeof setTimeout> | undefined;
  return {
    ...initialImportState,

    take: (progress) => {
      if (progress.seq <= get().newest) return;
      if (progress.finished) {
        clearTimeout(showTimer);
        showTimer = undefined;
        set({ ...initialImportState, newest: progress.seq });
        useLibraryStore.getState().sayAdded(progress);
        return;
      }
      if (!get().progress && !get().shown) {
        showTimer = setTimeout(() => set({ shown: true }), SHOW_AFTER_MS);
      }
      set({ progress, newest: progress.seq });
    },

    load: async () => {
      try {
        const progress = await getAddingProgress();
        // One going on (the end of one seen elsewhere is that window's to say).
        if (progress && !progress.finished) {
          get().take(progress);
          // Shown at once, if it's what this window shows (not one older).
          if (get().progress?.seq === progress.seq) set({ shown: true });
        }
      } catch (err) {
        useLibraryStore.setState({ error: message(err) });
      }
    },

    cancel: async () => {
      set({ cancelling: true });
      try {
        await cancelAdding();
      } catch (err) {
        set({ cancelling: false });
        useLibraryStore.setState({ error: message(err) });
      }
    },
  };
});

// Remove waits while music is being added (one add is one step to undo).
whenAdding(() => useImportStore.getState().progress !== null);
