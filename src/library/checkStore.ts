import { create } from "zustand";
import type { CheckProgress } from "../ipc/bindings/CheckProgress";
import { cancelCheck, getCheckProgress, resumeCheck } from "../ipc/library";
import { message } from "../shared/message";
import { useLibraryStore } from "./libraryStore";

/**
 * How long a look at the library's files goes before its strip shows: on
 * most starts it's over sooner, unseen (the owner's choice, 2026-12-28).
 */
export const CHECK_SHOW_AFTER_MS = 2000;

/**
 * Looking at the library's files again (at each start, after the tag
 * mapping changed), by Rust in the background, in batches; this window's
 * view of it. Cancelled, it can be resumed.
 */
type CheckState = {
  /** The look going on, or one cancelled (Resume); none: nothing to show. */
  progress: CheckProgress | null;
  /** One going on has gone on long enough to show its strip. */
  shown: boolean;
  /** Cancel was pressed: waiting for it to stop. */
  cancelling: boolean;
  /** The newest progress heard (its `seq`): an older one arriving late is left out. */
  newest: number;
  take: (progress: CheckProgress) => void;
  /** Asks Rust how it goes: a window opening meanwhile shows a look going on (or cancelled). */
  load: () => Promise<void>;
  cancel: () => Promise<void>;
  resume: () => Promise<void>;
  /** A cancelled look's strip, closed (the next start looks at every file anyway). */
  close: () => void;
};

/** A look at the files goes on (as this window last heard). */
export function checking(progress: CheckProgress | null): boolean {
  return progress !== null && !progress.finished;
}

export const initialCheckState = { progress: null, shown: false, cancelling: false, newest: 0 };

export const useCheckStore = create<CheckState>()((set, get) => {
  let showTimer: ReturnType<typeof setTimeout> | undefined;
  /** Resume was pressed here: the look going on again is shown at once. */
  let resuming = false;
  const fail = (err: unknown) => useLibraryStore.setState({ error: message(err) });
  return {
    ...initialCheckState,

    take: (progress) => {
      if (progress.seq <= get().newest) return;
      if (progress.finished) {
        clearTimeout(showTimer);
        showTimer = undefined;
        // Done: nothing to say. Cancelled: shown, with Resume.
        set({
          ...initialCheckState,
          newest: progress.seq,
          progress: progress.cancelled ? progress : null,
          shown: progress.cancelled,
        });
        return;
      }
      if (!checking(get().progress)) {
        clearTimeout(showTimer);
        // Resumed: the DJ asked, so shown at once.
        set({ shown: resuming });
        if (!resuming) showTimer = setTimeout(() => set({ shown: true }), CHECK_SHOW_AFTER_MS);
        resuming = false;
      }
      set({ progress, newest: progress.seq });
    },

    load: async () => {
      try {
        const progress = await getCheckProgress();
        if (progress && (!progress.finished || progress.cancelled)) {
          get().take(progress);
          // Shown at once, if it's what this window shows (not one older).
          if (get().progress?.seq === progress.seq) set({ shown: true });
        }
      } catch (err) {
        fail(err);
      }
    },

    cancel: async () => {
      set({ cancelling: true });
      try {
        await cancelCheck();
      } catch (err) {
        set({ cancelling: false });
        fail(err);
      }
    },

    resume: async () => {
      resuming = true;
      try {
        // Nothing left to look at (or one runs): no look of its own to show.
        if (!(await resumeCheck())) resuming = false;
      } catch (err) {
        resuming = false;
        fail(err);
      }
    },

    close: () => set({ progress: null, shown: false }),
  };
});
