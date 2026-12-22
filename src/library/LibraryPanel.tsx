import { useEffect, useRef, useState, type FocusEvent, type KeyboardEvent } from "react";
import { onFileDrop } from "../ipc/fileDrop";
import { onLibraryChanged } from "../ipc/library";
import { classNames } from "../shared/classNames";
import { OWN_DROP_ATTRIBUTE, OWN_KEYS_ATTRIBUTE } from "../shared/ownArea";
import { usePreferencesStore } from "../settings/preferencesStore";
import { listening } from "../shared/listening";
import { ColumnPicker } from "./ColumnPicker";
import { FilterBar } from "./FilterBar";
import { LibraryTracks } from "./LibraryTracks";
import { libraryHasFocus, LIBRARY_ATTRIBUTE, tellFocus } from "./focus";
import { toggleKey } from "../shared/platform";
import { isTextField } from "../shared/textField";
import { useLibraryStore } from "./libraryStore";
import "./library.css";

/**
 * The Playlist Library, on the milonga's left: the DJ's tracks (every
 * track of a milonga opened or dropped into joins it). It folds away to a
 * strip, to give the milonga room, and opens again from it.
 */
export function LibraryPanel({ id }: { id: string }) {
  const collapsed = usePreferencesStore((s) => s.preferences.libraryCollapsed);
  const change = usePreferencesStore((s) => s.change);
  const tracks = useLibraryStore((s) => s.tracks);
  const error = useLibraryStore((s) => s.error);
  const problem = useLibraryStore((s) => s.problem);
  const notice = useLibraryStore((s) => s.notice);
  const busy = useLibraryStore((s) => s.busy);
  const visible = useLibraryStore((s) => s.visible);
  /** Files from Finder are being dragged over it. */
  const [dropHover, setDropHover] = useState(false);
  const panel = useRef<HTMLElement>(null);
  /** The button just pressed folds or opens it: the keyboard's place goes to the other one. */
  const toggled = useRef(false);
  const toggle = useRef<HTMLButtonElement>(null);

  // Listening first, then asking: a change between the two isn't missed.
  useEffect(() => {
    const store = useLibraryStore.getState;
    const started = onLibraryChanged(({ added }) => void store().changed(added));
    const load = () => void store().load();
    void started.then(load, load);
    return listening(started);
  }, []);

  // Files and folders dropped from Finder onto it are added (the milonga
  // leaves drops here alone: `OWN_DROP_ATTRIBUTE`).
  useEffect(() => {
    const over = (point: { x: number; y: number }) =>
      panel.current?.contains(document.elementFromPoint(point.x, point.y)) ?? false;
    return listening(
      onFileDrop({
        onOver: (point) => setDropHover(over(point)),
        onLeave: () => setDropHover(false),
        onDrop: (paths, point) => {
          setDropHover(false);
          if (over(point)) void useLibraryStore.getState().add(paths);
        },
      }),
    );
  }, []);

  useEffect(() => {
    if (!toggled.current) return;
    toggled.current = false;
    toggle.current?.focus();
  }, [collapsed]);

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
  useEffect(() => tellFocus(libraryHasFocus()));

  const onFocus = () => {
    inside.current = true;
    tellFocus(true);
  };

  /** The keyboard moved: Rust's Edit menu follows (told only of a change). */
  const onBlur = (event: FocusEvent<HTMLElement>) => {
    const to = event.relatedTarget;
    inside.current = to instanceof Node && event.currentTarget.contains(to);
    tellFocus(inside.current);
  };

  /** ⌘A anywhere in it (its buttons too) selects its tracks, not the page's text. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.defaultPrevented || !toggleKey(event) || event.shiftKey || event.altKey) return;
    // In a text field (the filter's), its own text.
    if (isTextField(event.target instanceof Element ? event.target : null)) return;
    if (event.key.toLowerCase() !== "a") return;
    event.preventDefault();
    useLibraryStore.getState().selectAll();
  };

  const fold = (libraryCollapsed: boolean) => {
    toggled.current = true;
    void change({ libraryCollapsed });
  };

  if (collapsed) {
    return (
      <aside className="library-panel collapsed" id={id} aria-label="Library">
        <button
          ref={toggle}
          type="button"
          className="library-open"
          aria-expanded={false}
          aria-controls={id}
          aria-label="Show the library"
          title="Show the library"
          onClick={() => fold(false)}
        >
          <span aria-hidden="true">📚</span> Library
        </button>
      </aside>
    );
  }

  return (
    <aside
      ref={panel}
      className={classNames("library-panel", dropHover && "drop-hover")}
      id={id}
      aria-label="Library"
      {...{ [OWN_DROP_ATTRIBUTE]: "", [OWN_KEYS_ATTRIBUTE]: "", [LIBRARY_ATTRIBUTE]: "" }}
      onFocus={onFocus}
      onBlur={onBlur}
      onKeyDown={onKeyDown}
    >
      <div className="library-header">
        <h2>Library</h2>
        <button
          ref={toggle}
          type="button"
          className="library-fold"
          aria-expanded={true}
          aria-controls={id}
          aria-label="Hide the library"
          title="Hide the library, to give the milonga room"
          onClick={() => fold(true)}
        >
          «
        </button>
      </div>
      <div className="library-tab-header">
        <h3 className="library-tab-title">
          Tracks{" "}
          {tracks !== null && (
            <span className="library-count">
              {visible.length === tracks.length
                ? tracks.length.toLocaleString()
                : `${visible.length.toLocaleString()} of ${tracks.length.toLocaleString()}`}
            </span>
          )}
        </h3>
        <div className="library-actions">
          <ColumnPicker />
          <button
            type="button"
            className="library-add"
            disabled={busy}
            aria-busy={busy}
            title="Add folders of tracks, with their subfolders (or drop files and folders here)"
            onClick={() => void useLibraryStore.getState().addFolders()}
          >
            Add Folder…
          </button>
        </div>
      </div>
      <p className="library-notice" role="status">
        {notice}
      </p>
      {(error ?? problem) && (
        <p className="library-error" role="alert">
          {error ?? problem}
        </p>
      )}
      {tracks !== null && tracks.length > 0 && <FilterBar />}
      {tracks === null ? null : tracks.length === 0 ? (
        <p className="library-empty" ref={emptyNote} tabIndex={-1}>
          No tracks yet. Drop files or folders here, or add a folder. The tracks of a milonga you
          open, or drop tracks into, appear here too.
        </p>
      ) : visible.length === 0 ? (
        <p className="library-empty">No tracks match the filter.</p>
      ) : (
        <LibraryTracks tracks={visible} />
      )}
    </aside>
  );
}
