import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { classNames } from "../shared/classNames";
import { ColumnResizer } from "./ColumnResizer";
import { COLUMNS } from "./columns";
import { columnId } from "./dnd";

/**
 * A column's header: drag it (or pick it up with Space or Enter, move it
 * with the arrow keys) to another place among this tanda's headers, and the
 * column moves in every tanda (MilongaList saves the order for the app).
 */
export function ColumnHeader({
  tanda,
  column,
  partner,
  draggable,
}: {
  tanda: number;
  column: TrackColumn;
  /** Its divider can be dragged (`draggableDivider`); else it's only drawn. */
  draggable: boolean;
  /** What gives way as its divider moves (`partnerOf`). */
  partner: TrackColumn | null;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: columnId(tanda, column),
    // A header stays a header (not dnd-kit's button, which is "pressed" while dragged).
    attributes: { role: "columnheader", roleDescription: "movable column header" },
  });
  const { label, className } = COLUMNS[column];
  const classes = classNames(className, "column-header", isDragging && "dragging-item");
  return (
    <th
      ref={setNodeRef}
      className={classes}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      title="Drag to move this column, in every tanda"
      {...attributes}
      {...listeners}
    >
      {column === "preview" ? (
        <>
          {/* Not a 🎧 button: the arrows say the column moves. */}
          <span aria-hidden="true">◅🎧▻</span>
          <span className="visually-hidden">{label}</span>
        </>
      ) : (
        label
      )}
      {draggable ? (
        <ColumnResizer column={column} label={label} partner={partner} />
      ) : (
        <span className="column-divider" aria-hidden="true" />
      )}
    </th>
  );
}
