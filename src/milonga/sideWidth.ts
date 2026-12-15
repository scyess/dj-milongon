/**
 * The side panel's width (the DJ drags the border between it and the
 * milonga; Rust keeps it with the app's preferences). In CSS pixels.
 */

import { DEFAULT_PREFERENCES } from "../settings/preferencesStore";

/** The width it starts with (Rust's default), and goes back to on a double-click of the border. */
export const SIDE_DEFAULT = DEFAULT_PREFERENCES.sidePanelWidth;
/** The narrowest it can be. */
export const SIDE_MIN = 260;
/** The widest, as a share of the space beside the milonga's list. */
export const SIDE_MAX_SHARE = 0.6;
/** The border's width: wide enough to grab, and apart from what's beside it. */
export const DIVIDER = 10;
/** How far an arrow key moves the border (with Shift, `BIG_STEP`). */
export const STEP = 10;
export const BIG_STEP = 50;

/** The widest it can be in a body `body` pixels wide (never below the narrowest). */
export function sideMax(body: number): number {
  return Math.max(SIDE_MIN, Math.floor(body * SIDE_MAX_SHARE));
}

/** `width` kept within the limits for a body `body` pixels wide. */
export function clampSide(width: number, body: number): number {
  return Math.round(Math.min(Math.max(width, SIDE_MIN), sideMax(body)));
}

/** The width for the border dragged to `pointerX`, in a body whose right edge is `right`. */
export function sideFromPointer(right: number, pointerX: number): number {
  return right - pointerX - DIVIDER / 2;
}

/**
 * The grid's columns: the milonga, the border, the side panel. CSS keeps
 * the panel within its limits as the window changes, too.
 */
export function sideColumns(width: number): string {
  const max = `${SIDE_MAX_SHARE * 100}%`;
  return `minmax(0, 1fr) ${DIVIDER}px max(${SIDE_MIN}px, min(${width}px, ${max}))`;
}
