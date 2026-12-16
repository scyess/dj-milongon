import { memo, useEffect, useId, useMemo, useRef, useState } from "react";
import type { CortinaColumn } from "../../ipc/bindings/CortinaColumn";
import type { CortinaSort } from "../../ipc/bindings/CortinaSort";
import type { Track } from "../../ipc/bindings/Track";
import { PreviewButton } from "../../player/PreviewButton";
import { usePreferencesStore } from "../../settings/preferencesStore";
import { formatDuration } from "../../shared/duration";
import { useCortinaFolderStore } from "../cortinaFolderStore";
import { useMilongaStore } from "../milongaStore";
import { nextSort, sortCortinas } from "./cortinaSort";
import { ListResizer } from "./ListResizer";

/** A track's name for buttons: its title, and its artist when it has one. */
function trackName(track: Track): string {
  return track.orchestra ? `${track.title} by ${track.orchestra}` : track.title;
}

/**
 * The cortina folder's files (set in Settings), to fill this slot from:
 * 🎧 previews one, "Use" puts it in the slot (as dragging it from Finder
 * would). The folder is read once and kept (see `useCortinaFolderStore`);
 * ↻ Refresh reads it again, for files added in Finder. The column headers
 * sort it (saved for the app; a new folder clears it), and the strip under
 * it sets its height, for the app (`ListResizer`).
 */
export function CortinaPicker({ slot, current }: { slot: number; current: string | null }) {
  const folderSetting = usePreferencesStore((s) => s.preferences.cortinaFolder ?? null);
  const { folder, listing, reading, error, load } = useCortinaFolderStore();
  const headingId = useId();
  const listId = useId();
  const list = useRef<HTMLUListElement>(null);
  const savedHeight = usePreferencesStore((s) => s.preferences.cortinaListHeight ?? null);
  /** The list's height while its strip is dragged. */
  const [draggedHeight, setDraggedHeight] = useState<number | null>(null);
  const height = draggedHeight ?? savedHeight;
  // By its parts: each answer from Rust is a new object, and a new `sort`
  // would re-sort the list (and redraw its rows) on any other setting's save.
  const sortBy = usePreferencesStore((s) => s.preferences.cortinaSort?.by ?? null);
  const descending = usePreferencesStore((s) => s.preferences.cortinaSort?.descending ?? false);
  const sort = useMemo(
    (): CortinaSort | null => (sortBy ? { by: sortBy, descending } : null),
    [sortBy, descending],
  );
  const changePreferences = usePreferencesStore((s) => s.change);

  useEffect(() => {
    void load(folderSetting);
  }, [folderSetting, load]);

  // Until the folder now chosen is listed, nothing can be picked.
  const shown = folder === folderSetting ? listing : null;
  const sorted = useMemo(() => sortCortinas(shown?.tracks ?? [], sort), [shown, sort]);
  let body;
  if (error && folder === folderSetting) {
    body = (
      <p className="panel-error" role="alert">
        {error}
      </p>
    );
  } else if (!shown) {
    body = <p className="panel-hint">Reading the cortina folder…</p>;
  } else if (!shown.folder) {
    body = (
      <p className="panel-hint">
        Choose a cortina folder in Settings (DJ Milongón → Settings…) to pick cortinas here.
      </p>
    );
  } else if (shown.missing) {
    body = <p className="panel-warning">The cortina folder isn't there: {shown.folder}</p>;
  } else if (shown.error) {
    body = (
      <p className="panel-warning" role="alert">
        Can't read the cortina folder: {shown.error}
      </p>
    );
  } else if (shown.tracks.length === 0) {
    body = <p className="panel-hint">No audio files in {shown.folder}.</p>;
  } else {
    body = (
      <div className="cortina-picker-columns">
        <SortHeader
          column="title"
          label="Title"
          list={listId}
          sort={sort}
          onSort={(next) => void changePreferences({ cortinaSort: next })}
        />
        <SortHeader
          column="time"
          label="Time"
          list={listId}
          sort={sort}
          onSort={(next) => void changePreferences({ cortinaSort: next })}
        />
      </div>
    );
    body = (
      <>
        {body}
        <ul
          className="cortina-picker"
          aria-labelledby={headingId}
          id={listId}
          ref={list}
          // Its own height once the DJ has set one; otherwise up to 40% of
          // the window, shorter for a short folder (milonga.css).
          style={height === null ? undefined : { height, maxHeight: "none" }}
        >
          <CortinaRows tracks={sorted} current={current} slot={slot} />
        </ul>
      </>
    );
    body = (
      <>
        {body}
        <ListResizer list={list} height={height} onDrag={setDraggedHeight} controls={listId} />
      </>
    );
  }

  return (
    <section className="cortina-picker-section" aria-labelledby={headingId}>
      <div className="cortina-picker-heading">
        <h4 id={headingId} className="panel-field-label">
          From the cortina folder
        </h4>
        {folderSetting && (
          <button
            type="button"
            onClick={() => void load(folderSetting, true)}
            disabled={reading}
            title="Read the cortina folder again, for files added in Finder"
          >
            ↻ Refresh
          </button>
        )}
      </div>
      {body}
    </section>
  );
}

