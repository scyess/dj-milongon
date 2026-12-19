import { useEffect, useState } from "react";
import { DisplayButton } from "./display/DisplayButton";
import { DisplayPanel } from "./display/DisplayPanel";
import { getAppVersion } from "./ipc/commands";
import type { FileMenu } from "./ipc/bindings/FileMenu";
import { onEditMenu, onFileMenu } from "./ipc/milonga";
import { onCloseRequested } from "./ipc/window";
import { MilongaPane } from "./milonga/MilongaPane";
import { useMilongaStore } from "./milonga/milongaStore";
import { useCortinaFolderStore } from "./milonga/cortinaFolderStore";
import { playStart, selectedFile } from "./milonga/selection";
import { PlayerBar } from "./player/PlayerBar";
import { modalOpen } from "./shared/modal";
import { MAC } from "./shared/platform";
import { undoOrRedo } from "./shared/textField";
import { usePreferencesStore } from "./settings/preferencesStore";
import { AboutDialog } from "./about/AboutDialog";
import { usePlayerStore } from "./player/playerStore";
import { ProblemBanner } from "./shared/ProblemBanner";
import { SettingsDialog } from "./settings/SettingsDialog";
import { useAppearance } from "./settings/useAppearance";
import "./shared/fields.css";
import "./App.css";

/**
 * Undo or redo, from a key or the Edit menu: a text field's typing, or the
 * milonga's change (not behind the Settings window).
 */
function history(kind: "undo" | "redo") {
  undoOrRedo(kind, () => {
    if (!modalOpen()) void useMilongaStore.getState()[kind]();
  });
}

/** ⌘N / ⌘O / ⌘S / ⇧⌘S, ⌘Z / ⇧⌘Z (Ctrl on Windows, and Ctrl+Y). */
function handleShortcut(event: KeyboardEvent) {
  if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
  const key = event.key.toLowerCase();
  // On a Mac, Ctrl+Y isn't Redo: in a text field it pastes what Ctrl+K cut.
  const redoY = key === "y" && event.ctrlKey && !event.metaKey && !MAC;
  const kind = key === "z" ? (event.shiftKey ? "redo" : "undo") : redoY ? "redo" : null;
  if (kind) {
    // The page takes the keys before the menu.
    event.preventDefault();
    history(kind);
    return;
  }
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
 * Main window shell. The milonga fills the window, with the player bar
 * below; tracks are dragged in from Finder (there is no separate library).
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
  }, []);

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
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onFileMenu((action) => {
      if (modalOpen()) return;
      // A field being typed in keeps its text: its edit goes first.
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      void fileMenu(action);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // The Edit menu's Undo and Redo: as their shortcuts.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onEditMenu(history).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Closing the window (or quitting) with unsaved changes asks first.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onCloseRequested(() => {
      // A field being typed in commits on blur, so its edit is queued before
      // the question (as for ⌘N/⌘O/⌘S).
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      return useMilongaStore.getState().confirmClose();
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return (
    <div className="app">
      <header className="app-header">
        <h1>DJ Milongón</h1>
        {version && <span className="app-version">v{version}</span>}
      </header>
      <ProblemBanner behind={behind} />
      <main className="app-panes">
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
      </main>
      <PlayerBar view={view} startAt={playStart(selection)} />
      <SettingsDialog file={selectedFile(view, selection)} onTagsReread={tagsReread} />
      <AboutDialog />
    </div>
  );
}

export default App;
