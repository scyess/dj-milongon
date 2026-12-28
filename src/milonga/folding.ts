import type { ItemId } from "../ipc/bindings/ItemId";
import { useFoldStore } from "./foldStore";
import { useMilongaStore } from "./milongaStore";
import { withoutFolded } from "./rows";

/**
 * Folds (`fold`) or opens the tandas `ids`, as a tanda's ▾ and "Fold all"
 * do. Folded, their tracks leave the selection: a row that can't be seen
 * is never selected, so never removed or dragged unseen.
 */
export function foldTandas(ids: readonly ItemId[], fold: boolean) {
  useFoldStore.getState().setAll(ids, fold);
  if (!fold) return;
  const { view, selection, select } = useMilongaStore.getState();
  if (!view) return;
  const folding = new Set(ids);
  const next = withoutFolded(selection, (tanda) => folding.has(view.tandas[tanda]?.id ?? -1));
  if (next !== selection) select(next);
}
