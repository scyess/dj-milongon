import { useEffect } from "react";
import { onEditMenu } from "../ipc/milonga";
import { useNotesStore } from "../notes/notesStore";
import { usePlayerStore } from "../player/playerStore";
import { usePreferencesStore } from "../settings/preferencesStore";
import { useAppearance } from "../settings/useAppearance";
import { listening } from "../shared/listening";
import { historyKey, undoOrRedo } from "../shared/textField";
import { LibraryPanel } from "./LibraryPanel";
import { useLibraryStore } from "./libraryStore";
import { useOtherWindow } from "./useOtherWindow";
import { onLibraryReveal } from "../ipc/library";
import { revealTrack } from "./reveal";

/** Undo or Redo in the library's own window: a text field's typing, else the library's. */
function history(kind: "undo" | "redo") {
  undoOrRedo(kind, () => void useLibraryStore.getState()[kind]());
}

/** ⌘Z / ⇧⌘Z (Ctrl on Windows, and Ctrl+Y): the page takes them before the menu. */
function handleShortcut(event: KeyboardEvent) {
  const kind = historyKey(event);
  if (!kind) return;
  event.preventDefault();
  history(kind);
}

/**
 * The library's own window (popped out of the main window, to sit on
 * another screen, say): the library's panel, both its tabs, filling it.
 * Closing it puts the library back in the main window. Its tracks and
 * saved tandas are dragged to the milonga by the system's drag
 * (`ownWindow.ts`); its Undo is always the library's.
 */
export function LibraryApp() {
  useAppearance();
  useOtherWindow();

  useEffect(() => {
    void usePreferencesStore.getState().load();
    void useNotesStore.getState().load();
  }, []);

  // 🎧 is all it plays: it follows the headphones' preview only.
  useEffect(() => usePlayerStore.getState().followPreview(), []);

  // "Show in Library" from the milonga, in the main window: Rust brought
  // this window to the front.
  useEffect(() => listening(onLibraryReveal(revealTrack)), []);

  useEffect(() => {
    window.addEventListener("keydown", handleShortcut);
    const menu = listening(onEditMenu(history));
    return () => {
      window.removeEventListener("keydown", handleShortcut);
      menu();
    };
  }, []);

  return (
    <div className="library-window">
      <LibraryPanel id="library" />
    </div>
  );
}
