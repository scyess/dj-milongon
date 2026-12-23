import { create } from "zustand";
import * as ipc from "../ipc/libraryWindow";
import { listenThenAsk } from "../shared/listening";
import { message } from "../shared/message";

/**
 * Whether the library is popped out into its own window, as Rust says: the
 * main window then shows a strip that brings it back instead of the panel.
 */
export type LibraryWindowState = {
  open: boolean;
  error: string | null;
  /** Pops the library out into its own window. */
  popOut: () => Promise<void>;
  /** Brings it back into the main window (its own window closes). */
  dock: () => Promise<void>;
  /** Follows Rust (the window can be closed by the system's button too); returns how to stop. */
  follow: () => () => void;
};

export const initialLibraryWindowState = { open: false, error: null };

export const useLibraryWindowStore = create<LibraryWindowState>()((set) => {
  const act = async (action: () => Promise<void>) => {
    try {
      set({ error: null });
      await action();
    } catch (err) {
      set({ error: message(err) });
    }
  };
  return {
    ...initialLibraryWindowState,
    popOut: () => act(ipc.openLibraryWindow),
    dock: () => act(ipc.closeLibraryWindow),
    follow: () => {
      // Listening first, then asking: a change between the two isn't missed.
      const started = ipc.onLibraryWindow((open) => set({ open }));
      const ask = () =>
        void ipc.isLibraryWindowOpen().then(
          (open) => set({ open }),
          (err: unknown) => set({ error: message(err) }),
        );
      return listenThenAsk(started, ask);
    },
  };
});
