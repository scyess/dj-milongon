import type { Point } from "../ipc/fileDrop";

/**
 * Marks an area beside the milonga (the library) that takes files dropped
 * from Finder itself: the milonga leaves drops there alone. Every listener
 * hears every native drop (`onFileDrop`), so each looks where it landed.
 */
export const OWN_DROP_ATTRIBUTE = "data-own-drop";

/**
 * Marks an area with keys of its own (Delete, Escape, ⌘A on its own
 * selection): the milonga's window-wide keys leave it alone.
 */
export const OWN_KEYS_ATTRIBUTE = "data-own-keys";

/** Whether `point` is over an area that takes drops itself. */
export function overOwnDrop(point: Point): boolean {
  return document.elementFromPoint(point.x, point.y)?.closest(`[${OWN_DROP_ATTRIBUTE}]`) != null;
}

/** Whether `target` is in an area with keys of its own. */
export function inOwnKeys(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest(`[${OWN_KEYS_ATTRIBUTE}]`) != null;
}
