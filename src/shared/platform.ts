/** Running on a Mac (where ⌘, not Ctrl, goes with clicks and shortcuts). */
export const MAC = typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");

/** Running on Windows (where text's lines end with CR LF, on the clipboard too). */
export const WINDOWS = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");

/** ⌘ on a Mac, Ctrl elsewhere: the key for shortcuts, and for adding a row to the selection. */
export function toggleKey(event: { metaKey: boolean; ctrlKey: boolean }, mac = MAC): boolean {
  return mac ? event.metaKey : event.ctrlKey;
}
