import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";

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

/** How to turn the platform's drag position into CSS pixels. */
export type Platform = {
  /** Windows reports physical pixels; macOS reports points. */
  windows: boolean;
  /** Physical pixels per CSS pixel (2 on Retina). */
  scale: number;
  /**
   * How far below the top of the native webview the page starts, in points.
   * On recent macOS the webview covers the title bar while WebKit lays the
   * page out below it. 0 when the page fills the webview (e.g. full screen).
   */
  topInset: number;
};

/**
 * Listens for files dragged from Finder onto the window.
 *
 * This is Tauri's native drag and drop, not the browser's: the browser's
 * version doesn't expose file paths, and we need paths, not file contents.
 */
export function onFileDrop(handlers: FileDropHandlers): Promise<UnlistenFn> {
  const platform: Platform = {
    windows: navigator.userAgent.includes("Windows"),
    scale: window.devicePixelRatio || 1,
    topInset: 0,
  };
  const measure = () =>
    nativeHeight()
      .then((height) => {
        platform.topInset = Math.max(0, height - window.innerHeight);
      })
      .catch(() => {}); // keep the last value; a drop slightly off beats no drop
  void measure();

  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    // `payload.type` narrows the union type, like pattern matching on a
    // sealed interface in Java: inside each case TypeScript knows which fields exist.
    switch (payload.type) {
      case "enter":
        // Re-measure each drag: resizing or entering full screen changes it.
        void measure();
        handlers.onOver(toCssPixels(payload.position, platform));
        break;
      case "over":
        handlers.onOver(toCssPixels(payload.position, platform));
        break;
      case "leave":
        handlers.onLeave();
        break;
      case "drop":
        handlers.onDrop(payload.paths, toCssPixels(payload.position, platform));
        break;
    }
  });
}

/**
 * The native webview's height in points: the same frame wry measures drag
 * positions in. Comparing it with the page height gives the inset, whatever
 * the macOS version does with the title bar. (Outer minus inner window size
 * doesn't work: when the webview covers the title bar, the two are equal.)
 */
async function nativeHeight(): Promise<number> {
  const [size, scale] = await Promise.all([
    getCurrentWebview().size(),
    getCurrentWindow().scaleFactor(),
  ]);
  return size.height / scale;
}

/**
 * Converts Tauri's drag position to CSS pixels.
 *
 * Tauri labels the position "physical", but passes on whatever the platform's
 * webview reports (checked in wry 0.58 / tauri-runtime-wry 2.13):
 * - macOS reports points, which already equal CSS pixels, but measured from
 *   the top of the native webview. On recent macOS the webview covers the
 *   title bar and the page starts below it, so drops landed about one title
 *   bar (~30pt) below the cursor. We subtract that inset.
 * - Windows reports real physical pixels relative to the content, which must
 *   be divided by the scale. (To verify on the Windows build, milestone 7.)
 */
export function toCssPixels(position: Point, platform: Platform): Point {
  if (platform.windows) {
    return { x: position.x / platform.scale, y: position.y / platform.scale };
  }
  return { x: position.x, y: position.y - platform.topInset };
}
