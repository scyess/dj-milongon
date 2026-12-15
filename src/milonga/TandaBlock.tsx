import { useDroppable } from "@dnd-kit/core";
import { SortableContext, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { TandaView } from "../ipc/bindings/TandaView";
import type { TrackView } from "../ipc/bindings/TrackView";
import { parseId, tandaId, tracksId } from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { describeTime } from "./format";
import { formatDuration } from "../shared/duration";
import { useMilongaStore } from "./milongaStore";
import { samePos } from "../player/nowPlaying";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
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
            <th>Title</th>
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
                    position={position + 1}
                    insertBefore={insertAt === position}
                  />
                )
              );
            })}
            {trackIds.length === 0 && (
              <tr className="empty-tanda">
                <td colSpan={8}>Empty tanda: drag tracks here, or remove it.</td>
              </tr>
            )}
          </tbody>
        </SortableContext>
      </table>
    </section>
  );
}

function TrackRow({
  id,
  item,
  position,
  insertBefore,
}: {
  id: string;
  item: TrackView;
  position: number;
  /** A cortina being dragged would land just above this track. */
  insertBefore: boolean;
}) {
  const selection = useMilongaStore((s) => s.selection);
  const select = useMilongaStore((s) => s.select);
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id,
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
      // dnd-kit's attributes say role="button"; a table row must stay a row.
      role="row"
    >
      <td className="col-index">{playing ? <span title="Playing">▶</span> : position}</td>
      <td>
        {track.title}
        {edited && (
          <span className="edited-marker" title="Edited in this milonga">
            ✎
          </span>
        )}
        {missing && <span className="badge-missing">missing</span>}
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
          disabled={missing}
        />
      </td>
    </tr>
  );
}
