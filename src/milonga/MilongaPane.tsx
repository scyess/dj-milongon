import { useEffect, useState } from "react";
import { onFileDrop } from "../ipc/tracks";
import { useMilongaStore } from "./milongaStore";
import { TrackList } from "./TrackList";
import "./milonga.css";

/**
 * The milonga: the whole main window. Tracks arrive by dragging files or
 * folders from Finder onto the window.
 */
export function MilongaPane() {
  const tracks = useMilongaStore((s) => s.tracks);
  const reading = useMilongaStore((s) => s.reading);
  const notice = useMilongaStore((s) => s.notice);
  const error = useMilongaStore((s) => s.error);
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    // Subscribing is async, so the component may unmount before it finishes;
    // `cancelled` makes sure we still unsubscribe in that case.
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onFileDrop({
      onEnter: () => setDragging(true),
      onLeave: () => setDragging(false),
      onDrop: (paths) => {
        setDragging(false);
        void useMilongaStore.getState().addPaths(paths);
      },
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const count = `${tracks.length} ${tracks.length === 1 ? "track" : "tracks"}`;

  return (
    <section className={`pane milonga-pane${dragging ? " dragging" : ""}`} aria-label="Milonga">
      <div className="milonga-header">
        <h2>Milonga</h2>
        <span role="status">{reading ? "Reading tracks…" : count}</span>
        {notice && <span className="milonga-notice">{notice}</span>}
      </div>
      {error && (
        <p className="milonga-error" role="alert">
          {error}
        </p>
      )}

      {tracks.length === 0 ? (
        <p className="drop-hint">Drag tracks or folders from Finder here.</p>
      ) : (
        <TrackList tracks={tracks} />
      )}

      {dragging && (
        <div className="drop-overlay" aria-hidden="true">
          Drop to add to the milonga
        </div>
      )}
    </section>
  );
}
