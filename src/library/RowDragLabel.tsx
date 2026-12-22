import { useRowDragStore } from "./useRowDrag";

/** The label following the pointer while library tracks are dragged. */
export function RowDragLabel() {
  const drag = useRowDragStore((s) => s.drag);
  if (!drag) return null;
  return (
    <div
      className="library-drag-preview"
      aria-hidden="true"
      style={{ left: drag.x + 12, top: drag.y + 8 }}
    >
      {drag.label}
    </div>
  );
}
