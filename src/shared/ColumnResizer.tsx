import { useState, type KeyboardEvent } from "react";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { COLUMN_MAX, COLUMN_MIN, splitWidths, type Measured, type Widths } from "./columnWidths";
import { arrowStep } from "./resize";
import { COLUMNS } from "./trackColumns";
import { useDragResize } from "./useDragResize";
import "./columnHeader.css";

/** Widths to keep (null: back to the usual width). */
export type WidthChanges = Partial<Record<TrackColumn, number | null>>;

type Props = {
  column: TrackColumn;
  /** The column's name, for screen readers. */
  label: string;
  /** What gives way as the divider moves (`partnerOf`). */
  partner: TrackColumn | null;
  /** The column's saved width (null: its usual one). */
  saved: number | null;
  /** Shows widths while the divider is dragged (null: the saved ones again). */
  onLive: (widths: Widths | null) => void;
  /** Keeps widths: let go, an arrow key, a double-click. */
  onSave: (changes: WidthChanges) => void;
  /** Its tooltip: where the width applies ("in every tanda"). */
  title: string;
};

/** A column's header cell in the same row as `from` (null if it isn't shown). */
function headerOf(from: Element, column: TrackColumn): Element | null {
  return from.closest("tr")?.querySelector(`th.${COLUMNS[column].className}`) ?? null;
}

const widthOf = (element: Element | null) => element?.getBoundingClientRect().width ?? 0;

/**
 * The divider on a column header's right end (a tanda's, the library's):
 * drag it to resize the column (saved once let go), double-click it for the
 * column's usual width, or focus it and use ←/→ (Shift: further). Like a
 * splitter, it stays under the pointer: the column after it gives way as
 * much as it grows (`partnerOf`). Its presses, and the keys it uses, stay
 * its own: the rest of the header moves the column.
 */
export function ColumnResizer(props: Props) {
  const { column, label, partner, saved, onLive, onSave, title } = props;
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
    onLive,
    onCommit: onSave,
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
    onSave(splitWidths(column, partner, by, measure(event.currentTarget)));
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
      title={title}
      {...drag}
      onFocus={(event) => setMeasured(widthOf(headerOf(event.currentTarget, column)))}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => {
        event.stopPropagation();
        // The title's divider resizes the column after it: that one goes back.
        const reset = column === "title" ? partner : column;
        if (reset && reset !== "title") onSave({ [reset]: null });
      }}
      onKeyDown={onKeyDown}
    />
  );
}
