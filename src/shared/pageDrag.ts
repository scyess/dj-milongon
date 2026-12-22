import type { Point } from "../ipc/fileDrop";

/**
 * Things dragged within the page from the library to the milonga: its
 * tracks (taken as files from Finder are), or a saved tanda (always put in
 * as a new tanda). The milonga listens here; the library starts the drags;
 * neither knows the other (the owner's rule: `library/` and `milonga/`
 * don't use each other).
 */
export type PageDragged = { kind: "files"; paths: string[] } | { kind: "savedTanda"; id: string };

export type PageDragHandlers = {
  onOver: (point: Point) => void;
  onLeave: () => void;
  onDrop: (dragged: PageDragged, point: Point) => void;
};

const listeners = new Set<PageDragHandlers>();

/** Listens for things dragged within the page; returns how to stop. */
export function onPageDrag(handlers: PageDragHandlers): () => void {
  listeners.add(handlers);
  return () => listeners.delete(handlers);
}

/** A drag within the page, as it goes. */
export const pageDrag = {
  over: (point: Point) => listeners.forEach((handlers) => handlers.onOver(point)),
  leave: () => listeners.forEach((handlers) => handlers.onLeave()),
  drop: (dragged: PageDragged, point: Point) =>
    listeners.forEach((handlers) => handlers.onDrop(dragged, point)),
};
