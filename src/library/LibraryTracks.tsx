import {
  closestCenter,
  DndContext,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
  type Announcements,
  type DragEndEvent,
  type UniqueIdentifier,
} from "@dnd-kit/core";
import {
  horizontalListSortingStrategy,
  SortableContext,
  sortableKeyboardCoordinates,
} from "@dnd-kit/sortable";
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { usePreferencesStore } from "../settings/preferencesStore";
import { moveOnto } from "../shared/arrays";
import { SIDEWAYS_SCROLL, sidewaysOnly } from "../shared/columnDrag";
import { useWidthVariables } from "../shared/columnSet";
import { nextSort, sortWord } from "../shared/sort";
import { TrackColumnHeader } from "../shared/TrackColumnHeader";
import { COLUMNS, isColumn } from "../shared/trackColumns";
import { LIBRARY_COLUMNS } from "./columns";
import { useColumnMenu } from "../shared/ColumnMenu";
import { sortable, type LibrarySort } from "./sort";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { classNames } from "../shared/classNames";
import { genreLooks } from "../shared/genreColors";
import { clickMode } from "../shared/clickMode";
import { MAC, toggleKey } from "../shared/platform";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
import { useLibraryStore } from "./libraryStore";
import { RowDragLabel } from "./RowDragLabel";
import { useTrackMenu } from "./trackMenu";
import { tracksDrag, useRowDrag } from "./useRowDrag";
import { ExtraCell } from "../notes/ExtraCell";
import { formatDuration } from "../shared/duration";
import { useSize } from "../shared/useSize";
import "../shared/trackCells.css";
import { LibraryRowRepair } from "./LibraryRepair";
import { CellEditor, editable } from "./CellEditor";
import { checking, useCheckStore } from "./checkStore";
import { checkFirst } from "../ipc/library";

/** Every row's height, in CSS pixels (library.css sets it): only the rows in view are made. */
export const ROW_HEIGHT = 26;
/** Rows made beyond those in view, above and below, so scrolling shows no gap. */
const OVERSCAN = 12;
/** The height assumed before it's known (and in the tests). */
const UNKNOWN_HEIGHT = 800;

/** Moving a column by its header: a few pixels first, so a click sorts. */
const POINTER_OPTIONS = { activationConstraint: { distance: 5 } };
/** Space picks a column up (and drops it); Enter sorts by it. */
const KEYBOARD_OPTIONS = {
  coordinateGetter: sortableKeyboardCoordinates,
  keyboardCodes: { start: ["Space"], cancel: ["Escape"], end: ["Space", "Enter"] },
};

/** What a screen reader hears as a column moves: its name, not its id. */
const named = (id: UniqueIdentifier | undefined) =>
  isColumn(id) ? COLUMNS[id].label : String(id ?? "");
