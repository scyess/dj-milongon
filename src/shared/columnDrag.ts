import type { AutoScrollOptions, Modifier } from "@dnd-kit/core";

/**
 * Keeps a column header being dragged in its row (a tanda's, the
 * library's): it moves sideways only, never over the rows below (the
 * owner's, 2026-12-25). A dnd-kit modifier, as `@dnd-kit/modifiers`'
 * `restrictToHorizontalAxis` is, without the dependency.
 */
export const sidewaysOnly: Modifier = ({ transform }) => ({ ...transform, y: 0 });

/**
 * While a column header is dragged, its table scrolls sideways only (near
 * its edges, as dnd-kit's usual 20%): scrolling up or down would carry the
 * dragged header with it, over the rows.
 */
export const SIDEWAYS_SCROLL: AutoScrollOptions = { threshold: { x: 0.2, y: 0 } };
