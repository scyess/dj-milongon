import { useEffect, useState } from "react";
import { DisplayButton } from "./display/DisplayButton";
import { DisplayPanel } from "./display/DisplayPanel";
import { getAppVersion } from "./ipc/commands";
import type { FileMenu } from "./ipc/bindings/FileMenu";
import { onEditMenu, onFileMenu } from "./ipc/milonga";
import { onCloseRequested } from "./ipc/window";
import { libraryTakesUndo } from "./library/focus";
import { useLibraryStore, whenMilongaChanges } from "./library/libraryStore";
import { revealTrack, showSavedTandas } from "./library/reveal";
import { whenShownHere } from "./shared/showInLibrary";
import { whenTandaDropped } from "./shared/tandaDrop";
import { useOtherWindow } from "./library/useOtherWindow";
import { onMilongaChanged } from "./ipc/libraryWindow";
import { WithLibrary } from "./library/WithLibrary";
import { useNotesStore } from "./notes/notesStore";
import { MilongaPane } from "./milonga/MilongaPane";
import { useMilongaStore } from "./milonga/milongaStore";
import { useCortinaFolderStore } from "./milonga/cortinaFolderStore";
import { playStart } from "./milonga/selection";
import { PlayerBar } from "./player/PlayerBar";
import { modalOpen } from "./shared/modal";
import { listening } from "./shared/listening";
import { historyKey, undoOrRedo } from "./shared/textField";
import { usePreferencesStore } from "./settings/preferencesStore";
import { AboutDialog } from "./about/AboutDialog";
import { usePlayerStore } from "./player/playerStore";
import { ProblemBanner } from "./shared/ProblemBanner";
import { SettingsDialog } from "./settings/SettingsDialog";
import { useAppearance } from "./settings/useAppearance";
import "./shared/fields.css";
import "./App.css";
import { askExport, ExportPlaylist } from "./milonga/ExportPlaylist";

/**
 * Undo or redo, from a key or the Edit menu: a text field's typing, or the
 * library's change while the keyboard is in it, else the milonga's (not
 * behind the Settings window).
 */
function history(kind: "undo" | "redo") {
  undoOrRedo(kind, () => {
    if (modalOpen()) return;
    // The library's own, while the keyboard is in its Tracks tab (the
    // owner's rule).
    if (libraryTakesUndo()) void useLibraryStore.getState()[kind]();
    else void useMilongaStore.getState()[kind]();
  });
}

/** ⌘N / ⌘O / ⌘S / ⇧⌘S, ⌘Z / ⇧⌘Z (Ctrl on Windows, and Ctrl+Y). */
function handleShortcut(event: KeyboardEvent) {
  const kind = historyKey(event);
  if (kind) {
    // The page takes the keys before the menu.
    event.preventDefault();
    history(kind);
    return;
  }
  if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
  const key = event.key.toLowerCase();
  // Never behind the Settings window.
  if (modalOpen()) return;
  const store = useMilongaStore.getState();
  const actions: Record<string, () => Promise<void>> = {
    n: store.newMilonga,
    o: () => store.open(),
    s: event.shiftKey ? store.saveAs : store.save,
  };
  const action = actions[key];
  if (action) {
    event.preventDefault();
    // A field being typed in (the milonga's name, a side-panel field) keeps
    // its text on blur, so blur it first: its edit then queues ahead of the
    // save, and New or Open sees the milonga as changed.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    void action();
  }
}

/** Does what a File menu item says. */
function fileMenu(action: FileMenu): Promise<void> {
  const store = useMilongaStore.getState();
  switch (action.kind) {
    case "new":
      return store.newMilonga();
    case "open":
      return store.open(action.path ?? undefined);
    case "save":
      return store.save();
    case "saveAs":
      return store.saveAs();
    case "import":
      return store.importPlaylist();
    case "export":
      askExport();
      return Promise.resolve();
  }
}

/**
 * The tag mapping changed, and Rust read the milonga's files again: show
 * the new tags, and those of the cortina folder's files if they're listed.
 */
function tagsReread() {
  void useMilongaStore.getState().reread();
  const cortinas = useCortinaFolderStore.getState();
  if (cortinas.folder !== null && cortinas.listing) void cortinas.load(cortinas.folder, true);
}

/**
 * Main window shell: the library on the left (it folds away), the milonga
 * beside it, the player bar below. Tracks are dragged in from Finder too.
 */
function App() {
  const [version, setVersion] = useState<string | null>(null);
  const view = useMilongaStore((s) => s.view);
  const behind = usePlayerStore((s) => s.playback?.behind ?? false);
  const selection = useMilongaStore((s) => s.selection);
  const generation = useMilongaStore((s) => s.generation);
  useAppearance();

  useEffect(() => {
    getAppVersion()
      .then(setVersion)
      .catch(() => setVersion(null));
  }, []);

  useEffect(() => {
    void usePreferencesStore.getState().load();
    void useNotesStore.getState().load();
  }, []);

  // A change to the library that changed the milonga too (tracks removed
  // from both, or put back): the milonga is shown as it is now. Made in the
  // library's own window, Rust says so.
  useEffect(() => {
    const reread = () => void useMilongaStore.getState().reread();
    whenMilongaChanges(reread);
    // "Show in Library" from the milonga, the library beside it.
    whenShownHere(revealTrack);
    // A tanda dragged from the milonga into the library beside it.
    whenTandaDropped(showSavedTandas);
    return listening(onMilongaChanged(reread));
  }, []);

  // Comments, ratings and preferences changed in the library's own window.
  useOtherWindow();

  // Unsaved changes an earlier run left (a crash, a forced quit): offered
  // back once, at startup (after the milonga pane has loaded the milonga).
  useEffect(() => {
    void useMilongaStore.getState().offerRecovery();
  }, []);

  useEffect(() => {
    window.addEventListener("keydown", handleShortcut);
    return () => window.removeEventListener("keydown", handleShortcut);
  }, []);

  // The File menu: as the shortcuts (asking first, for New and Open, about
  // unsaved changes or the music playing). Not behind the Settings window.
  useEffect(() => {
    return listening(
      onFileMenu((action) => {
        if (modalOpen()) return;
        // A field being typed in keeps its text: its edit goes first.
        if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        void fileMenu(action);
      }),
    );
  }, []);

  // The Edit menu's Undo and Redo: as their shortcuts.
  useEffect(() => {
    return listening(onEditMenu(history));
  }, []);

  // Closing the window (or quitting) with unsaved changes asks first.
  useEffect(() => {
    return listening(
      onCloseRequested(() => {
        // A field being typed in commits on blur, so its edit is queued before
        // the question (as for ⌘N/⌘O/⌘S).
        if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        return useMilongaStore.getState().confirmClose();
      }),
    );
  }, []);

  return (
    <div className="app">
      <header className="app-header">
        <h1>DJ Milongón</h1>
        {version && <span className="app-version">v{version}</span>}
      </header>
      <ProblemBanner behind={behind} />
      <WithLibrary>
        <MilongaPane
          byTitle={<DisplayButton />}
          belowDetails={
            <DisplayPanel
              look={view?.display ?? null}
              milonga={generation}
              onChange={(look, milonga) =>
                useMilongaStore.getState().edit({ kind: "setDisplayLook", look }, milonga)
              }
            />
          }
        />
      </WithLibrary>
      <PlayerBar view={view} startAt={playStart(selection)} />
      <SettingsDialog onTagsReread={tagsReread} />
      <AboutDialog />
      <ExportPlaylist />
    </div>
  );
}

export default App;
