import { useEffect, useRef } from "react";
import { onLibraryChanged } from "../ipc/library";
import { usePreferencesStore } from "../settings/preferencesStore";
import { listening } from "../shared/listening";
import { LibraryTracks } from "./LibraryTracks";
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

  useEffect(() => {
    if (!toggled.current) return;
    toggled.current = false;
    toggle.current?.focus();
  }, [collapsed]);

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
    <aside className="library-panel" id={id} aria-label="Library">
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
      <h3 className="library-tab-title">
        Tracks {tracks !== null && <span className="library-count">{tracks.length}</span>}
      </h3>
      <p className="library-notice" role="status">
        {notice}
      </p>
      {(error ?? problem) && (
        <p className="library-error" role="alert">
          {error ?? problem}
        </p>
      )}
      {tracks === null ? null : tracks.length === 0 ? (
        <p className="library-empty">
          No tracks yet. The tracks of a milonga you open, or drop tracks into, appear here.
        </p>
      ) : (
        <LibraryTracks tracks={tracks} />
      )}
    </aside>
  );
}
