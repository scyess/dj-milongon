import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { usePreferencesStore } from "../settings/preferencesStore";
import { ResetColumns } from "../shared/ResetColumns";
import { COLUMNS, USUAL_COLUMNS } from "../shared/trackColumns";
import { usePopup } from "../shared/usePopup";
import { hideColumn, LIBRARY_COLUMNS, showColumn } from "./columns";

/**
 * "Columns ▾": which of the library's columns show (the title always),
 * and "Reset columns", back to the usual ones, in their usual order and
 * widths. Moving and resizing them is on their headers.
 */
export function ColumnPicker() {
  const shown = usePreferencesStore((s) => s.preferences.libraryColumns);
  const change = usePreferencesStore((s) => s.change);
  const { open, areaProps, buttonProps, popupProps } = usePopup({
    focusFirst: "input:not(:disabled)",
  });

  const toggle = (column: TrackColumn) =>
    void change({
      libraryColumns: shown.includes(column)
        ? hideColumn(shown, column)
        : showColumn(shown, column),
    });

  return (
    <div className="filter-picker column-picker" {...areaProps}>
      <button {...buttonProps} type="button" title="Which columns the library shows">
        Columns ▾
      </button>
      {open && (
        <div {...popupProps} className="filter-popup column-popup" aria-label="Library columns">
          <ul className="filter-choices">
            {USUAL_COLUMNS.map((column) => (
              <li key={column}>
                <label>
                  <input
                    type="checkbox"
                    checked={shown.includes(column)}
                    disabled={column === "title"}
                    onChange={() => toggle(column)}
                  />
                  <span className="filter-value">
                    {column === "preview" ? "🎧 Preview" : COLUMNS[column].label}
                  </span>
                </label>
              </li>
            ))}
          </ul>
          <ResetColumns
            set={LIBRARY_COLUMNS}
            className="filter-clear"
            title="All the library's columns again, in their usual order and widths"
          />
        </div>
      )}
    </div>
  );
}
