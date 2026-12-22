import { MAC } from "./platform";

/** How a row was clicked: alone, added or taken out (⌘), or a range (Shift). */
export type ClickMode = "only" | "toggle" | "range";

type Keys = { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean };

/**
 * How a row was clicked: with Shift (a range), ⌘ (Ctrl on Windows and
 * Linux: added or taken out), or plainly. Null with the other key (Ctrl on
 * a Mac, where Ctrl-click is a right-click; the Windows key elsewhere): it
 * does nothing, as on a tanda's header.
 */
export function clickMode(event: Keys, mac = MAC): ClickMode | null {
  if (mac ? event.ctrlKey : event.metaKey) return null;
  if (event.shiftKey) return "range";
  return (mac ? event.metaKey : event.ctrlKey) ? "toggle" : "only";
}

/** Whether a click held Shift, ⌘ or Ctrl: on a tanda's header, it does nothing (tandas are selected alone). */
export function withSelectionKey(event: Keys): boolean {
  return event.shiftKey || event.metaKey || event.ctrlKey;
}
