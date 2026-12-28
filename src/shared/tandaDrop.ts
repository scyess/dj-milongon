import { create } from "zustand";

/**
 * Marks where a tanda dragged from the milonga goes into the library
 * beside it: anywhere in it, open or folded to its strip (milestone 18,
 * item 3; the owner's, 2026-12-28). The milonga finds it under the
 * pointer; the library marks it, and shows it while a tanda is over it.
 * They meet here, as a drag the other way meets in `pageDrag.ts`.
 */
export const TANDA_DROP_ATTRIBUTE = "data-tanda-drop";

/** Whether a tanda dragged from the milonga is over the library now. */
export const useTandaDropStore = create<{ over: boolean }>(() => ({ over: false }));

/**
 * Whether (`x`, `y`), in the window, is over where a tanda goes into the
 * library. By the areas' bounds, not what's on top there: the dragged
 * tanda's picture, under the pointer, covers what it's over.
 */
export function overTandaDrop(x: number, y: number): boolean {
  return Array.from(document.querySelectorAll(`[${TANDA_DROP_ATTRIBUTE}]`)).some((area) => {
    const { left, right, top, bottom } = area.getBoundingClientRect();
    return x >= left && x < right && y >= top && y < bottom;
  });
}

/** How the library shows where a tanda dropped into it goes (App wires it). */
let dropped: () => void = () => {};

/** Says how the library shows its saved tandas once a tanda is dropped into it (`library/reveal.ts`'s). */
export function whenTandaDropped(show: () => void) {
  dropped = show;
}

/** A tanda was dropped into the library: it shows its Tandas tab, where it goes. */
export function tandaDropped() {
  dropped();
}
