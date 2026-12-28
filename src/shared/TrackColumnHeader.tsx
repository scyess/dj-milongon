import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { KeyboardEvent } from "react";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { usePreferencesStore } from "../settings/preferencesStore";
import { classNames } from "./classNames";
import { ColumnResizer } from "./ColumnResizer";
import { saveWidths, type ColumnSet } from "./columnSet";
import { draggableDivider, partnerOf } from "./columnWidths";
import { SortMark } from "./SortMark";
import { MAC } from "./platform";
import { COLUMNS } from "./trackColumns";
import "./columnHeader.css";

/** Narrow columns' headers: an icon, not their name (which shows on hover). */
const ICONS: Partial<Record<TrackColumn, string>> = { preview: "🎧", comments: "📄" };

type Props = {
  /** Its id among the table's movable headers (dnd-kit's). */
  id: string;
  column: TrackColumn;
  /** The table's columns, in order: which divider can be dragged, and what gives way. */
  columns: readonly TrackColumn[];
  set: ColumnSet;
  /** Its tooltip. */
  title: string;
  /** A list sorted by its columns (the library's): how this one is, and its click. */
  sort?: { word: "ascending" | "descending" | null; onSort: () => void };
};

/**
 * A track column's header (a tanda's, the library's): dragged (or picked
 * up from the keyboard and moved with the arrow keys) to another place
 * among its table's headers, it moves its column (the table saves the
 * order for the app); its right edge resizes it. With `sort`, a click (or
 * Enter) sorts by it, and ▲ or ▼ shows how.
 */
export function TrackColumnHeader({ id, column, columns, set, title, sort }: Props) {
  const saved = usePreferencesStore((s) => s.preferences[set.widthsKey][column] ?? null);
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id,
    // A header stays a header (not dnd-kit's button, which is "pressed" while dragged).
    attributes: { role: "columnheader", roleDescription: "movable column header" },
  });
  const { label, className } = COLUMNS[column];

  const onKeyDown = (event: KeyboardEvent<HTMLTableCellElement>) => {
    // The menu key or Shift+F10: the columns' menu, as a right-click opens
    // it (macOS's web view turns neither into one).
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      event.preventDefault();
      event.currentTarget.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 0, clientY: 0 }),
      );
      return;
    }
    // Enter sorts (a sorted list's); Space picks the column up to move it.
    if (sort && event.key === "Enter" && !isDragging) {
      event.preventDefault();
      sort.onSort();
      return;
    }
    listeners?.onKeyDown?.(event);
  };

  return (
    <th
      ref={setNodeRef}
      className={classNames(className, "column-header", isDragging && "dragging-item")}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      aria-sort={sort?.word ?? undefined}
      title={title}
      {...attributes}
      {...listeners}
      aria-haspopup="dialog"
      onKeyDown={onKeyDown}
      // Ctrl-click on a Mac is a right-click: the columns' menu, not a sort.
      onClick={sort && ((event) => !(MAC && event.ctrlKey) && sort.onSort())}
    >
      {/* Its name, cut short with "…" in a narrow column, then ▲ or ▼,
          which keeps its room. */}
      <span className="column-label">
        {ICONS[column] ? (
          <>
            {/* Not a button: the arrows say the column moves; its name on hover. */}
            <span aria-hidden="true" title={label}>
              ◅{ICONS[column]}▻
            </span>
            <span className="visually-hidden">{label}</span>
          </>
        ) : (
          <span className="column-name">{label}</span>
        )}
        {sort && <SortMark word={sort.word} />}
      </span>
      {draggableDivider(columns, column) ? (
        <ColumnResizer
          column={column}
          label={label}
          partner={partnerOf(columns, column)}
          saved={saved}
          onLive={(widths) => set.live.setState(widths, true)}
          onSave={(changes) => saveWidths(set, changes)}
          title={`Drag to resize this column, ${set.where} (double-click: its usual width)`}
        />
      ) : (
        <span className="column-divider" aria-hidden="true" />
      )}
    </th>
  );
}
