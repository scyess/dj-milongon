import { type KeyboardEvent, type RefObject } from "react";
import {
  clampPanel,
  panelFromPointer,
  panelMax,
  type PanelEdge,
  type PanelLimits,
} from "./panelWidth";
import { arrowStep } from "./resize";
import { useDragResize } from "./useDragResize";
import { useSize } from "./useSize";
import "./panelDivider.css";

type Props = {
  /** The grid holding the panel, this border and what's beside it. */
  body: RefObject<HTMLElement | null>;
  /** Which side of the body the panel is on. */
  edge: PanelEdge;
  limits: PanelLimits;
  /** The panel's width now (while dragging, the dragged one). */
  width: number;
  /** Shows a width while the border is dragged (null: back to the saved one). */
  onDrag: (width: number | null) => void;
  /** Keeps a width: let go, a double-click, an arrow key. */
  onSave: (width: number) => void;
  /** Added to `panel-divider`. */
  className: string;
  /** What it resizes, for a screen reader ("Side panel width"). */
  label: string;
  title: string;
  /** The panel's id. */
  controls?: string;
};

/**
 * The border between the milonga and a panel beside it: drag it to resize
 * the panel (kept once let go), double-click it to go back to the usual
 * width, or move it with the arrow keys (Shift: further). It's a strip of
 * its own, so a double-click on it can't land on a track.
 */
export function PanelDivider(props: Props) {
  const { body, edge, limits, width, onDrag, onSave, className, label, title, controls } = props;
  const bodyWidth = useSize(body).width;

  const limit = (next: number, within: number) => clampPanel(next, within || Infinity, limits);
  const shown = limit(width, bodyWidth);
  /** The body's size now (handlers read it live: the window may have changed). */
  const bodyRect = () => body.current?.getBoundingClientRect();

  const drag = useDragResize({
    axis: "x",
    // Where the body is, and where the pointer was pressed.
    begin: (event) => {
      const rect = bodyRect();
      return rect
        ? { left: rect.left, right: rect.right, width: rect.width, x: event.clientX }
        : null;
    },
    move: (from, by) => limit(panelFromPointer(from, from.x + by, edge), from.width),
    onLive: onDrag,
    onCommit: onSave,
  });

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    // The arrow moves the border: toward the panel's own side, it shrinks.
    const by =
      edge === "right"
        ? arrowStep(event, "ArrowRight", "ArrowLeft")
        : arrowStep(event, "ArrowLeft", "ArrowRight");
    if (by === undefined) return;
    event.preventDefault();
    const within = bodyRect()?.width ?? 0;
    onSave(limit(limit(width, within) + by, within));
  };

  return (
    <div
      className={`panel-divider ${className}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-controls={controls}
      aria-valuenow={shown}
      aria-valuemin={limits.min}
      aria-valuemax={bodyWidth ? panelMax(bodyWidth, limits) : Math.max(shown, limits.min)}
      tabIndex={0}
      title={title}
      {...drag}
      onDoubleClick={() => onSave(limits.usual)}
      onKeyDown={onKeyDown}
    />
  );
}
