/**
 * What the app's resize handles share (the side panel's border, the cortina
 * list's strip, the tanda columns' dividers): clamping, and the arrow keys.
 */

/** How far the pointer must move before a press counts as a drag, in CSS pixels. */
export const DRAG_THRESHOLD = 3;

/** How far an arrow key moves a handle; with Shift, `RESIZE_BIG_STEP`. */
export const RESIZE_STEP = 10;
export const RESIZE_BIG_STEP = 50;

/** `value` within `low`..`high`, in whole pixels (as the settings keep them). */
export function clampRound(value: number, low: number, high: number): number {
  return Math.round(Math.min(Math.max(value, low), high));
}

/**
 * The step an arrow key asks for: `+RESIZE_STEP` for `more`, `-RESIZE_STEP`
 * for `less` (Shift: `RESIZE_BIG_STEP`); undefined for any other key.
 */
export function arrowStep(
  event: { key: string; shiftKey: boolean },
  less: string,
  more: string,
): number | undefined {
  const step = event.shiftKey ? RESIZE_BIG_STEP : RESIZE_STEP;
  if (event.key === more) return step;
  if (event.key === less) return -step;
  return undefined;
}
