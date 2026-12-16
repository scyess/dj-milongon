import type { Focus } from "../ipc/bindings/Focus";

/** Marks a track row, tanda or cortina slot with its id (Rust's `ItemId`). */
export const REVEAL_ITEM = "data-item-id";

/** Marks a part of the window a change shows in: "title", "settings", "display". */
export const REVEAL_SECTION = "data-reveal";

/**
 * Brings an undone or redone change into view (the owner's request,
 * 2026-12-16): scrolls to it, and highlights it very briefly and subtly.
 * The selection and the side panel's tab are the store's to set first; an
 * addition undone is only scrolled to (where it was), not highlighted.
 */
export function reveal(focus: Focus, root: ParentNode = document) {
  const item = (id: unknown) => root.querySelector(`[${REVEAL_ITEM}="${String(id)}"]`);
  const section = (name: string) => root.querySelector(`[${REVEAL_SECTION}="${name}"]`);
  const shown: (Element | null)[] = [];
  switch (focus.kind) {
    case "title":
      shown.push(section("title"));
      break;
    case "milonga":
      shown.push(section(focus.section));
      break;
    case "item":
      shown.push(item(focus.id));
      if (focus.section) shown.push(section(focus.section));
      break;
    case "place":
      if (focus.id !== null && focus.id !== undefined) scrollTo(item(focus.id));
      return;
  }
  for (const element of shown) {
    scrollTo(element);
    if (element) flash(element);
  }
}

function scrollTo(element: Element | null) {
  // Not in jsdom (the tests).
  element?.scrollIntoView?.({ block: "nearest" });
}

/**
 * A very brief, subtle tint (the owner's wish), fading out over 0.6 s. With
 * the Web Animations API, not a class: React owns the element's classes,
 * and a redraw meanwhile would cut it short.
 */
function flash(element: Element) {
  const accent = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
  // Not in jsdom (the tests).
  element.animate?.(
    [{ backgroundColor: `color-mix(in srgb, ${accent || "currentColor"} 14%, transparent)` }],
    { duration: 600, easing: "ease-out" },
  );
}
