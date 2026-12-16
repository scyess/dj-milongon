import { type KeyboardEvent, type RefObject } from "react";
import { usePreferencesStore } from "../../settings/preferencesStore";
import { arrowStep } from "../../shared/resize";
import { useDragResize } from "../../shared/useDragResize";
import { useSize } from "../../shared/useSize";
import { clampList, LIST_MAX, LIST_MIN } from "./listHeight";

type Props = {
  /** The list it resizes. */
  list: RefObject<HTMLElement | null>;
  /** The list's height as set (while dragging, the dragged one); null: its usual height. */
  height: number | null;
  /** Shows a height while the strip is dragged (null: back to the saved one). */
  onDrag: (height: number | null) => void;
  /** The list's id. */
  controls?: string;
};

/**
 * The strip under the cortina folder's list: drag it to make the list
 * taller or shorter (saved for the app once let go), double-click it for
 * the list's usual height, or focus it and use ↑/↓ (Shift: further). The
 * arrows still scroll the list when the focus is inside it. Like the side
 * panel's border (SideDivider).
 */
export function ListResizer({ list, height, onDrag, controls }: Props) {
  const change = usePreferencesStore((s) => s.change);
  const measured = useSize(list).height;
  const save = (next: number | null) => void change({ cortinaListHeight: next });
  const listHeight = () => list.current?.getBoundingClientRect().height ?? LIST_MIN;

  const drag = useDragResize({
    axis: "y",
    begin: listHeight,
    move: (from, by) => clampList(from + by),
    onLive: onDrag,
    onCommit: save,
  });

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const by = arrowStep(event, "ArrowUp", "ArrowDown");
    if (by === undefined) return;
    event.preventDefault();
    const now = height ?? listHeight();
    // A short folder's list, below the minimum: shorter can't be done
    // (it would jump to the minimum, taller).
    if (by < 0 && now <= LIST_MIN) return;
    save(clampList(now + by));
  };

  const shown = Math.round(height ?? measured);
  return (
    <div
      className="list-resizer"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Cortina list height"
      aria-controls={controls}
      aria-valuenow={shown || LIST_MIN}
      aria-valuetext={height === null ? "usual height" : `${shown} pixels`}
      aria-valuemin={LIST_MIN}
      aria-valuemax={LIST_MAX}
      tabIndex={0}
      title="Drag to resize the list (double-click: back to its usual height)"
      {...drag}
      onDoubleClick={() => save(null)}
      onKeyDown={onKeyDown}
    />
  );
}
