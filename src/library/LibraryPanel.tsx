import { useEffect, useRef, useState, type FocusEvent, type KeyboardEvent } from "react";
import { onFileDrop } from "../ipc/fileDrop";
import {
  onAdding,
  onCheck,
  onLibraryChanged,
  onLibraryFilter,
  onMilongaFiles,
} from "../ipc/library";
import { classNames } from "../shared/classNames";
import { OWN_DROP_ATTRIBUTE, OWN_KEYS_ATTRIBUTE } from "../shared/ownArea";
import { TANDA_DROP_ATTRIBUTE, useTandaDropStore } from "../shared/tandaDrop";
import { usePreferencesStore } from "../settings/preferencesStore";
import { listening, listenThenAsk } from "../shared/listening";
import { FilterBar } from "./FilterBar";
import { FoldButton, FoldStrip } from "../shared/FoldStrip";
import { useFold } from "../shared/useFold";
import { LibraryTracks } from "./LibraryTracks";
import { libraryHasFocus, LIBRARY_ATTRIBUTE, tellFocus } from "./focus";
import { MAC, toggleKey } from "../shared/platform";
import { tabKeyTarget } from "../shared/tabKeys";
import { isTextField } from "../shared/textField";
import { useLibraryStore } from "./libraryStore";
import { useNotesStore } from "../notes/notesStore";
import { usePlayerStore } from "../player/playerStore";
import { onSavedTandasChanged } from "../ipc/tandas";
import { onFindBpm } from "../ipc/bpm";
import { useBpmStore } from "./bpmStore";
import { FindBpmStatus } from "./FindBpmStatus";
import { ImportStatus } from "./ImportStatus";
import { CheckStatus } from "./CheckStatus";
import { useCheckStore } from "./checkStore";
import { useImportStore } from "./importStore";
import { SavedTandas } from "./SavedTandas";
import { useLibraryWindowStore } from "./libraryWindowStore";
import { isOwnDrag, isOwnWindow } from "./ownWindow";
import { useSavedTandasStore, type LibraryTab } from "./savedTandasStore";
import "./library.css";
import { HideMissingButton, LibraryRepairButton } from "./LibraryRepair";

/** The panel's tabs, in order. */
const TABS: [LibraryTab, string][] = [
  ["tracks", "Tracks"],
  ["tandas", "Tandas"],
];

/**
 * The Playlist Library, on the milonga's left: the DJ's tracks (every
 * track of a milonga opened or dropped into joins it), and its saved
 * tandas. It folds away to a strip, to give the milonga room, and opens
 * again from it; or it pops out into a window of its own (⧉), which it then
 * fills (`isOwnWindow`), with a button back instead of «.
 */
