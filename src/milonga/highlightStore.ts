import { create } from "zustand";

/**
 * "Highlight Incomplete" (milestone 18, item 5): whether the milonga tints
 * what still needs work. Only for the run, off at each start (the owner's,
 * 2026-12-27), as folding is.
 */
export const useHighlightStore = create<{ on: boolean; toggle: () => void }>((set, get) => ({
  on: false,
  toggle: () => set({ on: !get().on }),
}));
