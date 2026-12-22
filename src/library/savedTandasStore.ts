import { create } from "zustand";
import type { SavedTandaView } from "../ipc/bindings/SavedTandaView";
import * as ipc from "../ipc/tandas";
import { message } from "../shared/message";
import { tellMilongaChanged } from "./libraryStore";

/** The library panel's tabs. */
export type LibraryTab = "tracks" | "tandas";

/**
 * The library's saved tandas (its Tandas tab), as Rust keeps them: asked
 * for at startup and again whenever they change. Which tab shows, and
 * which saved tandas are opened to show their tracks, are the page's own.
 */
export type SavedTandasState = {
  /** In the order saved; null until they've arrived. */
  tandas: SavedTandaView[] | null;
  tab: LibraryTab;
  /** The saved tandas (by id) opened to show their tracks. */
  opened: ReadonlySet<string>;
  error: string | null;
  load: () => Promise<void>;
  showTab: (tab: LibraryTab) => void;
  toggleOpened: (id: string) => void;
  /** Removes a saved tanda, once the DJ agreed ("Remove [name] from the library?"). */
  remove: (tanda: SavedTandaView) => Promise<void>;
};

/** As at startup (tests start each from it). */
export const initialSavedTandasState: Pick<
  SavedTandasState,
  "tandas" | "tab" | "opened" | "error"
> = {
  tandas: null,
  tab: "tracks",
  opened: new Set(),
  error: null,
};

/** How many times they've been asked for: only the latest answer is shown. */
let asked = 0;

export const useSavedTandasStore = create<SavedTandasState>()((set, get) => ({
  ...initialSavedTandasState,

  load: async () => {
    const mine = ++asked;
    try {
      const tandas = await ipc.getSavedTandas();
      // A later ask is under way (both a library change and theirs ask):
      // an older answer arriving last mustn't show.
      if (mine !== asked) return;
      // Those gone aren't opened any more.
      const ids = new Set(tandas.map((t) => t.id));
      const opened = new Set([...get().opened].filter((id) => ids.has(id)));
      set({ tandas, opened, error: null });
    } catch (err) {
      if (mine === asked) set({ error: message(err) });
    }
  },

  showTab: (tab) => set({ tab }),

  toggleOpened: (id) => {
    const opened = new Set(get().opened);
    if (!opened.delete(id)) opened.add(id);
    set({ opened });
  },

  remove: async (tanda) => {
    try {
      if (!(await ipc.askRemoveSavedTanda(tanda.name))) return;
      await ipc.removeSavedTanda(tanda.id);
      // Its tandas in the milonga are no longer linked to it.
      tellMilongaChanged();
    } catch (err) {
      set({ error: message(err) });
    }
  },
}));
