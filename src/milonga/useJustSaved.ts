import { useEffect, useState } from "react";
import { useMilongaStore } from "./milongaStore";

/** How long "Saved" shows after a save, in ms (the owner's five seconds). */
const SAVED_MS = 5000;

/**
 * True for five seconds after each save (the store's `saves` count going
 * up; a second save starts the five seconds again), and only in the
 * milonga it was saved in: opening another hides it.
 */
export function useJustSaved(): boolean {
  const saves = useMilongaStore((s) => s.saves);
  const savedIn = useMilongaStore((s) => s.savedIn);
  const generation = useMilongaStore((s) => s.generation);
  const [shownFor, setShownFor] = useState(saves);
  useEffect(() => {
    if (saves === 0) return;
    const timer = setTimeout(() => setShownFor(saves), SAVED_MS);
    return () => clearTimeout(timer);
  }, [saves]);
  return saves > shownFor && savedIn === generation;
}
