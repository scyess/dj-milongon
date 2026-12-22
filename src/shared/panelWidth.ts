/**
 * A panel beside the milonga, resized by dragging its border: the side
 * panel on the right, the library on the left. Its limits, and following
 * the pointer. In CSS pixels.
 */

import { clampRound } from "./resize";

/** A panel's limits. */
export type PanelLimits = {
  /** The width it starts with, and goes back to on a double-click of the border. */
  usual: number;
  /** The narrowest it can be. */
  min: number;
  /** The widest, as a share of the body it's in. */
  maxShare: number;
};

/** Which side of its body the panel is on. */
export type PanelEdge = "left" | "right";

/** The border's width: wide enough to grab, and apart from what's beside it. */
export const DIVIDER = 10;

/** A folded panel's strip, its width (fold.css's `.fold-strip`): the same in every row of a grid. */
export const FOLD_STRIP = 34;

/** The widest it can be in a body `body` pixels wide (never below the narrowest). */
export function panelMax(body: number, limits: PanelLimits): number {
  return Math.max(limits.min, Math.floor(body * limits.maxShare));
}

/** `width` kept within the limits for a body `body` pixels wide. */
export function clampPanel(width: number, body: number, limits: PanelLimits): number {
  return clampRound(width, limits.min, panelMax(body, limits));
}

/**
 * The width for the border dragged to `pointerX`, the pointer holding it by
 * its middle, in a body spanning `left`..`right`.
 */
export function panelFromPointer(
  body: { left: number; right: number },
  pointerX: number,
  edge: PanelEdge,
): number {
  return edge === "right"
    ? body.right - pointerX - DIVIDER / 2
    : pointerX - body.left - DIVIDER / 2;
}

/** The panel's grid column: CSS keeps it within its limits as the window changes, too. */
export function panelColumn(width: number, limits: PanelLimits): string {
  return `max(${limits.min}px, min(${width}px, ${limits.maxShare * 100}%))`;
}
