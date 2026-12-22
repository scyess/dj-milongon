import type { FileDropHandlers, Point } from "../ipc/fileDrop";

/**
 * Tracks dragged within the page (the library's rows) to where files from
 * Finder can go: the milonga listens here with the same handlers it gives
 * Finder's drops (`onFileDrop`), so a library track lands exactly as a
 * file from Finder does. The library starts the drags; neither knows the
 * other (the owner's rule: `library/` and `milonga/` don't use each other).
 */
const listeners = new Set<FileDropHandlers>();

/** Listens for tracks dragged within the page; returns how to stop. */
export function onPageDrag(handlers: FileDropHandlers): () => void {
  listeners.add(handlers);
  return () => listeners.delete(handlers);
}

/** A drag within the page, as it goes. */
export const pageDrag = {
  over: (point: Point) => listeners.forEach((handlers) => handlers.onOver(point)),
  leave: () => listeners.forEach((handlers) => handlers.onLeave()),
  drop: (paths: string[], point: Point) =>
    listeners.forEach((handlers) => handlers.onDrop(paths, point)),
};
