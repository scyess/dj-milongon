import { create } from "zustand";
import type { BpmProgress } from "../ipc/bindings/BpmProgress";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { cancelFindBpm, confirmFindBpm, findBpm, getFindBpmProgress } from "../ipc/bpm";
import { message } from "../shared/message";
import { fileName } from "../shared/path";
import { findBpmQuestion } from "./findBpm";
import { NOTICE_MS } from "./libraryStore";

/**
 * "Find BpM" (milestone 21), the library's right-click menu: the selected
 * tracks' BPM measured from their audio and written into their files, by
 * Rust, in the background; this window's view of it. One run at a time,
 * in the app (either window may start it; both hear how it goes).
 */
type BpmState = {
  /** The run's progress, or how the last one went until closed (none: nothing shown). */
  progress: BpmProgress | null;
  /** Cancel was pressed: waiting for the run to stop. */
  cancelling: boolean;
  /** Why the run couldn't start. */
  error: string | null;
  /**
   * The newest progress heard (its `seq`), kept when it's closed: an older
   * one arriving late (an answer and an event travel apart) is left out.
   */
  newest: number;
  /** How the run goes, from Rust (the newest only). */
  take: (progress: BpmProgress) => void;
  /**
   * Asks Rust how it goes: a window opening meanwhile shows a run going on
   * (the last one's summary was for the window that saw it end).
   */
  load: () => Promise<void>;
  /** "Find BpM" on `tracks` (the selected ones; a missing one left out): asks first, then starts. */
  start: (tracks: LibraryTrack[]) => Promise<void>;
  cancel: () => Promise<void>;
  /** The summary of the run that ended, closed. */
  close: () => void;
};

/** A run is going on (as this window last heard). */
export function findingBpm(progress: BpmProgress | null): boolean {
  return progress !== null && !progress.finished;
}

export const initialBpmState = { progress: null, cancelling: false, error: null, newest: 0 };

export const useBpmStore = create<BpmState>()((set, get) => {
  let closeTimer: ReturnType<typeof setTimeout> | undefined;
  return {
    ...initialBpmState,

    take: (progress) => {
      if (progress.seq <= get().newest) return;
      clearTimeout(closeTimer);
      set({
        progress,
        newest: progress.seq,
        cancelling: progress.finished ? false : get().cancelling,
        error: null,
      });
      // Done, every track written: said for a few seconds, as the library's
      // notices are. One that failed stays until closed, to be read.
      if (progress.finished && progress.failed.length === 0) {
        closeTimer = setTimeout(() => get().close(), NOTICE_MS);
      }
    },

    load: async () => {
      try {
        const progress = await getFindBpmProgress();
        if (progress && (!progress.finished || findingBpm(get().progress))) {
          // A run going on; or the end of the one this window last saw
          // going on (its panel was away meanwhile: the library popped out).
          get().take(progress);
        } else if (findingBpm(get().progress)) {
          get().close();
        }
      } catch (err) {
        set({ error: message(err) });
      }
    },

    start: async (tracks) => {
      const targets = tracks.filter((track) => !track.missing);
      if (targets.length === 0 || findingBpm(get().progress)) return;
      const question = findBpmQuestion(
        targets.map((track) => ({ name: fileName(track.path), bpm: track.bpm })),
      );
      if (!(await confirmFindBpm(question))) return;
      try {
        // Rust says how it goes from here (the event).
        await findBpm(targets.map((track) => track.path));
      } catch (err) {
        set({ error: message(err) });
      }
    },

    cancel: async () => {
      set({ cancelling: true });
      try {
        await cancelFindBpm();
      } catch (err) {
        set({ cancelling: false, error: message(err) });
      }
    },

    close: () => {
      clearTimeout(closeTimer);
      set({ progress: null, error: null });
    },
  };
});
