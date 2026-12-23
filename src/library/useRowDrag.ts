import { useEffect, useRef, type PointerEvent } from "react";
import { create } from "zustand";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { Point } from "../ipc/fileDrop";
import { clickMode } from "../shared/clickMode";
import { pageDrag, type PageDragged } from "../shared/pageDrag";
import { dragOut, isOwnWindow } from "./ownWindow";
import { useLibraryStore } from "./libraryStore";

/** How far the pointer must move before a press on a row is a drag (as in a tanda). */
const DRAG_DISTANCE = 5;

/** What's being dragged, and where the pointer is: only the label follows it. */
export type RowDrag = { dragged: PageDragged; label: string; x: number; y: number };

/** What a row's drag takes, once it starts (null: nothing, a missing track's). */
export type DragStart = () => { dragged: PageDragged; label: string } | null;

/**
 * The drag under way, if any: a store of its own, so only the label that
 * follows the pointer is made again at each move, not the list.
 */
export const useRowDragStore = create<{ drag: RowDrag | null }>()(() => ({ drag: null }));

/**
 * The tracks a drag from `track`'s row takes: the selected ones (shown, in
 * their order) if it's one of them, else just it; never a missing one
 * (it can't be played: the owner's rule).
 */
export function draggedTracks(
  track: LibraryTrack,
  visible: LibraryTrack[],
  selected: string[],
): LibraryTrack[] {
  const chosen = new Set(selected);
  const tracks = chosen.has(track.path) ? visible.filter((t) => chosen.has(t.path)) : [track];
  return tracks.filter((t) => !t.missing);
}

/** Whether `point` is inside the window (outside it, a drag is let go of nowhere). */
function inWindow({ x, y }: Point): boolean {
  return x >= 0 && y >= 0 && x < window.innerWidth && y < window.innerHeight;
}

/** What a drag from a track's row takes: its tracks (`draggedTracks`), as files. */
export function tracksDrag(track: LibraryTrack): DragStart {
  return () => {
    const { visible, selected } = useLibraryStore.getState();
    const tracks = draggedTracks(track, visible, selected);
    if (tracks.length === 0) return null;
    const label = tracks.length === 1 ? tracks[0].title : `${tracks.length} tracks`;
    return { dragged: { kind: "files", paths: tracks.map((t) => t.path) }, label };
  };
}

/**
 * Dragging from the library into the milonga: tracks (into a tanda, a
 * cortina slot, a new tanda, as files from Finder), or a saved tanda
 * (always a new tanda): pressed on a row and moved a few pixels,
 * the drag starts; where it's let go, the milonga takes them (through
 * `pageDrag`; from the library's own window, by the system's drag:
 * `ownWindow.ts`). Escape, letting go outside the window, or losing the button
 * (a menu, a touch turned scroll, another app) cancels it. A press that
 * doesn't move stays a click; the click that ends a drag is ignored.
 */
export function useRowDrag() {
  /** Where the pointer was pressed, and what it would drag, until it moves or lets go. */
  const pressed = useRef<{ start: DragStart; x: number; y: number } | null>(null);
  /** A drag just ended: the click it makes on a row is not a click. */
  const justDragged = useRef(false);

  useEffect(() => {
    const dragging = () => useRowDragStore.getState().drag;
    const set = (drag: RowDrag | null) => useRowDragStore.setState({ drag });
    const end = () => {
      pressed.current = null;
      document.body.classList.remove("dragging-tracks");
      set(null);
    };
    /** Stops a drag (or a press that might have become one) with nothing dropped. */
    const cancel = () => {
      if (dragging()) pageDrag.leave();
      end();
    };
    const move = (event: globalThis.PointerEvent) => {
      // The button let go of where it wasn't heard: no drag goes on.
      if ((event.buttons & 1) === 0) return cancel();
      const point = { x: event.clientX, y: event.clientY };
      const drag = dragging();
      if (drag) {
        set({ ...drag, ...point });
        if (inWindow(point)) pageDrag.over(point);
        else pageDrag.leave();
        return;
      }
      const start = pressed.current;
      if (!start) return;
      if (Math.hypot(point.x - start.x, point.y - start.y) < DRAG_DISTANCE) return;
      const taken = start.start();
      pressed.current = null;
      if (!taken) return;
      if (isOwnWindow()) {
        // The library's own window: the system's drag, to the main window.
        justDragged.current = true;
        void dragOut(taken.dragged, taken.label).then((error) => {
          if (error) useLibraryStore.setState({ error });
        });
        return;
      }
      document.body.classList.add("dragging-tracks");
      // Text selected before the drag began (those first pixels) goes.
      window.getSelection()?.removeAllRanges();
      set({ ...taken, ...point });
      pageDrag.over(point);
    };
    const up = (event: globalThis.PointerEvent) => {
      const drag = dragging();
      if (drag) {
        justDragged.current = true;
        const point = { x: event.clientX, y: event.clientY };
        if (inWindow(point)) pageDrag.drop(drag.dragged, point);
        else pageDrag.leave();
      }
      end();
    };
    const key = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !dragging()) return;
      // Only the drag's: not the list's selection, nor the milonga's.
      event.preventDefault();
      event.stopPropagation();
      justDragged.current = true;
      cancel();
    };
    // A drag is a drag: no text is selected on the way (pressed on a row,
    // the pointer passing over the milonga would select its text).
    const noSelecting = (event: Event) => {
      if (pressed.current || dragging()) event.preventDefault();
    };
    document.addEventListener("selectstart", noSelecting);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("blur", cancel);
    window.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("selectstart", noSelecting);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("blur", cancel);
      window.removeEventListener("keydown", key, true);
      cancel();
    };
  }, []);

  /**
   * A row pressed: the drag may start from it (not a right-click, Ctrl-click
   * on a Mac included), taking what `start` says once it does.
   */
  const press = (start: DragStart) => (event: PointerEvent<HTMLElement>) => {
    justDragged.current = false;
    if (event.button !== 0 || clickMode(event) === null) return;
    pressed.current = { start, x: event.clientX, y: event.clientY };
  };

  /** Whether the click now ends a drag (so it isn't a click on its row). Asked once. */
  const endsDrag = () => {
    const ended = justDragged.current;
    justDragged.current = false;
    return ended;
  };

  return { press, endsDrag };
}
