import { useDroppable } from "@dnd-kit/core";
import {
  horizontalListSortingStrategy,
  SortableContext,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { TandaView } from "../ipc/bindings/TandaView";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import type { TrackView } from "../ipc/bindings/TrackView";
import { COLUMNS } from "./columns";
import { columnId, parseId, tandaId, tracksId } from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { describeTime } from "./format";
import { formatDuration } from "../shared/duration";
import { useMilongaStore } from "./milongaStore";
import { samePos } from "../player/nowPlaying";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
import { useShallow } from "zustand/react/shallow";
import { usePreferencesStore } from "../settings/preferencesStore";

type Props = {
  tanda: TandaView;
  index: number;
  /** The ids of the tracks to show, in order (they can differ from `tanda.tracks` mid-drag). */
  trackIds: string[];
  /** Finds a track by id. */
  lookup: (id: string) => TrackView | undefined;
  /** Files from Finder are being dragged over this tanda. */
  hovered: boolean;
  /** Where a cortina being dragged here would land (a line shows it), or null. */
  insertAt?: number | null;
};

/** One tanda: its derived header, then its tracks in play order. Both can be dragged. */
export function TandaBlock({ tanda, index, trackIds, lookup, hovered, insertAt = null }: Props) {
  const selection = useMilongaStore((s) => s.selection);
  const select = useMilongaStore((s) => s.select);
  // Destructured: the object holds a ref callback, and reading fields off it
  // in render trips the react-hooks "refs" lint rule.
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: tandaId(index),
  });
  const { setNodeRef: setTracksRef } = useDroppable({ id: tracksId(index) });
  // By content: each answer from Rust is a new array, even when another
  // preference changed, and every tanda would redraw.
  const columns = usePreferencesStore(useShallow((s) => s.preferences.trackColumns));

  const { info } = tanda;
  const header = [info.orchestra, info.singer, info.years, info.genre, info.style].filter(Boolean);
  const label = `Tanda ${index + 1}`;
  const time = describeTime(tanda.time);
  const tandaSelected = selection?.kind === "tanda" && selection.index === index;
  const classes = [
    "tanda",
    hovered && "drop-hover",
    tandaSelected && "selected",
    isDragging && "dragging-item",
  ];

  return (
    <section
      ref={setNodeRef}
      style={{
        transform: CSS.Translate.toString(transform),
        transition: transition,
      }}
      className={classes.filter(Boolean).join(" ")}
      aria-label={label}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "tanda", index }) }}
    >
      <header className="tanda-header" onClick={() => select({ kind: "tanda", index })}>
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
        <h3>{label}</h3>
        <span className="tanda-info">{header.join(" · ")}</span>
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
      </header>
      <table className="track-list" aria-label={`${label} tracks`}>
        <thead>
          <tr>
            <th className="col-index">#</th>
            <SortableContext
              items={columns.map((column) => columnId(index, column))}
              strategy={horizontalListSortingStrategy}
            >
              {columns.map((column) => (
                <ColumnHeader key={column} tanda={index} column={column} />
              ))}
            </SortableContext>
          </tr>
        </thead>
        <SortableContext items={trackIds} strategy={verticalListSortingStrategy}>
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
    </section>
  );
}

/**
 * A column's header: drag it (or pick it up with Space or Enter, move it
 * with the arrow keys) to another place among this tanda's headers, and the
 * column moves in every tanda (MilongaList saves the order for the app).
 */
function ColumnHeader({ tanda, column }: { tanda: number; column: TrackColumn }) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: columnId(tanda, column),
    // A header stays a header (not dnd-kit's button, which is "pressed" while dragged).
    attributes: { role: "columnheader", roleDescription: "movable column header" },
  });
  const { label, className } = COLUMNS[column];
  const classes = [className, "column-header", isDragging && "dragging-item"];
  return (
    <th
      ref={setNodeRef}
      className={classes.filter(Boolean).join(" ")}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      title="Drag to move this column, in every tanda"
      {...attributes}
      {...listeners}
    >
      {column === "preview" ? (
        <>
          {/* Not a 🎧 button: the arrows say the column moves. */}
          <span aria-hidden="true">◅🎧▻</span>
          <span className="visually-hidden">{label}</span>
        </>
      ) : (
        label
      )}
    </th>
  );
}

