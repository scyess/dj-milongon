import { create } from "zustand";
import type { CortinaFolder } from "../ipc/bindings/CortinaFolder";
import { getCortinaFolder } from "../ipc/settings";
import { message } from "../shared/message";

/**
 * The cortina folder's files, read once per folder and kept: reading a big
 * folder (every file's tags, maybe on a USB drive) is slow, so selecting
 * another cortina slot doesn't read it again. The DJ's ↻ Refresh does.
 */
export type CortinaFolderState = {
  /** The folder `listing` (or the reading under way) is for. */
  folder: string | null;
  listing: CortinaFolder | null;
  reading: boolean;
  error: string | null;
  /**
   * Lists `folder`, unless it's already listed (or being read), or
   * `refresh` asks to read it again. Only the answer for the folder asked
   * for last is kept.
   */
  load: (folder: string | null, refresh?: boolean) => Promise<void>;
};

export const initialCortinaFolderState = {
  folder: null,
  listing: null,
  reading: false,
  error: null,
} satisfies Partial<CortinaFolderState>;

export const useCortinaFolderStore = create<CortinaFolderState>()((set, get) => {
  /** Counts readings: an answer to any but the latest is dropped. */
  let latest = 0;

  return {
    ...initialCortinaFolderState,

    load: async (folder, refresh = false) => {
      const now = get();
      const known = now.folder === folder && (now.listing !== null || now.reading);
      if (known && !refresh) return;
      const mine = ++latest;
      if (folder === null) {
        set({
          folder,
          listing: { folder: null, missing: false, error: null, tracks: [] },
          reading: false,
          error: null,
        });
        return;
      }
      // Another folder: its old list goes at once (it can't be picked from).
      set({
        folder,
        listing: now.folder === folder ? now.listing : null,
        reading: true,
        error: null,
      });
      try {
        const listing = await getCortinaFolder(folder);
        if (mine === latest) set({ listing, reading: false });
      } catch (err) {
        if (mine === latest) set({ error: message(err), reading: false });
      }
    },
  };
});