/**
 * The folder's files, one row each. Memoized: dragging the strip under the
 * list re-renders the picker on every move, and the rows don't change.
 */
const CortinaRows = memo(function CortinaRows({
  tracks,
  current,
  slot,
}: {
  tracks: Track[];
  current: string | null;
  slot: number;
}) {
  const use = (path: string) => useMilongaStore.getState().drop([path], { kind: "cortina", slot });
  return (
    <>
      {tracks.map((track) => {
        const inSlot = track.path === current;
        const name = trackName(track);
        return (
          <li
            key={track.path}
            className={inSlot ? "in-slot" : undefined}
            aria-current={inSlot || undefined}
            title={track.path}
          >
            <span className="cortina-picker-name">
              <span className="cortina-picker-title">{track.title}</span>
              {track.orchestra && <span className="cortina-picker-artist">{track.orchestra}</span>}
            </span>
            <span className="cortina-picker-time">{formatDuration(track.durationMs)}</span>
            <PreviewButton path={track.path} name={name} />
            <button
              type="button"
              onClick={() => void use(track.path)}
              disabled={inSlot}
              aria-label={inSlot ? `${name} is selected` : `Use ${name}`}
              title={inSlot ? "In this slot" : "Put it in this slot"}
              className="cortina-use"
            >
              {inSlot ? "✅" : "Use"}
            </button>
          </li>
        );
      })}
    </>
  );
});

/**
 * A column header over the cortina list: click it to sort by it, ascending,
 * then descending, then back to the folder's own order (one column at a
 * time). ▲ or ▼ shows the sorted one.
 */
function SortHeader({
  column,
  label,
  list,
  sort,
  onSort,
}: {
  column: CortinaColumn;
  label: string;
  /** The list's id. */
  list: string;
  sort: CortinaSort | null;
  onSort: (next: CortinaSort | null) => void;
}) {
  const sorted = sort?.by === column ? sort : null;
  const next = nextSort(sort, column);
  const then = next === null ? "the folder's order" : next.descending ? "descending" : "ascending";
  return (
    <button
      type="button"
      className={`cortina-sort cortina-sort-${column}${sorted ? " sorted" : ""}`}
      // Its name says how it sorts now (no aria-pressed: it has three steps).
      aria-label={`${label}${sorted ? (sorted.descending ? ", descending" : ", ascending") : ""}`}
      aria-controls={list}
      title={`Sort: ${then}`}
      onClick={() => onSort(next)}
    >
      {label}
      {sorted && <span aria-hidden="true">{sorted.descending ? " ▼" : " ▲"}</span>}
    </button>
  );
}
