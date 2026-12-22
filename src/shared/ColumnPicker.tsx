import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { usePreferencesStore } from "../settings/preferencesStore";
import type { ColumnSet } from "./columnSet";
import { ResetColumns } from "./ResetColumns";
import { ALL_COLUMNS, COLUMNS, hideColumn, showColumn } from "./trackColumns";
import { usePopup } from "./usePopup";

/**
 * "Columns ▾" (the tandas', the library's): which of `set`'s columns show
 * (the title always; one shown goes back to its usual place), and "Reset
 * columns", back to the usual ones, in their usual order and widths.
 * Moving and resizing them is on their headers.
 */
export function ColumnPicker({
  set,
  label,
  title,
}: {
  set: ColumnSet;
  /** The list's name ("Library columns"). */
  label: string;
  /** The button's tooltip. */
  title: string;
}) {
  const shown = usePreferencesStore((s) => s.preferences[set.orderKey]);
  const change = usePreferencesStore((s) => s.change);
  const { open, areaProps, buttonProps, popupProps } = usePopup({
    focusFirst: "input:not(:disabled)",
  });

  const toggle = (column: TrackColumn) =>
    void change({
      [set.orderKey]: shown.includes(column)
        ? hideColumn(shown, column)
        : showColumn(shown, column),
    });

  return (
    <div className="column-picker" {...areaProps}>
      <button {...buttonProps} type="button" title={title}>
        Columns ▾
      </button>
      {open && (
        <div {...popupProps} className="popup" aria-label={label}>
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
          />
        </div>
      )}
    </div>
  );
}
