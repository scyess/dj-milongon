import { usePreferencesStore } from "../settings/preferencesStore";
import { DEFAULT_COLUMNS } from "./columns";

/**
 * "Reset columns", above the tandas: puts their columns back in the usual
 * order, at their usual widths (both the app's, the same in every milonga).
 * Off while they're so already.
 */
export function ResetColumns() {
  const columns = usePreferencesStore((s) => s.preferences.trackColumns);
  const resized = usePreferencesStore((s) => Object.keys(s.preferences.trackColumnWidths).length);
  const change = usePreferencesStore((s) => s.change);
  const usual = columns.join() === DEFAULT_COLUMNS.join() && resized === 0;
  return (
    <button
      type="button"
      className="reset-columns"
      disabled={usual}
      title="Drag a column's header in any tanda to move it, or its right edge to resize it, in every tanda and every milonga. This puts them back in their usual order and widths."
      onClick={() => void change({ trackColumns: [...DEFAULT_COLUMNS], trackColumnWidths: {} })}
    >
      Reset columns
    </button>
  );
}
