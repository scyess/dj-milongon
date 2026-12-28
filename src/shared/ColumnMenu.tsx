import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FocusEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { usePreferencesStore } from "../settings/preferencesStore";
import type { ColumnSet } from "./columnSet";
import { ResetColumns } from "./ResetColumns";
import { ALL_COLUMNS, COLUMNS, hideColumn, showColumn } from "./trackColumns";
import "./popup.css";

/** How far from the window's edges the menu stays. */
const MARGIN = 4;

/**
 * Where a box of `width` by `height` goes for a point (`x`, `y`): there,
 * or moved back in so it stays within a window of `room` (a margin from
 * each edge; its top left corner, if it's larger than the window).
 */
export function withinWindow(
  x: number,
  y: number,
  { width, height }: { width: number; height: number },
  room: { width: number; height: number },
): { left: number; top: number } {
  return {
    left: Math.max(MARGIN, Math.min(x, room.width - width - MARGIN)),
    top: Math.max(MARGIN, Math.min(y, room.height - height - MARGIN)),
  };
}

/**
 * Where the menu opens (the pointer, or under the header the keyboard is
 * on), where the keyboard goes back to (`back`; `fallback` if that's gone,
 * a column hidden from the menu), and whether it was opened in the library
 * (`library`: the menu then counts as in it, for ⌘Z, which asks the page).
 */
type Place = {
  x: number;
  y: number;
  back: HTMLElement | null;
  fallback: HTMLElement | null;
  library: boolean;
};

/**
 * The columns' menu (milestone 18, item 2; the owner's, 2026-12-28, in
 * place of "Columns ▾"): a right-click on a table's column headers (the
 * tandas', the library's), or Shift+F10 or the menu key on one, opens it
 * there. Spread `onContextMenu` on the headers' row, and put `menu` in the
 * table's component (it shows over everything, at the pointer).
 */
export function useColumnMenu(set: ColumnSet, label: string) {
  const [place, setPlace] = useState<Place | null>(null);
  const onContextMenu = (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
    const target = event.target as Element;
    const header = target.closest("th") ?? target;
    let { clientX: x, clientY: y } = event;
    // From the keyboard there's no pointer: under the header.
    if (x === 0 && y === 0) {
      const rect = header.getBoundingClientRect();
      x = rect.left + 8;
      y = rect.bottom;
    }
    const back = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    // The table, if the keyboard has a place on it (the library's), else
    // its first header.
    const table = header.closest<HTMLElement>("table");
    const fallback =
      table && table.tabIndex >= 0 ? table : (table?.querySelector<HTMLElement>("th") ?? null);
    const library = header.closest("[data-library]") !== null;
    setPlace({ x, y, back, fallback, library });
  };
  const menu = place && (
    <ColumnMenu set={set} label={label} place={place} onClose={() => setPlace(null)} />
  );
  return { onContextMenu, menu };
}

/**
 * Which of `set`'s columns show (the title always; one shown goes back to
 * its usual place), each change at once, the menu staying open for more;
 * and "Reset columns", back to the usual ones. It closes as a menu does:
 * Escape or Tab (the keyboard going back where it was), a press anywhere
 * else, the list under it scrolling, the window resized or left. A ⌘ or
 * Ctrl shortcut closes it and goes on to where the keyboard was (⌘Z
 * undoes there).
 */
function ColumnMenu({
  set,
  label,
  place,
  onClose,
}: {
  set: ColumnSet;
  label: string;
  place: Place;
  onClose: () => void;
}) {
  const shown = usePreferencesStore((s) => s.preferences[set.orderKey]);
  const change = usePreferencesStore((s) => s.change);
  const popup = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: place.x, top: place.y });

  // Within the window: moved back in if it would spill past an edge.
  useLayoutEffect(() => {
    const rect = popup.current?.getBoundingClientRect();
    if (!rect) return;
    setAt(
      withinWindow(place.x, place.y, rect, {
        width: window.innerWidth,
        height: window.innerHeight,
      }),
    );
  }, [place.x, place.y]);

  /** The keyboard to its first choice (opened; after a reset, whose button goes off). */
  const focusFirst = () =>
    popup.current?.querySelector<HTMLElement>("input:not(:disabled)")?.focus();
  useEffect(focusFirst, []);

  /** Closes it, and the keyboard back where it was (or to the table, if that's gone). */
  const closing = useRef<(back: boolean) => void>(() => {});
  useEffect(() => {
    closing.current = (back: boolean) => {
      onClose();
      if (!back) return;
      const to = place.back?.isConnected ? place.back : place.fallback;
      to?.focus();
    };
  });

  // A press elsewhere, the list under it scrolling, the window resized or
  // left: it closes, as a menu does.
  useEffect(() => {
    const outside = (target: EventTarget | null) =>
      !popup.current?.contains(target instanceof Node ? target : null);
    const away = (event: Event) => {
      if (outside(event.target)) closing.current(false);
    };
    const gone = () => closing.current(false);
    document.addEventListener("pointerdown", away, true);
    document.addEventListener("scroll", away, true);
    window.addEventListener("resize", gone);
    window.addEventListener("blur", gone);
    return () => {
      document.removeEventListener("pointerdown", away, true);
      document.removeEventListener("scroll", away, true);
      window.removeEventListener("resize", gone);
      window.removeEventListener("blur", gone);
    };
  }, []);

  const toggle = (column: TrackColumn) =>
    void change({
      [set.orderKey]: shown.includes(column)
        ? hideColumn(shown, column)
        : showColumn(shown, column),
    });

  // React passes its events up to the table that opened it (its parent in
  // React, though not on the page): its keys, clicks and focus are its own
  // (Space would preview a library track, Escape clear its selection).
  const own = (event: { stopPropagation: () => void }) => event.stopPropagation();
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.metaKey || event.ctrlKey) {
      // A shortcut: closed, and on to where the keyboard was.
      closing.current(true);
      return;
    }
    event.stopPropagation();
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      closing.current(true);
    }
  };
  const onBlur = (event: FocusEvent) => {
    event.stopPropagation();
    const to = event.relatedTarget;
    if (to instanceof Node && !event.currentTarget.contains(to)) closing.current(false);
  };

  const menu: ReactNode = (
    <div
      ref={popup}
      role="dialog"
      aria-label={label}
      className="popup column-menu"
      style={{ left: at.left, top: at.top }}
      // In the library, as far as the page's checks go (⌘Z, the keyboard's area).
      {...(place.library ? { "data-library": "" } : {})}
      onKeyDown={onKeyDown}
      onFocus={own}
      onBlur={onBlur}
      onClick={own}
      onPointerDown={own}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      <ul className="popup-choices">
        {ALL_COLUMNS.map((column) => (
          <li key={column}>
            <label>
              <input
                type="checkbox"
                checked={shown.includes(column)}
                disabled={column === "title"}
                onChange={() => toggle(column)}
              />
              <span className="popup-value">
                {column === "preview" ? "🎧 Preview" : COLUMNS[column].label}
              </span>
            </label>
          </li>
        ))}
      </ul>
      <ResetColumns
        set={set}
        className="popup-clear"
        title="The usual columns again, in their usual order and widths"
        onReset={focusFirst}
      />
    </div>
  );
  // Over everything: not cut off by the list it's opened from, which scrolls.
  return createPortal(menu, document.body);
}
