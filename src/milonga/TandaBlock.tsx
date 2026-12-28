import type { PointerEventHandler } from "react";
import { useDroppable } from "@dnd-kit/core";
import {
  horizontalListSortingStrategy,
  type SortingStrategy,
  SortableContext,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { TandaView } from "../ipc/bindings/TandaView";
import type { TrackView } from "../ipc/bindings/TrackView";
import { TrackColumnHeader } from "../shared/TrackColumnHeader";
import { useColumnMenu } from "../shared/ColumnMenu";
import { TANDA_COLUMNS } from "./tandaColumns";
import { columnId, tandaId, tracksId } from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { REVEAL_ITEM } from "./reveal";
import { withSelectionKey } from "../shared/clickMode";
import { describeTime } from "../shared/duration";
import { useMilongaStore } from "./milongaStore";
import { TandaName } from "./TandaName";
import { askToUpdate, LibraryMark, requestAddNew } from "./SaveToLibrary";
import { showTandaMenu } from "../ipc/contextMenu";
import { menuPlace } from "../shared/menuPlace";
import { TrackRow } from "./TrackRow";
import { useShallow } from "zustand/react/shallow";
import { usePreferencesStore } from "../settings/preferencesStore";
import { usePlayerStore } from "../player/playerStore";
import { useFoldStore } from "./foldStore";
import { useHighlightStore } from "./highlightStore";
import { foldTandas } from "./folding";
import { PlayingMark } from "./PlayingMark";

/** No row makes room while several rows are dragged: they'd land at the line. */
const STAY_PUT: SortingStrategy = () => null;

type Props = {
  tanda: TandaView;
  index: number;
  /** The ids of the tracks to show, in order (they can differ from `tanda.tracks` mid-drag). */
  trackIds: string[];
  /** Finds a track by id. */
  lookup: (id: string) => TrackView | undefined;
  /** Files from Finder are being dragged over this tanda. */
  hovered: boolean;
  /** Where a cortina, or several rows, dragged here would land (a line shows it), or null. */
  insertAt?: number | null;
  /** Several rows are dragged: the tracks stay put (a line shows where they'd land). */
  still?: boolean;
};

/** What on a tanda's header isn't where it's dragged from: its name, its buttons. */
const NOT_A_HANDLE = "h3, button, input";

/**
 * One tanda: its derived header, then its tracks in play order. Both can be
 * dragged. Folded (its ▾), only the header shows, with how many tracks it
 * has and the playing mark while one of them plays; a track dragged onto
 * it goes to its end.
 */
export function TandaBlock({
  tanda,
  index,
  trackIds,
  lookup,
  hovered,
  insertAt = null,
  still = false,
}: Props) {
  const selection = useMilongaStore((s) => s.selection);
  const select = useMilongaStore((s) => s.select);
  const removeTanda = useMilongaStore((s) => s.removeTanda);
  // Destructured: the object holds a ref callback, and reading fields off it
  // in render trips the react-hooks "refs" lint rule.
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: tandaId(index),
  });
  const { setNodeRef: setTracksRef, isOver: overFolded } = useDroppable({ id: tracksId(index) });
  const folded = useFoldStore((s) => s.folded.has(tanda.id));
  // "Highlight Incomplete": tinted while it's on (Rust says whether).
  const incomplete = useHighlightStore((s) => s.on) && tanda.incomplete;
  // Only asked while folded: open, the playing row shows its own mark.
  const playingHere = usePlayerStore((s) => {
    const at = s.playback?.current?.at;
    return folded && at?.kind === "track" && at.tanda === index;
  });
  // By content: each answer from Rust is a new array, even when another
  // preference changed, and every tanda would redraw.
  const columns = usePreferencesStore(useShallow((s) => s.preferences.trackColumns));
  const columnMenu = useColumnMenu(TANDA_COLUMNS, "Tanda columns");
  const link = tanda.libraryLink ?? null;

  const { info } = tanda;
  const header = [info.orchestra, info.singer, info.years, info.genre, info.style].filter(Boolean);
  const label = tanda.label;
  const time = describeTime(tanda.time);
  const tandaSelected = selection?.kind === "tanda" && selection.index === index;
  const classes = [
    "tanda",
    (hovered || (folded && overFolded)) && "drop-hover",
    folded && "folded",
    incomplete && "incomplete",
    tandaSelected && "selected",
    isDragging && "dragging-item",
  ];

  return (
    <section
      ref={setNodeRef}
      {...{ [REVEAL_ITEM]: tanda.id }}
      style={{
        transform: CSS.Translate.toString(transform),
        transition: transition,
      }}
      className={classes.filter(Boolean).join(" ")}
      aria-label={label}
      aria-description={incomplete ? "Incomplete" : undefined}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "tanda", index }) }}
    >
      <header
        // Folded, the header is where its tracks are dropped.
        ref={folded ? setTracksRef : undefined}
        className="tanda-header"
        // Tandas are selected alone (the owner's rule): with Shift or ⌘, nothing.
        onClick={(event) => !withSelectionKey(event) && select({ kind: "tanda", index })}
        // Dragged from anywhere on it (the owner's, 2026-12-28), but its
        // name (renamed by a click) and its buttons; ⠿ is the keyboard's. A click still
        // selects: the drag starts only once the pointer has moved.
        onPointerDown={(event) => {
          if (event.target instanceof Element && event.target.closest(NOT_A_HANDLE)) return;
          (listeners?.onPointerDown as PointerEventHandler | undefined)?.(event);
        }}
        // Its menu (milestone 18, item 3): into the library. The tanda is
        // selected, as a library track right-clicked is.
        onContextMenu={(event) => {
          // Renaming it: the field's own menu.
          if (event.target instanceof Element && event.target.closest("input")) return;
          event.preventDefault();
          select({ kind: "tanda", index });
          // An empty tanda can't be saved, nor written back (Rust refuses it).
          const saveable = tanda.tracks.length > 0;
          const update = () =>
            void askToUpdate(tanda).catch((err: unknown) =>
              console.error("The tanda couldn't be updated in the library:", err),
            );
          void showTandaMenu(
            { addNew: saveable, update: saveable && link?.changed === true },
            { addNew: () => requestAddNew(tanda.id), update },
            menuPlace(event),
          ).catch((err: unknown) => console.error("The tanda's menu couldn't open:", err));
        }}
      >
        <button
          type="button"
          className="tanda-fold"
          aria-expanded={!folded}
          aria-controls={folded ? undefined : tableId(tanda.id)}
          aria-label={`${label} tracks`}
          title={folded ? "Show this tanda's tracks" : "Fold this tanda to its header"}
          onClick={(e) => {
            // Not a click on the header: that would select the tanda.
            e.stopPropagation();
            foldTandas([tanda.id], !folded);
          }}
        >
          {folded ? "▸" : "▾"}
        </button>
        <button
          type="button"
          className="drag-handle"
          aria-label={`Drag ${label}`}
          {...attributes}
          {...listeners}
          onClick={(e) => e.stopPropagation()}
        >
          ⠿
        </button>
        <h3>
          <TandaName tanda={tanda} />
        </h3>
        {playingHere && <PlayingMark />}
        <span className="tanda-info">{header.join(" · ")}</span>
        {folded && <FoldedCount tracks={tanda.tracks} />}
        {link && <LibraryMark link={link} />}
        {tanda.tracks.length > 0 && (
          <span className="tanda-time" title={time.note ?? undefined}>
            {time.text}
            {time.note && (
              <>
                {/* Hangs past the time, so the digits stay over the Time column's. */}
                <span className="time-plus" aria-hidden="true">
                  +
                </span>
                <span className="visually-hidden"> ({time.note})</span>
              </>
            )}
          </span>
        )}
        <button
          type="button"
          className="tanda-remove"
          aria-label={`Remove ${label}`}
          title="Remove this tanda"
          onClick={(e) => {
            // Not a click on the header: that would select the tanda.
            e.stopPropagation();
            void removeTanda(tanda.id);
          }}
        >
          ×
        </button>
      </header>
      {!folded && (
        <table id={tableId(tanda.id)} className="track-list" aria-label={`${label} tracks`}>
          <thead>
            {/* A right-click on the headers: which columns show (every tanda's). */}
            <tr onContextMenu={columnMenu.onContextMenu}>
              <th className="col-index">#</th>
              <SortableContext
                items={columns.map((column) => columnId(index, column))}
                strategy={horizontalListSortingStrategy}
              >
                {columns.map((column) => (
                  <TrackColumnHeader
                    key={column}
                    id={columnId(index, column)}
                    column={column}
                    columns={columns}
                    set={TANDA_COLUMNS}
                    title="Drag to move this column, in every tanda. Right-click to choose the columns."
                  />
                ))}
              </SortableContext>
            </tr>
          </thead>
          <SortableContext
            items={trackIds}
            strategy={still ? STAY_PUT : verticalListSortingStrategy}
          >
            <tbody
              ref={setTracksRef}
              className={
                [
                  trackIds.length === 0 && "empty",
                  insertAt !== null && insertAt >= trackIds.length && "insert-end",
                ]
                  .filter(Boolean)
                  .join(" ") || undefined
              }
            >
              {trackIds.map((id, position) => {
                const item = lookup(id);
                return (
                  item && (
                    <TrackRow
                      key={id}
                      id={id}
                      item={item}
                      columns={columns}
                      position={position + 1}
                      insertBefore={insertAt === position}
                    />
                  )
                );
              })}
              {trackIds.length === 0 && (
                <tr className="empty-tanda">
                  <td colSpan={columns.length + 1}>Empty tanda: drag tracks here, or remove it.</td>
                </tr>
              )}
            </tbody>
          </SortableContext>
        </table>
      )}
      {columnMenu.menu}
    </section>
  );
}

/** A tanda's track list's id, for its fold button to name. */
function tableId(id: number): string {
  return `tanda-tracks-${id}`;
}

/**
 * A folded tanda's header: how many tracks it has, and how many are
 * missing (their MISSING tags are folded away too).
 */
function FoldedCount({ tracks }: { tracks: TrackView[] }) {
  const missing = tracks.filter((track) => track.missing).length;
  return (
    <span className="tanda-count">
      {tracks.length === 1 ? "1 track" : `${tracks.length} tracks`}
      {missing > 0 && <span className="tanda-missing"> · {missing} missing</span>}
    </span>
  );
}
