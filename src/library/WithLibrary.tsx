import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { usePreferencesStore } from "../settings/preferencesStore";
import { FoldStrip } from "../shared/FoldStrip";
import { useLibraryWindowStore } from "./libraryWindowStore";
import { LibraryDivider } from "./LibraryDivider";
import { LibraryPanel } from "./LibraryPanel";
import { libraryColumns } from "./libraryWidth";

/**
 * The main window's panes: the library on the left (or its folded strip,
 * or, popped out into its own window, a strip that brings it back), the
 * border between, and `children` (the milonga) beside it. The width
 * being dragged is kept here, so dragging the border makes only this again,
 * not the milonga.
 */
export function WithLibrary({ children }: { children: ReactNode }) {
  const width = usePreferencesStore((s) => s.preferences.libraryWidth);
  const folded = usePreferencesStore((s) => s.preferences.libraryCollapsed);
  const away = useLibraryWindowStore((s) => s.open);
  const windowError = useLibraryWindowStore((s) => s.error);
  const collapsed = folded || away;
  /** The library's width while its border is dragged. */
  const [dragged, setDragged] = useState<number | null>(null);
  const panes = useRef<HTMLElement>(null);
  const id = useId();
  useEffect(() => useLibraryWindowStore.getState().follow(), []);
  return (
    <main
      className="app-panes"
      ref={panes}
      style={{ gridTemplateColumns: libraryColumns(dragged ?? width, collapsed) }}
    >
      {away ? (
        <FoldStrip
          id={id}
          name="Library"
          icon="📚"
          action="Put the library back in this window (it's in its own window)"
          onOpen={() => void useLibraryWindowStore.getState().dock()}
          note={windowError}
        />
      ) : (
        <LibraryPanel id={id} />
      )}
      {!collapsed && (
        <LibraryDivider body={panes} width={dragged ?? width} onDrag={setDragged} controls={id} />
      )}
      {children}
    </main>
  );
}
