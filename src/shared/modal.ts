/**
 * True while a modal window (Settings) is open over the main window. The
 * window-wide keys (⌘N, ⌘O, ⌘S; Delete, Escape on the selection) check it,
 * so they never act on the milonga behind the modal, wherever the focus is.
 */
export function modalOpen(): boolean {
  return document.querySelector('[aria-modal="true"]') !== null;
}
