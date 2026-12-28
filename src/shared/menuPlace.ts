import type { MouseEvent } from "react";

/**
 * Where a right-click menu opens for `event`: where the pointer is (none:
 * the system's own place), or, from the keyboard (Shift+F10, the menu key:
 * no pointer, at 0, 0), under the element it's for, a little in.
 */
export function menuPlace(event: MouseEvent<Element>): { x: number; y: number } | undefined {
  if (event.clientX !== 0 || event.clientY !== 0) return undefined;
  const rect = event.currentTarget.getBoundingClientRect();
  return { x: rect.left + 12, y: rect.bottom };
}
