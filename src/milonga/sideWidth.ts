/**
 * The side panel's width (the DJ drags the border between it and the
 * milonga; Rust keeps it with the app's preferences). In CSS pixels. The
 * rules every panel beside the milonga shares: `shared/panelWidth.ts`.
 */

import { DEFAULT_PREFERENCES } from "../settings/preferencesStore";
import { DIVIDER, FOLD_STRIP, panelColumn, type PanelLimits } from "../shared/panelWidth";

/** It starts 300 wide (Rust's default), and is 260 px to 60% of the space beside the milonga's list. */
export const SIDE_LIMITS: PanelLimits = {
  usual: DEFAULT_PREFERENCES.sidePanelWidth,
  min: 260,
  maxShare: 0.6,
};

/**
 * The grid's columns: the milonga, the border, the side panel (or, folded
 * away, no border and its strip). CSS keeps the panel within its limits as
 * the window changes, too.
 */
export function sideColumns(width: number, collapsed = false): string {
  if (collapsed) return `minmax(0, 1fr) 0 ${FOLD_STRIP}px`;
  return `minmax(0, 1fr) ${DIVIDER}px ${panelColumn(width, SIDE_LIMITS)}`;
}
