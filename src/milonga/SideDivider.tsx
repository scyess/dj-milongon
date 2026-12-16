import { type KeyboardEvent, type RefObject } from "react";
import { usePreferencesStore } from "../settings/preferencesStore";
import { arrowStep } from "../shared/resize";
import { useDragResize } from "../shared/useDragResize";
import { useSize } from "../shared/useSize";
import { clampSide, SIDE_DEFAULT, SIDE_MIN, sideFromPointer, sideMax } from "./sideWidth";

type Props = {
  /** The grid holding the milonga, this border and the side panel. */
  body: RefObject<HTMLDivElement | null>;
  /** The side panel's width now (while dragging, the dragged one). */
  width: number;
  /** Shows a width while the border is dragged (null: back to the saved one). */
  onDrag: (width: number | null) => void;
  /** The side panel's id, which the border resizes. */
  controls?: string;
};

/**
 * The border between the milonga and the side panel: drag it to resize the
 * panel (saved for the app once let go), double-click it to go back to the
 * default width, or move it with the arrow keys (Shift: further). It's a
 * strip of its own, so a double-click on it can't land on a track.
 */
export function SideDivider({ body, width, onDrag, controls }: Props) {
  const change = usePreferencesStore((s) => s.change);
  const bodyWidth = useSize(body).width;

  const limit = (next: number, within: number) => clampSide(next, within || Infinity);
  const shown = limit(width, bodyWidth);
  const save = (next: number) => void change({ sidePanelWidth: next });
  /** The body's size now (handlers read it live: the window may have changed). */
  const bodyRect = () => body.current?.getBoundingClientRect();

  const drag = useDragResize({
    axis: "x",
    // Where the body is, and where the pointer was pressed.
    begin: (event) => {
      const rect = bodyRect();
      return rect ? { right: rect.right, width: rect.width, x: event.clientX } : null;
    },
    move: (from, by) => limit(sideFromPointer(from.right, from.x + by), from.width),
    onLive: onDrag,
    onCommit: save,
  });

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    // Left moves the border left: the panel, on the right, grows.
    const by = arrowStep(event, "ArrowRight", "ArrowLeft");
    if (by === undefined) return;
    event.preventDefault();
    const within = bodyRect()?.width ?? 0;
    save(limit(limit(width, within) + by, within));
  };

  return (
    <div
      className="side-divider"
      role="separator"
      aria-orientation="vertical"
      aria-label="Side panel width"
      aria-controls={controls}
      aria-valuenow={shown}
      aria-valuemin={SIDE_MIN}
      aria-valuemax={bodyWidth ? sideMax(bodyWidth) : Math.max(shown, SIDE_MIN)}
      tabIndex={0}
      title="Drag to resize the side panel (double-click: back to its usual width)"
      {...drag}
      onDoubleClick={() => save(SIDE_DEFAULT)}
      onKeyDown={onKeyDown}
    />
  );
}