const COLUMN_ANNOUNCEMENTS: Announcements = {
  onDragStart: ({ active }) => `Picked up the ${named(active.id)} column.`,
  onDragOver: ({ active, over }) =>
    over ? `The ${named(active.id)} column is over ${named(over.id)}.` : "",
  onDragEnd: ({ active, over }) =>
    over && over.id !== active.id
      ? `The ${named(active.id)} column moved to where ${named(over.id)} was.`
      : `The ${named(active.id)} column stayed where it was.`,
  onDragCancel: ({ active }) => `Moving the ${named(active.id)} column was cancelled.`,
};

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
  const trackMenu = useTrackMenu();
  const columnMenu = useColumnMenu(LIBRARY_COLUMNS, "Library columns");
  const scroller = useRef<HTMLDivElement>(null);
  const height = useSize(scroller).height || UNKNOWN_HEIGHT;
  const [top, setTop] = useState(0);
  const { first, last } = rowsInView(tracks.length, top, height);
  // While the library's files are looked at again: the rows in view first
  // (told once the list rests a moment).
  const lookingNow = useCheckStore((s) => checking(s.progress));
  useEffect(() => {
    if (!lookingNow) return;
    const paths = tracks.slice(first, last).map((track) => track.path);
    const timer = setTimeout(() => {
      checkFirst(paths).catch((err: unknown) =>
        console.error("The rows in view couldn't be told:", err),
      );
    }, 150);
    return () => clearTimeout(timer);
  }, [lookingNow, tracks, first, last]);
  const selected = useLibraryStore((s) => s.selected);
  const cursor = useLibraryStore((s) => s.cursor);
  const inMilonga = useLibraryStore((s) => s.inMilonga);
  const list = useId();
  const { press, endsDrag } = useRowDrag();
  const columns = usePreferencesStore((s) => s.preferences.libraryColumns);
  const sensors = useSensors(
    useSensor(PointerSensor, POINTER_OPTIONS),
    useSensor(KeyboardSensor, KEYBOARD_OPTIONS),
  );
  // By its parts: each answer from Rust is a new object, which would redraw
  // every header at any other setting's save.
  const sortBy = usePreferencesStore((s) => s.preferences.librarySort?.by ?? null);
  const descending = usePreferencesStore((s) => s.preferences.librarySort?.descending ?? false);
  const sort = useMemo(
    (): LibrarySort | null => (sortBy ? { by: sortBy, descending } : null),
    [sortBy, descending],
  );
  const table = useRef<HTMLTableElement>(null);
  useWidthVariables(table, LIBRARY_COLUMNS);

  /** A header dropped on another: its column moves there. */
  const moveColumn = ({ active, over }: DragEndEvent) => {
    if (!isColumn(active.id) || (over && !isColumn(over.id))) return;
    const next = moveOnto(columns, active.id, over ? (over.id as TrackColumn) : null);
    if (next) void usePreferencesStore.getState().change({ libraryColumns: [...next] });
  };
  // Kept between renders: scrolling makes it again at every frame.
  const isSelected = useMemo(() => new Set(selected), [selected]);
  /** The selected tracks, in the list's order. */
  const inListOrder = () =>
    tracks.filter((track) => isSelected.has(track.path)).map((track) => track.path);
  /** ➡ on `track`'s row: the selected tracks if it's one of them, else its own (as a drag). */
  const sendFrom = (track: LibraryTrack, at: { x: number; y: number }) =>
    void useLibraryStore
      .getState()
      .send(isSelected.has(track.path) ? inListOrder() : [track.path], at);
  /** The cell a double-click is editing (milestone 21, item 5), if any. */
  const [editing, setEditing] = useState<{ path: string; column: TrackColumn } | null>(null);
  const stopEditing = (refocus: boolean) => {
    setEditing(null);
    // The keyboard back in the list, on its row (not if a click took it elsewhere).
    if (refocus) table.current?.focus({ preventScroll: true });
  };
  // Each genre's color (Settings'), worked out once for the list.
  const genreColors = usePreferencesStore((s) => s.preferences.genreColors);
  const lookOf = useMemo(() => genreLooks(genreColors), [genreColors]);
  const cursorIndex = useMemo(
    () => (cursor === null ? -1 : tracks.findIndex((track) => track.path === cursor)),
    [tracks, cursor],
  );
  /** Counts the keys that move the cursor: each brings it into view. */
  const [moves, setMoves] = useState(0);
  // A rating's change re-sorts the list once the pointer has left it: the
  // browser's own event (React's stand-in is told of moves within).
  // The pointer over the list: work in the background holds its changes
  // back until it leaves (rows moving under it would take the next click),
  // and a rating's change re-sorts it then. (The keyboard's place follows
  // its track, wherever the track goes.)
  useEffect(() => {
    const node = scroller.current;
    if (!node) return;
    const store = useLibraryStore.getState;
    const entered = () => store().setInUse(true);
    const left = () => {
      store().setInUse(false);
      store().resortNow();
    };
    node.addEventListener("pointerenter", entered);
    node.addEventListener("pointerleave", left);
    return () => {
      node.removeEventListener("pointerenter", entered);
      node.removeEventListener("pointerleave", left);
      // Gone from under the pointer (folded, another tab): what waits is shown.
      left();
    };
  }, []);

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

  // "Show in Library": once its track is in the list (the library opened,
  // the missing shown), into view, and the keyboard here. After the
  // filter's going back to the top, above.
  const revealing = useLibraryStore((s) => s.revealing);
  useEffect(() => {
    if (revealing === null || revealing !== cursor || cursorIndex < 0 || !scroller.current) return;
    reveal(scroller.current, cursorIndex);
    table.current?.focus({ preventScroll: true });
    useLibraryStore.setState({ revealing: null });
  }, [revealing, cursor, cursorIndex]);

  const onKeyDown = (event: KeyboardEvent<HTMLTableElement>) => {
    // Taken already (Escape ending a drag), or a header's (sorting, moving
    // its column): the list's keys are the list's own (from a row's 🎧
    // too, which a click focuses on Windows).
    const inHeader = event.target instanceof Element && event.target.closest("thead");
    if (event.defaultPrevented || inHeader) return;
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
    } else if (key === "Enter" && toggleKey(event) && !event.shiftKey && !event.altKey) {
      // ⌘↵: the selected tracks into the milonga, as ➡ (its list at the
      // keyboard's row; at the list's top if that row isn't drawn). Held
      // down: once.
      if (!event.repeat) {
        const button = document
          .getElementById(rowId(list, cursorIndex))
          ?.querySelector(".send-button")
          ?.getBoundingClientRect();
        const place = scroller.current?.getBoundingClientRect();
        const at = button
          ? { x: button.left, y: button.bottom }
          : { x: (place?.left ?? 0) + 12, y: (place?.top ?? 0) + ROW_HEIGHT * 2 };
        void store.send(inListOrder(), at);
      }
    } else if (key === "Delete" || key === "Backspace") {
      void store.removeSelected();
    } else if (key === "Escape" && selected.length > 0) {
      store.clearSelection();
    } else {
      return;
    }
    event.preventDefault();
  };

  /**
   * Right-click on a track (Ctrl-click on a Mac): its menu, "Track
   * Metadata". From the keyboard (Shift+F10, the menu key), the table has
   * it: the track the keyboard is on, its menu at its row.
   */
  const onContextMenu = (event: React.MouseEvent) => {
    // On the headers: which columns show.
    if ((event.target as Element).closest("thead")) return columnMenu.onContextMenu(event);
    const row = (event.target as Element).closest<HTMLElement>("tr[data-path]");
    const track = row
      ? tracks.find((t) => t.path === row.dataset.path)
      : cursorIndex >= 0
        ? tracks[cursorIndex]
        : undefined;
    if (!track) return;
    event.preventDefault();
    const place = row ? null : document.getElementById(rowId(list, cursorIndex));
    const rect = place?.getBoundingClientRect();
    trackMenu.open(track, rect && { x: rect.left + 12, y: rect.bottom });
  };
  return (
    <div
      className="library-scroll library-tracks-scroll"
      ref={scroller}
      onScroll={(event) => setTop(event.currentTarget.scrollTop)}
      // A rating's change re-sorts the list once the keyboard has left it
      // (the pointer: `pointerleave`, below).
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          useLibraryStore.getState().resortNow();
        }
      }}
    >
      <DndContext
        sensors={sensors}
        collisionDetection={closestCenter}
        // Only its columns are dragged here: they stay in their row, and
        // the list doesn't scroll up or down under them (which would move
        // the dragged header with it).
        modifiers={[sidewaysOnly]}
        autoScroll={SIDEWAYS_SCROLL}
        onDragEnd={moveColumn}
        accessibility={{ announcements: COLUMN_ANNOUNCEMENTS }}
      >
        <table
          ref={table}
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
          onContextMenu={onContextMenu}
        >
          <thead>
            <tr aria-rowindex={1}>
              <SortableContext items={[...columns]} strategy={horizontalListSortingStrategy}>
                {columns.map((column) => (
                  <TrackColumnHeader
                    key={column}
                    id={column}
                    column={column}
                    columns={columns}
                    set={LIBRARY_COLUMNS}
                    title={
                      sortable(column)
                        ? "Click to sort by this column (again: the other way; a third time: by file). Drag to move it. Right-click to choose the columns."
                        : "Drag to move this column. Right-click to choose the columns."
                    }
                    sort={
                      sortable(column)
                        ? {
                            word: sortWord(sort, column),
                            onSort: () =>
                              void usePreferencesStore
                                .getState()
                                .change({ librarySort: nextSort(sort, column) }),
                          }
                        : undefined
                    }
                  />
                ))}
              </SortableContext>
              {/* ➡'s, outside the columns (it isn't one: never hidden nor moved). */}
              <th className="col-send" aria-label="Into the milonga" />
            </tr>
          </thead>
          <tbody>
            {first > 0 && <Spacer rows={first} columns={columns.length + 1} />}
            {tracks.slice(first, last).map((track, i) => {
              const index = first + i;
              const chosen = isSelected.has(track.path);
              const used = inMilonga.has(track.path);
              const look = lookOf(track.genre);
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
                    used && "in-milonga",
                    // Its genre's color (Settings'), if it has one.
                    look && "genre-colored",
                  )}
                  style={look}
                  title={
                    (track.missing ? `File not found: ${track.path}` : track.path) +
                    (used ? "\nIn the open milonga" : "")
                  }
                  // The accent bar down its edge, for screen readers.
                  aria-description={used ? "In the open milonga" : undefined}
                  // Pressed and moved: dragged into the milonga, as from Finder.
                  onPointerDown={press(tracksDrag(track))}
                  onClick={(event) => {
                    // The click a drag ends with isn't one.
                    if (endsDrag()) return;
                    const mode = clickMode(event);
                    if (mode) useLibraryStore.getState().click(track.path, mode);
                  }}
                  data-path={track.path}
                  aria-haspopup="menu"
                >
                  {columns.map((column) => (
                    <td
                      key={column}
                      className={COLUMNS[column].className}
                      // Its tag edited, in place (not the audio's columns, nor a missing file's).
                      onDoubleClick={() =>
                        editable(track, column) && setEditing({ path: track.path, column })
                      }
                    >
                      {editing?.path === track.path && editing.column === column ? (
                        <CellEditor track={track} column={column} onDone={stopEditing} />
                      ) : (
                        <Cell track={track} column={column} />
                      )}
                    </td>
                  ))}
                  <td className="col-send">
                    <SendButton track={track} used={used} onSend={(at) => sendFrom(track, at)} />
                  </td>
                </tr>
              );
            })}
            {last < tracks.length && (
              <Spacer rows={tracks.length - last} columns={columns.length + 1} />
            )}
          </tbody>
        </table>
      </DndContext>
      <RowDragLabel />
      {trackMenu.dialog}
      {columnMenu.menu}
    </div>
  );
}

