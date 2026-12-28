import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import type { TrackView } from "../ipc/bindings/TrackView";
import { samePos } from "../player/nowPlaying";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
import { usePreferencesStore } from "../settings/preferencesStore";
import { classNames } from "../shared/classNames";
import { formatDuration } from "../shared/duration";
import { COLUMNS } from "../shared/trackColumns";
import { parseId } from "./dnd";
import { useMilongaStore } from "./milongaStore";
import { REVEAL_ITEM } from "./reveal";
import { RowRepairButton } from "./RepairButton";
import { clickMode } from "../shared/clickMode";
import { isRowSelected } from "./rows";
import "../shared/trackCells.css";
import { ExtraCell } from "../notes/ExtraCell";
import { PlayingMark } from "./PlayingMark";
import { openTrackMenu } from "./trackMenu";

/** What in a row is its own: a press or double-click there isn't the row's. */
const CONTROLS = "button, input, textarea, .comment-area";

/**
 * A track's row in its tanda: the number (the playing mark while it plays), then its cells
 * in the DJ's column order. Click to select it; double-click to play from
 * it (a setting); drag it to move it.
 */
export function TrackRow({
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
  /** A cortina, or several rows, being dragged would land just above this track. */
  insertBefore: boolean;
}) {
  const select = useMilongaStore((s) => s.select);
  const clickRow = useMilongaStore((s) => s.clickRow);
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id,
    // A table row stays a row (not dnd-kit's button).
    attributes: { role: "row" },
  });
  const at = parseId(id);
  const { track, missing, overrides } = item;
  // A true or false, not the playing position: a position comes with every
  // playback update (every second while playing), a new object each time, and would
  // redraw every row; this redraws only the row whose answer changes.
  const playing = usePlayerStore(
    (s) =>
      at?.kind === "track" &&
      samePos(s.playback?.current?.at, { kind: "track", tanda: at.tanda, index: at.index }),
  );
  const doubleClickToPlay = usePreferencesStore((s) => s.preferences.doubleClickToPlay);

  const row =
    at?.kind === "track"
      ? ({ kind: "track", at: { tanda: at.tanda, index: at.index } } as const)
      : null;
  // A true or false too: a click elsewhere redraws only the rows it changes.
  const selected = useMilongaStore((s) => row !== null && isRowSelected(s.selection, row));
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
        // The title is cut short, never what follows it (Repair stays
        // reachable in a narrow column).
        return (
          <div className="title-cell">
            <span className="title-text">{track.title}</span>
            {edited && (
              <span className="edited-marker" title="Edited in this milonga">
                ✎
              </span>
            )}
            {missing && (
              <>
                <span className="badge-missing">missing</span>
                <RowRepairButton id={item.id} name={track.title} />
              </>
            )}
          </div>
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
      case "album":
      case "bitRate":
      case "bpm":
      case "path":
      case "rating":
      case "comments":
        return <ExtraCell column={column} track={track} />;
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
      {...{ [REVEAL_ITEM]: item.id }}
      style={{
        transform: CSS.Translate.toString(transform),
        transition: transition,
      }}
      className={classNames(...classes) || undefined}
      title={tooltip}
      aria-selected={selected}
      aria-current={playing || undefined}
      onClick={(event) => {
        const mode = clickMode(event);
        if (row && mode) clickRow(row, mode);
      }}
      // "Show in Library"; a row not selected is selected, alone.
      onContextMenu={(event) =>
        openTrackMenu(event, track.path, () => row && !selected && clickRow(row, "only"))
      }
      // A setting (on by default): selects the track and plays the milonga
      // from it, exactly as its "Play from here" button does, even while
      // another track plays. Not for a missing file (that button is off
      // too), nor for a double-click on the row's 🎧 button.
      // The second press of a double-click would select the word under the
      // pointer: not what the DJ meant when it plays the track. (Dragging
      // across text still selects it.)
      onMouseDown={(event) => {
        // A press in a field (📄's comments) is the field's: selecting text.
        if (event.target instanceof Element && event.target.closest(CONTROLS)) return;
        // Shift-click selects rows, not the text between them; the focus
        // still comes here (Delete then removes the rows).
        if (event.shiftKey) {
          event.preventDefault();
          event.currentTarget.focus({ preventScroll: true });
        } else if (doubleClickToPlay && event.detail > 1) event.preventDefault();
      }}
      onDoubleClick={(event) => {
        if (!doubleClickToPlay || missing || at?.kind !== "track") return;
        // Not on a button (🎧, a star), nor in a field (📄's comments).
        const inControl = event.target instanceof Element && event.target.closest(CONTROLS);
        if (inControl) return;
        const pos = { tanda: at.tanda, index: at.index };
        select({ kind: "track", at: pos });
        void usePlayerStore.getState().playFrom({ kind: "track", ...pos });
      }}
      {...attributes}
      {...listeners}
    >
      <td className="col-index">{playing ? <PlayingMark /> : position}</td>
      {columns.map((column) => (
        <td key={column} className={COLUMNS[column].className}>
          {cell(column)}
        </td>
      ))}
    </tr>
  );
}
