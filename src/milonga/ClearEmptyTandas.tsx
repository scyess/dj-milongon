import { useMilongaStore } from "./milongaStore";

/**
 * "Clear empty tandas", left of "Reset columns" (the owner's, 2026-12-17):
 * removes every empty tanda except one with a cortina on each side (one
 * side for the first and last), as removing it would lose one. Off while
 * there's none to clear (Rust says). One step to undo.
 */
export function ClearEmptyTandas() {
  const clearable = useMilongaStore((s) => s.view?.canClearEmptyTandas ?? false);
  const edit = useMilongaStore((s) => s.edit);
  return (
    <button
      type="button"
      className="clear-empty-tandas"
      disabled={!clearable}
      title="Removes the tandas with no tracks, except one with a cortina on each side (or on its one side, first or last)."
      onClick={() => void edit({ kind: "clearEmptyTandas" })}
    >
      Clear empty tandas
    </button>
  );
}
