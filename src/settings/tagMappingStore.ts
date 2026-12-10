import { create } from "zustand";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import * as ipc from "../ipc/settings";
import { message } from "../shared/message";

/**
 * The tag mapping (the Settings window): which tags each track field is
 * read from. Rust keeps it in the app's settings and reads the open
 * milonga's files again whenever it changes.
 */
export type TagMappingState = {
  /** Null until Rust says. */
  mapping: TagMapping | null;
  error: string | null;
  load: () => Promise<void>;
  /**
   * Changes the mapping (null: back to the defaults): shown at once, then
   * sent to Rust. Changes go one at a time, in order, and only the last
   * answer is shown. `then` runs once Rust has read the files again.
   */
  change: (mapping: TagMapping | null, then?: () => void) => Promise<void>;
};

export const initialTagMappingState = {
  mapping: null,
  error: null,
} satisfies Partial<TagMappingState>;

export const useTagMappingStore = create<TagMappingState>()((set) => {
  /** Changes on their way to Rust, one after the other. */
  let queue: Promise<void> = Promise.resolve();
  /** Counts changes: an answer to any but the latest is out of date. */
  let latest = 0;
  /** Changes not yet answered: while any are, Rust's mapping is behind the screen's. */
  let pending = 0;

  return {
    ...initialTagMappingState,

    load: async () => {
      const asked = latest;
      try {
        const mapping = await ipc.getTagMapping();
        // A change made meanwhile (or still on its way) is newer.
        if (asked === latest && pending === 0) set({ mapping, error: null });
      } catch (err) {
        set({ error: message(err) });
      }
    },

    change: (mapping, then) => {
      const mine = ++latest;
      pending += 1;
      // Back to the defaults: Rust knows them, so wait for its answer.
      if (mapping) set({ mapping, error: null });
      queue = queue.then(async () => {
        try {
          // A later change replaces this one: only it is sent (each makes
          // Rust read every file of the milonga again).
          if (mine !== latest) return;
          try {
            const kept = await ipc.setTagMapping(mapping);
            if (mine === latest) set({ mapping: kept, error: null });
          } catch (err) {
            if (mine === latest) set({ error: message(err) });
            try {
              if (mine === latest) set({ mapping: await ipc.getTagMapping() });
            } catch {
              // The error above already says something is wrong.
            }
          }
          // Even after an error (Rust may have read some files again).
          if (mine === latest) then?.();
        } catch {
          // `then` failed: not this store's to report, and the queue must go on.
        } finally {
          pending -= 1;
        }
      });
      return queue;
    },
  };
});
