import { create } from "zustand";
import type { Track } from "../ipc/bindings/Track";
import { readTracks } from "../ipc/tracks";
import { describeDrop } from "./format";

/**
 * The open milonga's UI state. A Zustand store is a module-level singleton
 * (think of a Spring singleton bean holding observable state): components read
 * slices with `useMilongaStore((s) => s.tracks)` and re-render when that slice
 * changes.
 *
 * For now the milonga is a flat, ordered track list. Milestone 3 replaces it
 * with the real model (tandas and cortina slots) owned by Rust.
 */
export type MilongaState = {
  tracks: Track[];
  /** True while dropped files are being read. */
  reading: boolean;
  /** A note about the last drop, such as skipped files. */
  notice: string | null;
  error: string | null;

  /** Reads dropped files/folders and appends their tracks. */
  addPaths: (paths: string[]) => Promise<void>;
};

export const initialMilongaState = {
  tracks: [],
  reading: false,
  notice: null,
  error: null,
} satisfies Partial<MilongaState>;

/** Tauri rejects `invoke` with the Rust error's message string. */
function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export const useMilongaStore = create<MilongaState>()((set) => {
  // Drops are processed one at a time, in the order they happened. Without
  // this, a big folder dropped first could finish after a single file dropped
  // second, and the tracks would land in the wrong order.
  let queue: Promise<void> = Promise.resolve();
  let pending = 0;

  async function read(paths: string[]) {
    try {
      const dropped = await readTracks(paths);
      set((state) => ({
        tracks: [...state.tracks, ...dropped.tracks],
        notice: describeDrop(dropped),
      }));
    } catch (err) {
      set({ error: message(err) });
    } finally {
      pending -= 1;
      if (pending === 0) set({ reading: false });
    }
  }

  return {
    ...initialMilongaState,
    addPaths: (paths) => {
      pending += 1;
      set({ reading: true, notice: null, error: null });
      queue = queue.then(() => read(paths));
      return queue;
    },
  };
});
