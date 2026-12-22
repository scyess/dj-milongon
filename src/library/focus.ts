import { setLibraryFocus } from "../ipc/library";

/**
 * Where the keyboard is: in the library (its open panel), ⌘Z and the Edit
 * menu's Undo and Redo are the library's own; anywhere else (the folded
 * strip included), the milonga's.
 */
export const LIBRARY_ATTRIBUTE = "data-library";

/** Whether the keyboard is in the library's panel. */
export function libraryHasFocus(): boolean {
  return document.activeElement?.closest(`[${LIBRARY_ATTRIBUTE}]`) != null;
}

/** What Rust was last told, and how many times it's been told. */
let told: boolean | null = null;
let seq = 0;

/**
 * Tells Rust whether the keyboard is in the library, if that changed (its
 * Edit menu follows). Each message is numbered: Rust ignores one that
 * arrives after a later one.
 */
export function tellFocus(focused: boolean) {
  if (focused === told) return;
  told = focused;
  seq += 1;
  setLibraryFocus(focused, seq).catch(() => {});
}

/** For the tests: as at startup. */
export function forgetFocusTold() {
  told = null;
}
