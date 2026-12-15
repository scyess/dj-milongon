import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type RefObject,
} from "react";
import { usePreferencesStore } from "../settings/preferencesStore";
import {
  BIG_STEP,
  clampSide,
  SIDE_DEFAULT,
  SIDE_MIN,
  sideFromPointer,
  sideMax,
  STEP,
} from "./sideWidth";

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
 * The body's width, followed as the window changes (0 until it's known, or
 * where there's no ResizeObserver, as in the tests).
 */
function useWidthOf(body: RefObject<HTMLDivElement | null>): number {
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const node = body.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    // It reports the size once at the start, then on every change.
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    observer.observe(node);
    return () => observer.disconnect();
  }, [body]);
  return width;
}

/**
 * The border between the milonga and the side panel: drag it to resize the
 * panel (saved for the app once let go), double-click it to go back to the
 * default width, or move it with the arrow keys (Shift: further). It's a
 * strip of its own, so a double-click on it can't land on a track.
 */
export function SideDivider({ body, width, onDrag, controls }: Props) {
  const change = usePreferencesStore((s) => s.change);
  /** The width being dragged to, from the press until it's let go. */
  const dragged = useRef<number | null>(null);
  /** The pointer moved since the press: only then is the width saved. */
  const moved = useRef(false);
  const bodyWidth = useWidthOf(body);

  const limit = (next: number, within: number) => clampSide(next, within || Infinity);
  const shown = limit(width, bodyWidth);
  const save = (next: number) => void change({ sidePanelWidth: next });
  /** The body's width now (handlers read it live: the window may have changed). */
  const liveWidth = () => body.current?.getBoundingClientRect().width ?? 0;

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    // The main button only; Control-click is macOS's right-click (its menu
    // would swallow the release).
    if (event.button !== 0 || event.ctrlKey) return;
    event.preventDefault(); // no text selection while dragging
    event.currentTarget.setPointerCapture(event.pointerId);
    dragged.current = limit(width, liveWidth());
    moved.current = false;
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const rect = body.current?.getBoundingClientRect();
    if (dragged.current === null || !rect) return;
    // No button held any more (a release the page never saw): it's over.
    if (event.buttons === 0) return end(true);
    dragged.current = limit(sideFromPointer(rect.right, event.clientX), rect.width);
    moved.current = true;
    onDrag(dragged.current);
  };
  /** The drag ends, however the pointer let go: saved if it moved (`keep`). */
  const end = (keep: boolean) => {
    const next = dragged.current;
    if (next === null) return;
    dragged.current = null;
    // Saved (and shown at once by the store) before the dragged width goes.
    // Compared with the saved width: `width` is the dragged one by now.
    const saved = usePreferencesStore.getState().preferences.sidePanelWidth;
    if (keep && moved.current && next !== saved) save(next);
    onDrag(null);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? BIG_STEP : STEP;
    // Left moves the border left: the panel, on the right, grows.
    const by = { ArrowLeft: step, ArrowRight: -step }[event.key];
    if (by === undefined) return;
    event.preventDefault();
    const within = liveWidth();
    const from = limit(width, within);
    const next = limit(from + by, within);
    if (next !== from) save(next);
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
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={() => end(true)}
      // A cancelled drag (the system took the pointer) changes nothing; a
      // lost capture (a menu, the window losing focus) keeps what was dragged.
      onPointerCancel={() => end(false)}
      onLostPointerCapture={() => end(true)}
      onDoubleClick={() => save(SIDE_DEFAULT)}
      onKeyDown={onKeyDown}
    />
  );
}
