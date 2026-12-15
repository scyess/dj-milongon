import { useEffect, useState, type RefObject } from "react";

/** How far the pointer must move before a press counts as a drag, in CSS pixels. */
export const DRAG_THRESHOLD = 3;

/**
 * An element's size, followed as it changes (0 × 0 until it's known, or
 * where there's no ResizeObserver, as in the tests).
 */
export function useSize(ref: RefObject<HTMLElement | null>): { width: number; height: number } {
  const [size, setSize] = useState({ width: 0, height: 0 });
  useEffect(() => {
    const node = ref.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    // It reports the size once at the start, then on every change. The
    // border box: what getBoundingClientRect gives, and what a height sets
    // (box-sizing: border-box).
    const observer = new ResizeObserver(([entry]) => {
      const box = entry.borderBoxSize?.[0];
      setSize(
        box
          ? { width: box.inlineSize, height: box.blockSize }
          : { width: entry.contentRect.width, height: entry.contentRect.height },
      );
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [ref]);
  return size;
}
