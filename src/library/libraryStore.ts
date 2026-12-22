import { create } from "zustand";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import * as ipc from "../ipc/library";
import { message } from "../shared/message";

/** How long "Added N tracks to the library." stays, in ms. */
export const NOTICE_MS = 5000;

/** The line shown when the open milonga added tracks to the library. */
export function describeAdded(added: number): string {
  return `Added ${added} ${added === 1 ? "track" : "tracks"} to the library.`;
}

/**
 * The Playlist Library, as Rust keeps it (one for the app, not any
 * milonga's): asked for at startup and again whenever Rust says it changed.
 */
export type LibraryState = {
  /** In path order; null until it's arrived. */
  tracks: LibraryTrack[] | null;
  error: string | null;
  /** What went wrong with the library's file, from Rust (changes not saved, say). */
  problem: string | null;
  /** "Added 14 tracks to the library.", for a few seconds. */
  notice: string | null;
  load: () => Promise<void>;
  /** Rust said it changed: asks for it again, and says how many the milonga added. */
  changed: (added: number) => Promise<void>;
};

export const initialLibraryState = {
  tracks: null,
  error: null,
  problem: null,
  notice: null,
} satisfies Partial<LibraryState>;

export const useLibraryStore = create<LibraryState>()((set, get) => {
  /** Counts loads: an answer to any but the latest is out of date. */
  let latest = 0;
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  return {
    ...initialLibraryState,

    load: async () => {
      const mine = ++latest;
      try {
        const view = await ipc.getLibrary();
        if (mine === latest)
          set({ tracks: view.tracks, problem: view.problem ?? null, error: null });
      } catch (err) {
        if (mine === latest) set({ error: message(err) });
      }
    },

    changed: async (added) => {
      if (added > 0) {
        clearTimeout(noticeTimer);
        set({ notice: describeAdded(added) });
        noticeTimer = setTimeout(() => set({ notice: null }), NOTICE_MS);
      }
      await get().load();
    },
  };
});
