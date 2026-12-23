import { useEffect } from "react";
import { onNotesChanged } from "../ipc/notes";
import { onPreferencesChanged } from "../ipc/settings";
import { useNotesStore } from "../notes/notesStore";
import { usePreferencesStore } from "../settings/preferencesStore";
import { listening } from "../shared/listening";

/**
 * Keeps this window's comments, ratings and preferences as the other
 * window showing the library changes them (the main window, and the
 * library's own when popped out): each window has its own copies.
 */
export function useOtherWindow() {
  useEffect(() => {
    const notes = listening(onNotesChanged(() => void useNotesStore.getState().load()));
    const preferences = listening(
      onPreferencesChanged((changed) => usePreferencesStore.getState().adopt(changed)),
    );
    return () => {
      notes();
      preferences();
    };
  }, []);
}
