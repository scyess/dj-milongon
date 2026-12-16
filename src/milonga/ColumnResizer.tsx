import { useState, type KeyboardEvent } from "react";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { usePreferencesStore } from "../settings/preferencesStore";
import { arrowStep } from "../shared/resize";
import { useDragResize } from "../shared/useDragResize";
import { COLUMNS } from "./columns";
import {
  COLUMN_MAX,
  COLUMN_MIN,
  splitWidths,
  useColumnResize,
  withWidths,
  type Measured,
} from "./columnWidths";

type Props = {
  column: TrackColumn;
  /** The column's name, for screen readers. */
  label: string;
  /** What gives way as the divider moves (`partnerOf`). */
  partner: TrackColumn | null;
};

/** Saves these widths (null: back to the usual width), keeping the others'. */
function saveWidths(changes: Partial<Record<TrackColumn, number | null>>) {
  const { preferences, change } = usePreferencesStore.getState();
  void change({ trackColumnWidths: withWidths(preferences.trackColumnWidths, changes) });
}

/** A column's header cell in the same row as `from` (null if it isn't shown). */
function headerOf(from: Element, column: TrackColumn): Element | null {
  return from.closest("tr")?.querySelector(`th.${COLUMNS[column].className}`) ?? null;
}

const widthOf = (element: Element | null) => element?.getBoundingClientRect().width ?? 0;

/**
 * The divider on a column header's right end: drag it to resize the column
 * in every tanda (saved for the app once let go), double-click it for the
 * column's usual width, or focus it and use ←/→ (Shift: further). Like a
 * splitter, it stays under the pointer: the column after it gives way as
 * much as it grows (`partnerOf`). Its presses, and the keys it uses, stay
 * its own: the rest of the header moves the column.
 */
export function ColumnResizer({ column, label, partner }: Props) {
  const saved = usePreferencesStore((s) => s.preferences.trackColumnWidths[column] ?? null);
  /** The column's width as last measured (on focus), for screen readers. */
  const [measured, setMeasured] = useState<number | null>(null);

  /** The widths a move starts from, measured from the divider's header row. */
  const measure = (divider: Element): Measured => {
    const own = headerOf(divider, column);
    const other = partner && partner !== "title" ? widthOf(headerOf(divider, partner)) : null;
    const title = widthOf(headerOf(divider, "title"));
    return { width: widthOf(own), other, titleRoom: Math.max(0, title - COLUMN_MIN) };
  };

  const drag = useDragResize({
    axis: "x",
    isolate: true,
    begin: (event) => measure(event.currentTarget),
    move: (from, by) => splitWidths(column, partner, by, from),
    onLive: (widths) => useColumnResize.setState(widths, true),
    onCommit: saveWidths,
  });

  const onKeyDown = (event: KeyboardEvent<HTMLSpanElement>) => {
    const by = arrowStep(event, "ArrowLeft", "ArrowRight");
    // Space or Enter would pick the column up (the header's): not here.
    if (by === undefined) {
      if (event.key === " " || event.key === "Enter") event.stopPropagation();
      return;
    }
    event.stopPropagation();
    event.preventDefault();
    saveWidths(splitWidths(column, partner, by, measure(event.currentTarget)));
  };

  const shown = saved ?? measured;
  return (
    <span
      className="column-resizer"
      role="separator"
      aria-orientation="vertical"
      aria-label={`${label} column width`}
      aria-valuenow={Math.round(shown ?? COLUMN_MIN)}
      aria-valuetext={saved === null ? "usual width" : `${saved} pixels`}
      aria-valuemin={COLUMN_MIN}
      aria-valuemax={COLUMN_MAX}
      tabIndex={0}
      title="Drag to resize this column, in every tanda (double-click: its usual width)"
      {...drag}
      onFocus={(event) => setMeasured(widthOf(headerOf(event.currentTarget, column)))}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => {
        event.stopPropagation();
        // The title's divider resizes the column after it: that one goes back.
        const reset = column === "title" ? partner : column;
        if (reset && reset !== "title") saveWidths({ [reset]: null });
      }}
      onKeyDown={onKeyDown}
    />
  );
}
