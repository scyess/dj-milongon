import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { classNames } from "../shared/classNames";
import { clickMode } from "../shared/clickMode";
import { toggleKey } from "../shared/platform";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
import { useLibraryStore } from "./libraryStore";
import { RowDragLabel } from "./RowDragLabel";
import { useRowDrag } from "./useRowDrag";
import { formatDuration } from "../shared/duration";
import { useSize } from "../shared/useSize";
import "../shared/trackCells.css";

/** Every row's height, in CSS pixels (library.css sets it): only the rows in view are made. */
export const ROW_HEIGHT = 26;
/** Rows made beyond those in view, above and below, so scrolling shows no gap. */
const OVERSCAN = 12;
/** The height assumed before it's known (and in the tests). */
const UNKNOWN_HEIGHT = 800;

/**
 * The rows to make, `first` up to (not including) `last`, for a list
 * scrolled to `top`, `height` high: below the header row, which scrolls
 * with them (until it sticks).
 */
export function rowsInView(
  count: number,
  top: number,
  height: number,
): { first: number; last: number } {
  const below = Math.max(0, top - ROW_HEIGHT);
  const last = Math.min(count, Math.ceil((below + height) / ROW_HEIGHT) + OVERSCAN);
  // Scrolled past the end (the list just got shorter: a filter): no rows,
  // never a spacer taller than the list.
  const first = Math.min(Math.max(0, Math.floor(below / ROW_HEIGHT) - OVERSCAN), last);
  return { first, last };
}

const COLUMNS = 7;

/** A row's id, by its place in the whole list (for `aria-activedescendant`). */
const rowId = (list: string, index: number) => `${list}-row-${index}`;

/**
 * Scrolls `scroller` just enough to show row `index` (below the header,
 * which stays on top).
 */
function reveal(scroller: HTMLElement, index: number) {
  const top = (index + 1) * ROW_HEIGHT;
  if (top - ROW_HEIGHT < scroller.scrollTop) scroller.scrollTop = top - ROW_HEIGHT;
  else if (top + ROW_HEIGHT > scroller.scrollTop + scroller.clientHeight) {
    scroller.scrollTop = top + ROW_HEIGHT - scroller.clientHeight;
  }
}

/**
 * The Tracks tab's list: a table that makes only the rows in view (20,000
 * rows would be slow to make all at once), with spacers standing for the
 * rest so the scroll bar is true. Rows are selected as a tanda's are
 * (click, ⌘-click, Shift-click; the arrow keys, Shift to extend; ⌘A), and
 * Delete removes them.
 */
