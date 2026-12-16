import { useEffect, useRef, type PointerEvent } from "react";
import { DRAG_THRESHOLD } from "./resize";

type Options<S, T> = {
  /** Along which axis the pointer resizes. */
  axis: "x" | "y";
  /**
   * At the press: what the drag starts from (measured then), or null not to
   * start one.
   */
  begin: (event: PointerEvent<HTMLElement>) => S | null;
  /** The value for the pointer `by` px from the press (once past DRAG_THRESHOLD). */
  move: (from: S, by: number) => T;
  /** Shows a value live; null when the drag ends (also if the handle goes mid-drag). */
  onLive: (value: T | null) => void;
  /** The value a drag that moved ended on (not called for a click or a cancel). */
  onCommit: (value: T) => void;
  /** Keeps presses from what's around the handle (a header that moves its column). */
  isolate?: boolean;
};

type Drag<S, T> = { from: S; at: number; value: T | null };

/**
 * Dragging a resize handle, as every handle in the app does: the main
 * button only (Control-click is macOS's right-click); no text selection;
 * the pointer captured; a press counts as a drag only once it moves
 * DRAG_THRESHOLD px; the drag ends however the pointer goes (let go, or no
 * button held any more: saved; cancelled by the system: not; capture lost,
 * to a menu say: saved); and a handle gone mid-drag takes its live value
 * with it. Returns the handle's pointer handlers.
 */
export function useDragResize<S, T>(options: Options<S, T>) {
  // The latest options: the handlers see this render's callbacks.
  const latest = useRef(options);
  useEffect(() => {
    latest.current = options;
  });
  const drag = useRef<Drag<S, T> | null>(null);

  const end = (keep: boolean) => {
    const done = drag.current;
    if (!done) return;
    drag.current = null;
    // Saved (and shown at once, optimistically) before the live value goes.
    if (keep && done.value !== null) latest.current.onCommit(done.value);
    latest.current.onLive(null);
  };

  // Gone mid-drag: no live value left behind.
  useEffect(
    () => () => {
      if (drag.current) latest.current.onLive(null);
    },
    [],
  );

  const position = (event: PointerEvent<HTMLElement>) =>
    latest.current.axis === "x" ? event.clientX : event.clientY;

  return {
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      if (latest.current.isolate) event.stopPropagation();
      if (event.button !== 0 || event.ctrlKey) return;
      const from = latest.current.begin(event);
      if (from === null) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      drag.current = { from, at: position(event), value: null };
    },
    onPointerMove: (event: PointerEvent<HTMLElement>) => {
      const current = drag.current;
      if (!current) return;
      // No button held any more (a release the page never saw): it's over.
      if (event.buttons === 0) return end(true);
      const by = position(event) - current.at;
      if (current.value === null && Math.abs(by) < DRAG_THRESHOLD) return;
      current.value = latest.current.move(current.from, by);
      latest.current.onLive(current.value);
    },
    onPointerUp: () => end(true),
    onPointerCancel: () => end(false),
    onLostPointerCapture: () => end(true),
  };
}
