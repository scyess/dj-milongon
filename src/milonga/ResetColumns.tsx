import { usePreferencesStore } from "../settings/preferencesStore";
import { DEFAULT_COLUMNS } from "./columns";

/**
 * "Reset columns", above the tandas: puts their columns back in the usual
 * order (the order is the app's, the same in every milonga). Off while
 * they're in it.
 */
export function ResetColumns() {
  const columns = usePreferencesStore((s) => s.preferences.trackColumns);
  const change = usePreferencesStore((s) => s.change);
  const usual = columns.join() === DEFAULT_COLUMNS.join();
  return (
    <button
      type="button"
      className="reset-columns"
      disabled={usual}
      title="Drag a column's header in any tanda to move it, in every tanda and every milonga. This puts them back in their usual order."
      onClick={() => void change({ trackColumns: [...DEFAULT_COLUMNS] })}
    >
      Reset columns
    </button>
  );
}
