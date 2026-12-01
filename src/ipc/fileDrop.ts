import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

/** A point in CSS pixels, relative to the window's content. */
export type Point = { x: number; y: number };

export type FileDropHandlers = {
  /** Files are being dragged over the window, at `point`. */
  onOver: (point: Point) => void;
  /** The drag left the window, or was cancelled. */
  onLeave: () => void;
  /** Files were dropped at `point`; `paths` are absolute, in Finder's order. */
  onDrop: (paths: string[], point: Point) => void;
};

/**
 * Listens for files dragged from Finder onto the window.
 *
 * This is Tauri's native drag and drop, not the browser's: the browser's
 * version doesn't expose file paths, and we need paths, not file contents.
 */
export function onFileDrop(handlers: FileDropHandlers): Promise<UnlistenFn> {
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    // `payload.type` narrows the union type, like pattern matching on a
    // sealed interface in Java: inside each case TypeScript knows which fields exist.
    switch (payload.type) {
      case "enter":
      case "over":
        handlers.onOver(toCssPixels(payload.position));
        break;
      case "leave":
        handlers.onLeave();
        break;
      case "drop":
        handlers.onDrop(payload.paths, toCssPixels(payload.position));
        break;
    }
  });
}

/** Tauri reports physical pixels; the DOM uses CSS pixels (2× fewer on Retina screens). */
function toCssPixels(position: Point): Point {
  const scale = window.devicePixelRatio || 1;
  return { x: position.x / scale, y: position.y / scale };
}