/** Stands for `rows` rows not made. */
function Spacer({ rows, columns }: { rows: number; columns: number }) {
  return (
    <tr className="library-spacer" aria-hidden="true" style={{ height: rows * ROW_HEIGHT }}>
      <td colSpan={columns} />
    </tr>
  );
}

/** What a track shows in `column`. */
function Cell({ track, column }: { track: LibraryTrack; column: TrackColumn }) {
  switch (column) {
    case "title":
      return (
        <span className="title-cell">
          <span className="title-text">{track.title}</span>
          {track.missing && (
            <>
              <span className="badge-missing">missing</span>
              <LibraryRowRepair path={track.path} title={track.title} />
            </>
          )}
        </span>
      );
    case "orchestra":
    case "singer":
    case "genre":
      return track[column];
    case "year":
      return track.year;
    case "time":
      return formatDuration(track.durationMs);
    case "album":
    case "bitRate":
    case "bpm":
    case "path":
    case "rating":
    case "comments":
      return <ExtraCell column={column} track={track} />;
    case "preview":
      return (
        <PreviewButton
          className="preview-button"
          path={track.path}
          name={track.title}
          disabled={track.missing}
          // One Tab stop for the list: Space previews its row.
          tabIndex={-1}
        />
      );
  }
}

/**
 * ➡ at a library row's right (milestone 21, item 6; the owner's,
 * 2026-12-28): its track, or the selected ones with it, into the open
 * milonga: after its selected track, into its selected tanda or cortina
 * slot, or a tanda chosen from a list (`send`). Faint for a track the
 * milonga has (it still works); off for a missing file. Not a Tab stop:
 * ⌘↵ is the keyboard's.
 */
function SendButton({
  track,
  used,
  onSend,
}: {
  track: LibraryTrack;
  used: boolean;
  /** Where its list opens: under it. */
  onSend: (at: { x: number; y: number }) => void;
}) {
  const keys = MAC ? "⌘↵" : "Ctrl+Enter";
  return (
    <button
      type="button"
      className={classNames("send-button", used && "used")}
      tabIndex={-1}
      disabled={track.missing}
      aria-label={`Put “${track.title}” into the milonga`}
      title={
        used
          ? `In the milonga already. Put it in again (${keys})`
          : `Put into the milonga (${keys}): after its selected track, into its selected tanda or cortina slot, or a tanda you choose`
      }
      // Its press and click aren't the row's (a drag, a selection).
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        const rect = event.currentTarget.getBoundingClientRect();
        onSend({ x: rect.left, y: rect.bottom });
      }}
    >
      ➡
    </button>
  );
}
