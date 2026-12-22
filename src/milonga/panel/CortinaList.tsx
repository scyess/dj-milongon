import { memo, useId, useMemo, useRef, useState } from "react";
import type { CortinaColumn } from "../../ipc/bindings/CortinaColumn";
import { SortMark } from "../../shared/SortMark";
import { sortWord, type Sort } from "../../shared/sort";
import type { Track } from "../../ipc/bindings/Track";
import { PreviewButton } from "../../player/PreviewButton";
import { usePreferencesStore } from "../../settings/preferencesStore";
import { formatDuration } from "../../shared/duration";
import { useMilongaStore } from "../milongaStore";
import { nextSort, sortCortinas } from "./cortinaSort";
import { ListResizer } from "./ListResizer";

/** A track's name for buttons: its title, and its artist when it has one. */
function trackName(track: Track): string {
  return track.orchestra ? `${track.title} by ${track.orchestra}` : track.title;
}

/**
 * The cortina folder's files to pick from: column headers that sort them
 * (saved for the app; a new folder clears it), the rows, and the strip
 * under them that sets the list's height (for the app: `ListResizer`).
 */
export function CortinaList({
  tracks,
  current,
  slot,
  labelledBy,
}: {
  tracks: Track[];
  /** The file in the slot, if any. */
  current: string | null;
  slot: number;
  /** The heading that names the list. */
  labelledBy: string;
}) {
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
    (): Sort<CortinaColumn> | null => (sortBy ? { by: sortBy, descending } : null),
    [sortBy, descending],
  );
  const sorted = useMemo(() => sortCortinas(tracks, sort), [tracks, sort]);
  const change = usePreferencesStore((s) => s.change);
  const onSort = (next: Sort<CortinaColumn> | null) => void change({ cortinaSort: next });

  return (
    <>
      <div className="cortina-picker-columns">
        <SortHeader column="title" label="Title" list={listId} sort={sort} onSort={onSort} />
        <SortHeader column="time" label="Time" list={listId} sort={sort} onSort={onSort} />
      </div>
      <ul
        className="cortina-picker"
        aria-labelledby={labelledBy}
        id={listId}
        ref={list}
        // Its own height once the DJ has set one; otherwise up to 40% of
        // the window, shorter for a short folder (milonga.css).
        style={height === null ? undefined : { height, maxHeight: "none" }}
      >
        <CortinaRows tracks={sorted} current={current} slot={slot} />
      </ul>
      <ListResizer list={list} height={height} onDrag={setDraggedHeight} controls={listId} />
    </>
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
  sort: Sort<CortinaColumn> | null;
  onSort: (next: Sort<CortinaColumn> | null) => void;
}) {
  const word = sortWord(sort, column);
  const next = nextSort(sort, column);
  const then = next === null ? "the folder's order" : next.descending ? "descending" : "ascending";
  return (
    <button
      type="button"
      className={`cortina-sort cortina-sort-${column}${word ? " sorted" : ""}`}
      // Its name says how it sorts now (no aria-pressed: it has three steps;
      // no aria-sort: it isn't a table's column header).
      aria-label={`${label}${word ? `, ${word}` : ""}`}
      aria-controls={list}
      title={`Sort: ${then}`}
      onClick={() => onSort(next)}
    >
      {label}
      <SortMark word={word} />
    </button>
  );
}
