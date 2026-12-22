import { create } from "zustand";
import type { Note } from "../ipc/bindings/Note";
import * as ipc from "../ipc/notes";
import { message } from "../shared/message";

/**
 * The DJ's comments and ratings on tracks (the app's, by file path: every
 * milonga with a track, and the library, show the same ones). Shown at
 * once when changed, then sent to Rust.
 */
export type NotesState = {
  notes: Record<string, Note>;
  /** Counts the ratings' changes (a list sorted by rating follows them, not comments'). */
  ratings: number;
  /** Why a change couldn't be kept (the library shows it). */
  error: string | null;
  load: () => Promise<void>;
  setComment: (path: string, comment: string) => Promise<void>;
  /** 1 to 5; null clears it. */
  setRating: (path: string, rating: number | null) => Promise<void>;
};

export const initialNotesState = {
  notes: {},
  ratings: 0,
  error: null,
} satisfies Partial<NotesState>;

export const useNotesStore = create<NotesState>()((set, get) => {
  /** `path`'s note with `change`, shown at once. */
  const show = (path: string, change: Partial<Note>) => {
    const note = { ...get().notes[path], ...change };
    const notes = { ...get().notes };
    if (!note.comment && !note.rating) delete notes[path];
    else notes[path] = note;
    set({ notes, error: null });
  };

  /** Changes on their way to Rust, one after the other, in order (each command runs on a thread of its own). */
  let queue: Promise<void> = Promise.resolve();

  /** Sends a change after those before it; if it fails, shows what Rust has, and says why. */
  const send = (work: () => Promise<void>) => {
    queue = queue.then(async () => {
      try {
        await work();
      } catch (err) {
        const why = message(err);
        await get().load();
        set({ error: why });
      }
    });
    return queue;
  };

  return {
    ...initialNotesState,

    load: async () => {
      try {
        set({ notes: await ipc.getNotes(), ratings: get().ratings + 1, error: null });
      } catch (err) {
        set({ error: message(err) });
      }
    },

    setComment: (path, comment) => {
      const text = comment.trim() ? comment : null;
      if ((get().notes[path]?.comment ?? null) === text) return Promise.resolve();
      show(path, { comment: text });
      return send(() => ipc.setComment(path, text));
    },

    setRating: (path, rating) => {
      show(path, { rating });
      set({ ratings: get().ratings + 1 });
      return send(() => ipc.setRating(path, rating));
    },
  };
});

/** A comment's first 30 characters, for 📄's tooltip ("…" if there's more). */
export function commentPreview(comment: string | null | undefined): string | null {
  const text = comment?.trim();
  if (!text) return null;
  return text.length > 30 ? `${text.slice(0, 30).trimEnd()}…` : text;
}