export function LibraryPanel({ id }: { id: string }) {
  const collapsed = usePreferencesStore((s) => s.preferences.libraryCollapsed);
  const change = usePreferencesStore((s) => s.change);
  const tracks = useLibraryStore((s) => s.tracks);
  const error = useLibraryStore((s) => s.error);
  const problem = useLibraryStore((s) => s.problem);
  // A comment or rating that couldn't be kept says why here too.
  const notesError = useNotesStore((s) => s.error);
  const notice = useLibraryStore((s) => s.notice);
  const busy = useLibraryStore((s) => s.busy);
  const visible = useLibraryStore((s) => s.visible);
  const missingShown = useLibraryStore((s) => s.missingShown);
  const tab = useSavedTandasStore((s) => s.tab);
  const saved = useSavedTandasStore((s) => s.tandas);
  const savedError = useSavedTandasStore((s) => s.error);
  const windowError = useLibraryWindowStore((s) => s.error);
  /** A tanda dragged from the milonga is over the library. */
  const tandaOver = useTandaDropStore((s) => s.over);
  // A preview that failed (a file gone): the main window's player bar says
  // so; the library's own window has none.
  const previewError = usePlayerStore((s) => (isOwnWindow() ? s.error : null));
  /** In the library's own window (popped out), not the main window's panel. */
  const own = isOwnWindow();
  /** Files from Finder are being dragged over it. */
  const [dropHover, setDropHover] = useState(false);
  const panel = useRef<HTMLElement>(null);
  /** The button just pressed folds or opens it: the keyboard's place goes to the other one. */
  const { toggle, fold } = useFold(
    collapsed,
    (libraryCollapsed) => void change({ libraryCollapsed }),
  );

  // Listening first, then asking: a change between the two isn't missed.
  useEffect(() => {
    const store = useLibraryStore.getState;
    // The saved tandas' tracks are listed with the library's tags.
    const loadSaved = () => void useSavedTandasStore.getState().load();
    const started = onLibraryChanged(({ added, background }) => {
      void store().changed(added, background);
      loadSaved();
    });
    const stops = [
      listenThenAsk(started, () => void store().load()),
      listenThenAsk(onSavedTandasChanged(loadSaved), loadSaved),
      // The open milonga's files, marked in the list.
      listenThenAsk(
        onMilongaFiles((paths) => store().takeMilongaFiles(paths)),
        () => void store().loadMilongaFiles(),
      ),
      // The filter, as the other window showing the library has it.
      listenThenAsk(
        onLibraryFilter((filter) => store().adoptFilter(filter)),
        () => void store().loadFilter(),
      ),
      // Find BpM, started in either window.
      listenThenAsk(
        onFindBpm((progress) => useBpmStore.getState().take(progress)),
        () => void useBpmStore.getState().load(),
      ),
      // Adding music, started in either window.
      listenThenAsk(
        onAdding((progress) => useImportStore.getState().take(progress)),
        () => void useImportStore.getState().load(),
      ),
      // Looking at its files again (each start, a new tag mapping).
      listenThenAsk(
        onCheck((progress) => useCheckStore.getState().take(progress)),
        () => void useCheckStore.getState().load(),
      ),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);

  // Files and folders dropped from Finder onto it are added (the milonga
  // leaves drops here alone: `OWN_DROP_ATTRIBUTE`).
  useEffect(() => {
    const over = (point: { x: number; y: number }) =>
      panel.current?.contains(document.elementFromPoint(point.x, point.y)) ?? false;
    return listening(
      onFileDrop({
        // Its own drag (in its own window) passing over it isn't a drop to take.
        onOver: (point) => setDropHover(over(point) && !isOwnDrag()),
        onLeave: () => setDropHover(false),
        onDrop: (paths, point) => {
          setDropHover(false);
          // Its own drag let go over itself (in its own window) isn't a drop.
          if (over(point) && !isOwnDrag()) void useLibraryStore.getState().add(paths);
        },
      }),
    );
  }, []);

  /** The keyboard is in the open panel (as far as its own events say). */
  const inside = useRef(false);
  const empty = tracks !== null && tracks.length === 0;
  const emptyNote = useRef<HTMLParagraphElement>(null);

  // The list emptied (its last tracks removed) while the keyboard was in
  // it: the keyboard's place stays in the library, on what says so.
  useEffect(() => {
    if (empty && inside.current && !libraryHasFocus()) emptyNote.current?.focus();
  }, [empty]);

  // After every change on screen too: a focused part that's gone (the
  // list emptied, the panel folded) gives no blur.
  // Only on the Tracks tab: ⌘Z and the Edit menu are the library's undo
  // there (its tracks added and removed); on the Tandas tab, the milonga's.
  // In its own window, Rust follows that window's keyboard instead: its
  // Undo is always the library's there.
  const onTracks = tab === "tracks";
  const tell = (focused: boolean) => {
    if (!own) tellFocus(focused);
  };
  useEffect(() => tell(onTracks && libraryHasFocus()));
  // Popped out (or gone), the main window's panel no longer has the keyboard.
  useEffect(
    () => () => {
      if (!isOwnWindow()) tellFocus(false);
    },
    [],
  );

  const onFocus = () => {
    inside.current = true;
    tell(onTracks);
  };

  /** The keyboard moved: Rust's Edit menu follows (told only of a change). */
  const onBlur = (event: FocusEvent<HTMLElement>) => {
    const to = event.relatedTarget;
    inside.current = to instanceof Node && event.currentTarget.contains(to);
    tell(onTracks && inside.current);
  };

  /** ⌘A anywhere in it (its buttons too) selects its tracks, not the page's text. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.defaultPrevented || !toggleKey(event) || event.shiftKey || event.altKey) return;
    // In a text field (the filter's), its own text.
    if (isTextField(event.target instanceof Element ? event.target : null)) return;
    if (event.key.toLowerCase() !== "a" || tab !== "tracks") return;
    event.preventDefault();
    useLibraryStore.getState().selectAll();
  };

  /** Each tab's count: the Tracks tab's says how many the filter shows. */
  const counts: Record<LibraryTab, string> = {
    tracks:
      tracks === null
        ? ""
        : visible.length === tracks.length
          ? tracks.length.toLocaleString()
          : `${visible.length.toLocaleString()} of ${tracks.length.toLocaleString()}`,
    tandas: saved === null ? "" : saved.length.toLocaleString(),
  };

  if (collapsed && !own) {
    return (
      <FoldStrip
        id={id}
        name="Library"
        icon="📚"
        onOpen={() => fold(false)}
        button={toggle}
        // A tanda dragged from the milonga goes into the library here too.
        dropArea={{ attribute: TANDA_DROP_ATTRIBUTE, over: tandaOver }}
      />
    );
  }

  return (
    <aside
      ref={panel}
      className={classNames("library-panel", (dropHover || tandaOver) && "drop-hover")}
      id={id}
      aria-label="Library"
      {...{ [OWN_DROP_ATTRIBUTE]: "", [OWN_KEYS_ATTRIBUTE]: "", [LIBRARY_ATTRIBUTE]: "" }}
      // A tanda dragged from the milonga goes into the library anywhere in
      // it (beside the milonga: never in its own window).
      {...(own ? {} : { [TANDA_DROP_ATTRIBUTE]: "" })}
      onFocus={onFocus}
      onBlur={onBlur}
      onKeyDown={onKeyDown}
    >
      <div className="library-header">
        <h2>Library</h2>
        {own ? (
          <button
            type="button"
            className="library-dock"
            title="Put the library back in the main window (as closing this window does)"
            onClick={() => void useLibraryWindowStore.getState().dock()}
          >
            ⇤ Back to the main window
          </button>
        ) : (
          <span className="library-header-buttons">
            <button
              type="button"
              className="library-pop-out"
              aria-label="Open the library in its own window"
              title="Open the library in its own window (on another screen, say)"
              onClick={() => void useLibraryWindowStore.getState().popOut()}
            >
              ⧉
            </button>
            <FoldButton
              id={id}
              name="Library"
              side="left"
              onFold={() => fold(true)}
              button={toggle}
            />
          </span>
        )}
      </div>
      <div
        className="library-tabs"
        role="tablist"
        aria-label="Library"
        onKeyDown={(event) => {
          const at = TABS.findIndex(([name]) => name === tab);
          const to = tabKeyTarget(event, at, TABS.length);
          if (to === null) return;
          event.preventDefault();
          useSavedTandasStore.getState().showTab(TABS[to][0]);
          document.getElementById(`${id}-${TABS[to][0]}-tab`)?.focus();
        }}
      >
        {TABS.map(([name, label]) => (
          <button
            key={name}
            type="button"
            role="tab"
            id={`${id}-${name}-tab`}
            aria-selected={tab === name}
            tabIndex={tab === name ? 0 : -1}
            aria-controls={`${id}-${name}`}
            onClick={() => useSavedTandasStore.getState().showTab(name)}
          >
            {label} <span className="library-count">{counts[name]}</span>
          </button>
        ))}
      </div>
      {(error ?? notesError ?? savedError ?? windowError ?? previewError ?? problem) && (
        <p className="library-error" role="alert">
          {error ?? notesError ?? savedError ?? windowError ?? previewError ?? problem}
        </p>
      )}
      {tab === "tracks" ? (
        <div
          className="library-tab"
          role="tabpanel"
          id={`${id}-tracks`}
          aria-labelledby={`${id}-tracks-tab`}
        >
          <div className="library-tab-header library-tab-actions">
            <div className="library-actions">
              <LibraryRepairButton />
              <HideMissingButton />
              <AddButtons busy={busy} />
            </div>
          </div>
          <CheckStatus />
          <ImportStatus />
          <FindBpmStatus />
          <p className="library-notice" role="status">
            {notice}
          </p>
          {tracks !== null && tracks.length > 0 && <FilterBar />}
          {tracks === null ? null : tracks.length === 0 ? (
            <p className="library-empty" ref={emptyNote} tabIndex={-1}>
              No tracks yet. Drop files or folders here, or add a folder. The tracks of a milonga
              you open, or drop tracks into, appear here too.
            </p>
          ) : visible.length === 0 ? (
            <p className="library-empty">
              {missingShown === 0
                ? "No tracks match the filter."
                : missingShown === tracks.length
                  ? "Every track is missing, and hidden."
                  : "The tracks the filter shows are missing, and hidden."}
            </p>
          ) : (
            <LibraryTracks tracks={visible} />
          )}
        </div>
      ) : (
        <div
          className="library-tab"
          role="tabpanel"
          id={`${id}-tandas`}
          aria-labelledby={`${id}-tandas-tab`}
        >
          <SavedTandas />
        </div>
      )}
    </aside>
  );
}

/**
 * Adding music (the owner's, 2026-12-26): on the Mac, "Add Music", one
 * Open panel choosing folders and tracks together; elsewhere, where the
 * system's dialog chooses one or the other, "Add Folder" and "Add Tracks".
 */
function AddButtons({ busy }: { busy: boolean }) {
  const store = useLibraryStore.getState();
  if (MAC) {
    return (
      <button
        type="button"
        className="library-add"
        disabled={busy}
        aria-busy={busy}
        title="Choose entire folders, folders with subfolders, or individual tracks to add to the library"
        onClick={() => void store.addMusic()}
      >
        Add Music
      </button>
    );
  }
  return (
    <>
      <button
        type="button"
        className="library-add"
        disabled={busy}
        aria-busy={busy}
        title="Choose folders to add to the library, with or without their subfolders"
        onClick={() => void store.addFolders()}
      >
        Add Folder
      </button>
      <button
        type="button"
        className="library-add"
        disabled={busy}
        aria-busy={busy}
        title="Choose tracks to add to the library"
        onClick={() => void store.addTracks()}
      >
        Add Tracks
      </button>
    </>
  );
}
