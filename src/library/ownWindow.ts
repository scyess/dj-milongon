import { dragFiles, savedTandaDragFile } from "../ipc/libraryWindow";
import { message } from "../shared/message";
import type { PageDragged } from "../shared/pageDrag";

/**
 * The library's own window (popped out of the main window): whether this
 * page is it, and its drags. Pointer events don't cross windows, so a
 * drag from it is the system's, of files, which the main window takes as
 * a drop from Finder: tracks as their files, a saved tanda as the small
 * file naming it (Rust writes it as the drag starts).
 */

let own = false;
/** Counts its drags: the latest's number while under way, or just ended (see `dragOut`). */
let drags = 0;
/** The drag under way (or just ended), if any: its number. */
let dragging: number | null = null;
/** Saved tandas' drag files, asked for as their row is pressed (by id). */
const prepared = new Map<string, Promise<string>>();

/** This page is the library's own window (its entry says so, once; tests say otherwise again). */
export function markOwnWindow(is = true) {
  own = is;
  prepared.clear();
}

export function isOwnWindow(): boolean {
  return own;
}

/** Whether a drop on this window is its own drag let go over itself: not a drop. */
export function isOwnDrag(): boolean {
  return dragging !== null;
}

/**
 * A saved tanda's row pressed in this window: its drag file is asked for
 * now, so a drag starting from it is one call to the system (the button
 * may be let go during a second).
 */
export function prepareTandaDrag(id: string) {
  if (!own || prepared.has(id)) return;
  const file = savedTandaDragFile(id);
  prepared.set(id, file);
  // Asked again next time if it failed (a removed tanda, a full disk).
  file.catch(() => prepared.delete(id));
}

/**
 * The image under the pointer: the drag's label, drawn (a PNG, as the
 * system wants), or a pixel where the page can't draw.
 */
export function dragImage(label: string): string {
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d");
  if (!context) return BLANK_PNG;
  const font = "13px system-ui, sans-serif";
  context.font = font;
  const width = Math.min(320, Math.ceil(context.measureText(label).width) + 20);
  canvas.width = width * 2;
  canvas.height = 52;
  context.scale(2, 2);
  context.fillStyle = "rgba(40, 40, 46, 0.9)";
  context.beginPath();
  context.roundRect(0, 0, width, 26, 6);
  context.fill();
  context.font = font;
  context.fillStyle = "#ffffff";
  context.textBaseline = "middle";
  context.fillText(label, 10, 13, width - 20);
  return canvas.toDataURL("image/png");
}

/** A transparent pixel. */
const BLANK_PNG =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

/**
 * Drags `dragged` out of this window, by the system's drag: what went
 * wrong, if anything (null once it's under way and over).
 */
export async function dragOut(dragged: PageDragged, label: string): Promise<string | null> {
  const mine = ++drags;
  try {
    const paths =
      dragged.kind === "files"
        ? dragged.paths
        : [await (prepared.get(dragged.id) ?? savedTandaDragFile(dragged.id))];
    dragging = mine;
    // Let go over this window, its own drop event may come just after; a
    // later drag's flag is its own.
    await dragFiles(paths, dragImage(label), () => {
      setTimeout(() => {
        if (dragging === mine) dragging = null;
      }, 500);
    });
    return null;
  } catch (err) {
    if (dragging === mine) dragging = null;
    return message(err);
  }
}
