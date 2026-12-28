import { useMilongaStore } from "./milongaStore";
import { useFoldStore } from "./foldStore";
import { foldTandas } from "./folding";

/**
 * "Fold all" in the milonga's toolbar (the owner's, 2026-12-27): every
 * tanda folded to its header; "Open all" once every one is. Off with no
 * tanda.
 */
export function FoldAllTandas() {
  const tandas = useMilongaStore((s) => s.view?.tandas);
  const folded = useFoldStore((s) => s.folded);
  const ids = tandas?.map((tanda) => tanda.id) ?? [];
  const allFolded = ids.length > 0 && ids.every((id) => folded.has(id));
  return (
    <button
      type="button"
      className="fold-all-tandas"
      disabled={ids.length === 0}
      title={allFolded ? "Show every tanda's tracks" : "Fold every tanda to its header"}
      onClick={() => foldTandas(ids, !allFolded)}
    >
      {allFolded ? "Open all" : "Fold all"}
    </button>
  );
}
