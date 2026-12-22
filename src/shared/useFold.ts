import { useCallback, useEffect, useRef } from "react";

/**
 * A panel that folds away to a strip (the library on the left, the
 * details on the right) and opens again from it: `fold(true)` folds it
 * (the same function at every render, for a memoized panel). The button
 * pressed goes (one is on the panel, the other on its strip), so the
 * keyboard's place goes to the other: give it `toggle`.
 */
export function useFold(collapsed: boolean, setCollapsed: (collapsed: boolean) => void) {
  const toggled = useRef(false);
  const toggle = useRef<HTMLButtonElement>(null);
  const setting = useRef(setCollapsed);
  useEffect(() => {
    setting.current = setCollapsed;
  });

  useEffect(() => {
    if (!toggled.current) return;
    toggled.current = false;
    toggle.current?.focus();
  }, [collapsed]);

  const fold = useCallback((next: boolean) => {
    toggled.current = true;
    setting.current(next);
  }, []);

  return { toggle, fold };
}
