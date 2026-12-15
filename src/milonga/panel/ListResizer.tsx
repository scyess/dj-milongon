import { useEffect, useRef, type KeyboardEvent, type PointerEvent, type RefObject } from "react";
import { usePreferencesStore } from "../../settings/preferencesStore";
import { DRAG_THRESHOLD, useSize } from "../../shared/useSize";

/** The cortina list's limits, in CSS pixels (the owner's minimum: 150). */
export const LIST_MIN = 150;
export const LIST_MAX = 2000;
/** How far an arrow key moves the strip (with Shift, `LIST_BIG_STEP`). */
export const LIST_STEP = 10;
export const LIST_BIG_STEP = 50;

export function clampList(height: number): number {
  return Math.round(Math.min(Math.max(height, LIST_MIN), LIST_MAX));
}

type Props = {
  /** The list it resizes. */
  list: RefObject<HTMLElement | null>;
  /** The list's height as set (while dragging, the dragged one); null: its usual height. */
  height: number | null;
  /** Shows a height while the strip is dragged (null: back to the saved one). */
  onDrag: (height: number | null) => void;
  /** The list's id. */
  controls?: string;
};

/**
 * The strip under the cortina folder's list: drag it to make the list
 * taller or shorter (saved for the app once let go), double-click it for
 * the list's usual height, or focus it and use ↑/↓ (Shift: further). The
 * arrows still scroll the list when the focus is inside it. Like the side
 * panel's border (SideDivider).
 */
export function ListResizer({ list, height, onDrag, controls }: Props) {
  const change = usePreferencesStore((s) => s.change);
  const measured = useSize(list).height;
  /** Where the drag started: the pointer's y and the list's height then. */
  const start = useRef<{ y: number; height: number } | null>(null);
  /** The height dragged to, once the pointer moved past DRAG_THRESHOLD. */
  const dragged = useRef<number | null>(null);

  // Gone mid-drag (the list emptied on a refresh): the dragged height goes
  // too. Only then: the latest `onDrag`, from a ref, so a new one each
  // render doesn't end the drag.
  const latestOnDrag = useRef(onDrag);
  useEffect(() => {
    latestOnDrag.current = onDrag;
  });
  useEffect(() => () => latestOnDrag.current(null), []);

  const listHeight = () => list.current?.getBoundingClientRect().height ?? LIST_MIN;
  const saved = () => usePreferencesStore.getState().preferences.cortinaListHeight ?? null;
  const save = (next: number | null) => void change({ cortinaListHeight: next });

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    // The main button only; Control-click is macOS's right-click.
    if (event.button !== 0 || event.ctrlKey) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    start.current = { y: event.clientY, height: listHeight() };
    dragged.current = null;
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const from = start.current;
    if (!from) return;
    // No button held any more (a release the page never saw): it's over.
    if (event.buttons === 0) return end(true);
    const by = event.clientY - from.y;
    // A click that wobbled isn't a drag: it would fix the list's height.
    if (dragged.current === null && Math.abs(by) < DRAG_THRESHOLD) return;
    dragged.current = clampList(from.height + by);
    onDrag(dragged.current);
  };
  /**
   * The drag ends, however the pointer let go: saved if it moved (`keep`).
   * A cancelled drag (the system took the pointer) changes nothing; a lost
   * capture (a menu, the window losing focus) keeps what was dragged.
   */
  const end = (keep: boolean) => {
    if (!start.current) return;
    start.current = null;
    const next = dragged.current;
    dragged.current = null;
    // Compared with the saved height: `height` is the dragged one by now.
    if (keep && next !== null && next !== saved()) save(next);
    onDrag(null);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? LIST_BIG_STEP : LIST_STEP;
    const by = { ArrowUp: -step, ArrowDown: step }[event.key];
    if (by === undefined) return;
    event.preventDefault();
    const now = height ?? listHeight();
    // A short folder's list, below the minimum: shorter can't be done
    // (it would jump to the minimum, taller).
    if (by < 0 && now <= LIST_MIN) return;
    const next = clampList(now + by);
    if (next !== saved()) save(next);
  };

  const shown = Math.round(height ?? measured);
  return (
    <div
      className="list-resizer"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Cortina list height"
      aria-controls={controls}
      aria-valuenow={shown || LIST_MIN}
      aria-valuetext={height === null ? "usual height" : `${shown} pixels`}
      aria-valuemin={LIST_MIN}
      aria-valuemax={LIST_MAX}
      tabIndex={0}
      title="Drag to resize the list (double-click: back to its usual height)"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={() => end(true)}
      onPointerCancel={() => end(false)}
      onLostPointerCapture={() => end(true)}
      onDoubleClick={() => save(null)}
      onKeyDown={onKeyDown}
    />
  );
}
