import { useHighlightStore } from "./highlightStore";
import { useMilongaStore } from "./milongaStore";

/**
 * "Highlight Incomplete" in the milonga's toolbar (the owner's,
 * 2026-12-27): a toggle, pressed while on, tinting in pale yellow the empty
 * cortina slots and the tandas without the number of tracks their genre
 * should have (the Milonga tab's "Tanda size by genre"; else 3 or 4: Rust
 * says which). Off with no tanda.
 */
export function HighlightIncomplete() {
  const on = useHighlightStore((s) => s.on);
  const toggle = useHighlightStore((s) => s.toggle);
  const tandas = useMilongaStore((s) => s.view?.tandas.length ?? 0);
  return (
    <button
      type="button"
      className="highlight-incomplete"
      aria-pressed={on}
      disabled={tandas === 0}
      title="Tint the empty cortina slots, and the tandas without the right number of tracks for their genre (set in the Milonga tab)"
      onClick={toggle}
    >
      Highlight Incomplete
    </button>
  );
}