export function LibraryTracks({ tracks }: { tracks: LibraryTrack[] }) {
  const scroller = useRef<HTMLDivElement>(null);
  const height = useSize(scroller).height || UNKNOWN_HEIGHT;
  const [top, setTop] = useState(0);
  const { first, last } = rowsInView(tracks.length, top, height);
  const selected = useLibraryStore((s) => s.selected);
  const cursor = useLibraryStore((s) => s.cursor);
  const list = useId();
  const { press, endsDrag } = useRowDrag();
  // Kept between renders: scrolling makes it again at every frame.
  const isSelected = useMemo(() => new Set(selected), [selected]);
  const cursorIndex = useMemo(
    () => (cursor === null ? -1 : tracks.findIndex((track) => track.path === cursor)),
    [tracks, cursor],
  );
  /** Counts the keys that move the cursor: each brings it into view. */
  const [moves, setMoves] = useState(0);
  // Another filter: back to the top of what it shows (the scroll event
  // that follows sets `top`).
  const filter = useLibraryStore((s) => s.filter);
  useEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [filter]);

  /** The moving keys already brought into view (a change from elsewhere isn't). */
  const revealed = useRef(0);

  useEffect(() => {
    if (moves === revealed.current) return;
    revealed.current = moves;
    if (cursorIndex >= 0 && scroller.current) reveal(scroller.current, cursorIndex);
  }, [moves, cursorIndex]);

  const onKeyDown = (event: KeyboardEvent<HTMLTableElement>) => {
    // Taken already (Escape ending a drag).
    if (event.defaultPrevented) return;
    const store = useLibraryStore.getState();
    const key = event.key;
    if (key === "ArrowDown" || key === "ArrowUp") {
      setMoves((n) => n + 1);
      store.move(key === "ArrowDown" ? 1 : -1, event.shiftKey);
    } else if ((key === "Home" || key === "End") && tracks.length > 0) {
      setMoves((n) => n + 1);
      store.click(
        tracks[key === "Home" ? 0 : tracks.length - 1].path,
        event.shiftKey ? "range" : "only",
      );
    } else if (key.toLowerCase() === "a" && toggleKey(event) && !event.shiftKey && !event.altKey) {
      store.selectAll();
    } else if (key === " " && cursorIndex >= 0) {
      // Space: 🎧 for the keyboard's row (the buttons aren't Tab stops).
      const track = tracks[cursorIndex];
      if (track.missing) return;
      const player = usePlayerStore.getState();
      void (player.preview?.path === track.path
        ? player.previewStop()
        : player.previewTrack(track.path));
    } else if (key === "Delete" || key === "Backspace") {
      void store.removeSelected();
    } else if (key === "Escape" && selected.length > 0) {
      store.clearSelection();
    } else {
      return;
    }
    event.preventDefault();
  };

  return (
    <div
      className="library-scroll"
      ref={scroller}
      onScroll={(event) => setTop(event.currentTarget.scrollTop)}
    >
      <table
        className="library-tracks"
        role="grid"
        aria-label="Tracks"
        aria-multiselectable="true"
        aria-rowcount={tracks.length + 1}
        aria-activedescendant={
          cursorIndex >= first && cursorIndex < last ? rowId(list, cursorIndex) : undefined
        }
        // The keyboard's place: the arrow keys, ⌘A, Delete.
        tabIndex={0}
        onKeyDown={onKeyDown}
      >
        <thead>
          <tr aria-rowindex={1}>
            <th className="col-title">Title</th>
            <th className="col-orchestra">Orchestra</th>
            <th className="col-singer">Singer</th>
            <th className="col-year">Year</th>
            <th className="col-genre">Genre</th>
            <th className="col-duration">Time</th>
            <th className="col-actions">
              <span className="visually-hidden">Preview</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {first > 0 && <Spacer rows={first} />}
          {tracks.slice(first, last).map((track, i) => {
            const index = first + i;
            const chosen = isSelected.has(track.path);
            return (
              <tr
                key={track.path}
                id={rowId(list, index)}
                aria-rowindex={index + 2}
                aria-selected={chosen}
                className={classNames(
                  index % 2 === 1 && "row-alt",
                  track.missing && "track-missing",
                  chosen && "selected",
                  index === cursorIndex && "cursor",
                )}
                title={track.missing ? `File not found: ${track.path}` : track.path}
                // Pressed and moved: dragged into the milonga, as from Finder.
                onPointerDown={press(track)}
                onClick={(event) => {
                  // The click a drag ends with isn't one.
                  if (endsDrag()) return;
                  const mode = clickMode(event);
                  if (mode) useLibraryStore.getState().click(track.path, mode);
                }}
              >
                <td className="col-title">
                  <span className="title-cell">
                    <span className="title-text">{track.title}</span>
                    {track.missing && <span className="badge-missing">missing</span>}
                  </span>
                </td>
                <td className="col-orchestra">{track.orchestra}</td>
                <td className="col-singer">{track.singer}</td>
                <td className="col-year">{track.year}</td>
                <td className="col-genre">{track.genre}</td>
                <td className="col-duration">{formatDuration(track.durationMs)}</td>
                <td className="col-actions">
                  <PreviewButton
                    className="preview-button"
                    path={track.path}
                    name={track.title}
                    disabled={track.missing}
                    // One Tab stop for the list: Space previews its row.
                    tabIndex={-1}
                  />
                </td>
              </tr>
            );
          })}
          {last < tracks.length && <Spacer rows={tracks.length - last} />}
        </tbody>
      </table>
      <RowDragLabel />
    </div>
  );
}

/** Stands for `rows` rows not made. */
function Spacer({ rows }: { rows: number }) {
  return (
    <tr className="library-spacer" aria-hidden="true" style={{ height: rows * ROW_HEIGHT }}>
      <td colSpan={COLUMNS} />
    </tr>
  );
}
