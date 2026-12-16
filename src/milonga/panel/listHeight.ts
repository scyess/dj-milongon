import { clampRound } from "../../shared/resize";

/**
 * The cortina list's height, set with the strip under it (Rust keeps it
 * with the app's preferences, within the same limits). In CSS pixels.
 */

/** The owner's minimum (2026-12-15), and the most. */
export const LIST_MIN = 150;
export const LIST_MAX = 2000;

export function clampList(height: number): number {
  return clampRound(height, LIST_MIN, LIST_MAX);
}