function TrackRow({
  id,
  item,
  columns,
  position,
  insertBefore,
}: {
  id: string;
  item: TrackView;
  /** The columns, in the DJ's order (after the track number). */
  columns: TrackColumn[];
  position: number;
  /** A cortina being dragged would land just above this track. */
  insertBefore: boolean;
}) {
  const selection = useMilongaStore((s) => s.selection);
  const select = useMilongaStore((s) => s.select);
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id,
    // A table row stays a row (not dnd-kit's button).
    attributes: { role: "row" },
  });
  const at = parseId(id);
  const { track, missing, overrides } = item;
  const playingAt = usePlayerStore((s) => s.playback?.current?.at);
  const doubleClickToPlay = usePreferencesStore((s) => s.preferences.doubleClickToPlay);
  const playing =
    at?.kind === "track" && samePos(playingAt, { kind: "track", tanda: at.tanda, index: at.index });

  const selected =
    at?.kind === "track" &&
    selection?.kind === "track" &&
    selection.at.tanda === at.tanda &&
    selection.at.index === at.index;
  const edited = Object.values(overrides).some((v) => v !== null && v !== undefined);
  let tooltip = track.path;
  if (missing) tooltip = `File not found: ${track.path}`;
  else if (track.tagError) tooltip = `Could not read tags: ${track.tagError}`;
  const classes = [
    missing && "track-missing",
    !missing && track.tagError && "track-unreadable",
    selected && "selected",
    playing && "playing",
    isDragging && "dragging-item",
    insertBefore && "insert-before",
  ];

  const cell = (column: TrackColumn) => {
    switch (column) {
      case "title":
        return (
          <>
            {track.title}
            {edited && (
              <span className="edited-marker" title="Edited in this milonga">
                ✎
              </span>
            )}
            {missing && <span className="badge-missing">missing</span>}
          </>
        );
      case "orchestra":
        return track.orchestra;
      case "singer":
        return track.singer;
      case "year":
        return track.year;
      case "genre":
        return track.genre;
      case "time":
        return formatDuration(track.durationMs);
      case "preview":
        return (
          <PreviewButton
            className="preview-button"
            path={track.path}
            name={track.title}
            disabled={missing}
          />
        );
      default: {
        // A column added to TrackColumn and not drawn here: a type error.
        const unknown: never = column;
        return unknown;
      }
    }
  };

  return (
    <tr
      ref={setNodeRef}
      style={{
        transform: CSS.Translate.toString(transform),
        transition: transition,
      }}
      className={classes.filter(Boolean).join(" ") || undefined}
      title={tooltip}
      aria-selected={selected}
      aria-current={playing || undefined}
      onClick={() =>
        at?.kind === "track" && select({ kind: "track", at: { tanda: at.tanda, index: at.index } })
      }
      // A setting (on by default): selects the track and plays the milonga
      // from it, exactly as its "Play from here" button does, even while
      // another track plays. Not for a missing file (that button is off
      // too), nor for a double-click on the row's 🎧 button.
      // The second press of a double-click would select the word under the
      // pointer: not what the DJ meant when it plays the track. (Dragging
      // across text still selects it.)
      onMouseDown={(event) => {
        if (doubleClickToPlay && event.detail > 1) event.preventDefault();
      }}
      onDoubleClick={(event) => {
        if (!doubleClickToPlay || missing || at?.kind !== "track") return;
        if (event.target instanceof Element && event.target.closest("button")) return;
        const pos = { tanda: at.tanda, index: at.index };
        select({ kind: "track", at: pos });
        void usePlayerStore.getState().playFrom({ kind: "track", ...pos });
      }}
      {...attributes}
      {...listeners}
    >
      <td className="col-index">{playing ? <span title="Playing">▶</span> : position}</td>
      {columns.map((column) => (
        <td key={column} className={COLUMNS[column].className}>
          {cell(column)}
        </td>
      ))}
    </tr>
  );
}
