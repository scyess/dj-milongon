/**
 * The library panel's width, on the milonga's left (the DJ drags the
 * border between them; Rust keeps it with the app's preferences), and the
 * main window's columns with it open or folded away.
 */

import { DEFAULT_PREFERENCES } from "../settings/preferencesStore";
import { DIVIDER, FOLD_STRIP, panelColumn, type PanelLimits } from "../shared/panelWidth";

export const LIBRARY_LIMITS: PanelLimits = {
  usual: DEFAULT_PREFERENCES.libraryWidth,
  min: 220,
  maxShare: 0.7,
};

/** The main window's columns: the library (or its folded strip), its border, the milonga. */
export function libraryColumns(width: number, collapsed: boolean): string {
  return collapsed
    ? `${FOLD_STRIP}px minmax(0, 1fr)`
    : `${panelColumn(width, LIBRARY_LIMITS)} ${DIVIDER}px minmax(0, 1fr)`;
}
