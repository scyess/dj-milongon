import { useId, useRef, useState, type ReactNode } from "react";
import { usePreferencesStore } from "../settings/preferencesStore";
import { LibraryDivider } from "./LibraryDivider";
import { LibraryPanel } from "./LibraryPanel";
import { libraryColumns } from "./libraryWidth";

/**
 * The main window's panes: the library on the left (or its folded strip),
 * the border between, and `children` (the milonga) beside it. The width
 * being dragged is kept here, so dragging the border makes only this again,
 * not the milonga.
 */
export function WithLibrary({ children }: { children: ReactNode }) {
  const width = usePreferencesStore((s) => s.preferences.libraryWidth);
  const collapsed = usePreferencesStore((s) => s.preferences.libraryCollapsed);
  /** The library's width while its border is dragged. */
  const [dragged, setDragged] = useState<number | null>(null);
  const panes = useRef<HTMLElement>(null);
  const id = useId();
  return (
    <main
      className="app-panes"
      ref={panes}
      style={{ gridTemplateColumns: libraryColumns(dragged ?? width, collapsed) }}
    >
      <LibraryPanel id={id} />
      {!collapsed && (
        <LibraryDivider body={panes} width={dragged ?? width} onDrag={setDragged} controls={id} />
      )}
      {children}
    </main>
  );
}
