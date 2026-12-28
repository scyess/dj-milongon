import type { PointerEventHandler } from "react";
import { useDraggable, useDroppable } from "@dnd-kit/core";
import type { TrackView } from "../ipc/bindings/TrackView";
import { cortinaId, parseId, slotId } from "./dnd";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { formatDuration } from "../shared/duration";
import { useMilongaStore } from "./milongaStore";
import { samePos } from "../player/nowPlaying";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
import { usePreferencesStore } from "../settings/preferencesStore";
import type { ItemId } from "../ipc/bindings/ItemId";
import { REVEAL_ITEM } from "./reveal";
import { RowRepairButton } from "./RepairButton";
import { clickMode } from "../shared/clickMode";
import { isRowSelected } from "./rows";
import "../shared/trackCells.css";
import { PlayingMark } from "./PlayingMark";
import { useHighlightStore } from "./highlightStore";
import { openTrackMenu } from "./trackMenu";

type Props = {
  cortina: TrackView | null;
  slot: number;
  /** The slot's id (Rust's), filled or empty. */
  id: ItemId | undefined;
  /** Files are being dragged over this slot. */
  hovered: boolean;
};

/**
 * The slot between two tandas. Empty slots are placeholders; nothing fills
 * them automatically. Click it to see it in the side panel (play from it,
 * preview it). Its cortina can be dragged into a tanda, and a track dropped
 * on it (replacing its cortina).
 */
export function CortinaSlot({ cortina, slot, id, hovered }: Props) {
  const edit = useMilongaStore((s) => s.edit);
  const select = useMilongaStore((s) => s.select);
  const clickRow = useMilongaStore((s) => s.clickRow);
  const selected = useMilongaStore((s) => isRowSelected(s.selection, { kind: "cortina", slot }));
  const highlight = useHighlightStore((s) => s.on);
  // A true or false, so playback's updates redraw only the slot whose answer changes (as TrackRow).
  const playing = usePlayerStore((s) =>
    samePos(s.playback?.current?.at, { kind: "cortina", slot }),
  );
  const doubleClickToPlay = usePreferencesStore((s) => s.preferences.doubleClickToPlay);
  // Destructured: the objects hold ref callbacks (see TandaBlock).
  const { setNodeRef: setDropRef, isOver, active } = useDroppable({ id: slotId(slot) });
  const {
    listeners,
    setNodeRef: setDragRef,
    isDragging,
  } = useDraggable({ id: cortinaId(slot), disabled: !cortina });
  // Dragged with the pointer only: the keyboard can't aim a cortina at a
  // tanda's tracks (they're found by the pointer), and the slot's own keys
  // must reach its buttons (Enter on ×). So no dnd-kit attributes either:
  // the slot stays a plain group, not a tab stop.
  // (dnd-kit types its listeners loosely, as `Function`.)
  const onPointerDown = listeners?.onPointerDown as PointerEventHandler | undefined;
  const trackOver = isOver && parseId(active?.id ?? null)?.kind === "track";
  const classes = [
    "cortina-slot",
    cortina ? "filled" : "empty",
    (hovered || trackOver) && "drop-hover",
    isDragging && "dragging-item",
    cortina?.missing && "track-missing",
    playing && "playing",
    selected && "selected",
    // "Highlight Incomplete": an empty slot.
    highlight && !cortina && "incomplete",
  ];

  return (
    <div
      {...{ [REVEAL_ITEM]: id }}
      ref={(node) => {
        setDropRef(node);
        setDragRef(node);
      }}
      onPointerDown={onPointerDown}
      role="group"
      aria-label={`Cortina ${slot + 1}`}
      aria-current={playing || undefined}
      onClick={(event) => {
        // A filled slot is a row, selected with others; an empty one only alone.
        const mode = clickMode(event);
        if (cortina && mode) clickRow({ kind: "cortina", slot }, mode);
        else if (mode === "only") select({ kind: "cortina", slot });
      }}
      // A cortina's "Show in Library"; an empty slot has no menu.
      onContextMenu={(event) => {
        if (!cortina) return;
        openTrackMenu(
          event,
          cortina.track.path,
          () => !selected && clickRow({ kind: "cortina", slot }, "only"),
        );
      }}
      // As for a track (the same setting): plays the milonga from this
      // cortina, as its "Play from here" button does; not for a missing
      // file, an empty slot, or a double-click on its buttons. The second
      // press would otherwise select the word under the pointer.
      onMouseDown={(event) => {
        if (event.shiftKey) {
          event.preventDefault();
          event.currentTarget.focus({ preventScroll: true });
        } else if (doubleClickToPlay && event.detail > 1) event.preventDefault();
      }}
      onDoubleClick={(event) => {
        if (!doubleClickToPlay || !cortina || cortina.missing) return;
        if (event.target instanceof Element && event.target.closest("button")) return;
        select({ kind: "cortina", slot });
        void usePlayerStore.getState().playFrom({ kind: "cortina", slot });
      }}
      className={classes.filter(Boolean).join(" ")}
      title={cortina?.missing ? `File not found: ${cortina.track.path}` : cortina?.track.path}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "cortina", slot }) }}
    >
      <span className="cortina-label">
        {playing && <PlayingMark />}
        Cortina
      </span>
      {cortina ? (
        <>
          <span className="cortina-title">
            {cortina.track.title}
            {cortina.track.orchestra && ` — ${cortina.track.orchestra}`}
          </span>
          {cortina.missing && (
            <>
              <span className="badge-missing">missing</span>
              <RowRepairButton id={cortina.id} name={`cortina ${slot + 1}`} />
            </>
          )}
          <span className="cortina-duration">{formatDuration(cortina.track.durationMs)}</span>
          <PreviewButton
            className="preview-button"
            path={cortina.track.path}
            name={`cortina ${slot + 1}`}
            disabled={cortina.missing}
          />
          <button
            type="button"
            className="cortina-clear"
            onClick={(e) => {
              e.stopPropagation();
              void edit({ kind: "clearCortina", slot });
            }}
            aria-label={`Remove cortina ${slot + 1}`}
            title="Empty this slot"
          >
            ×
          </button>
        </>
      ) : (
        <span className="cortina-placeholder">Empty: drop a file or a track here</span>
      )}
    </div>
  );
}
