import { useEffect, useRef, useState } from "react";
import type { DisplaySetup } from "../ipc/bindings/DisplaySetup";
import { closeDisplay, getDisplaySetup, onDisplayOpen, openDisplay } from "../ipc/display";

/** The "Display on" value for "In a window" (monitors are listed by name). */
export const IN_A_WINDOW = "";

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Opening and closing the display window: the connected monitors, the one
 * chosen (a monitor, full screen, or "In a window"), and whether it's open.
 * `refresh` re-reads the monitors, so a projector plugged in late shows up.
 */
export function useDisplayWindow() {
  const [setup, setSetup] = useState<DisplaySetup | null>(null);
  const [choice, setChoice] = useState(IN_A_WINDOW);
  const [error, setError] = useState<string | null>(null);
  /** Opening or closing is under way (a second click would race it). */
  const [busy, setBusy] = useState(false);

  /** The DJ has chosen where to display: from then on, the choice is theirs. */
  const picked = useRef(false);
  const choose = (next: string) => {
    picked.current = true;
    setChoice(next);
  };

  /**
   * Takes a fresh setup: the monitors, and Rust's offer until the DJ chooses
   * (a projector plugged in after launch is then offered); the DJ's choice,
   * "In a window" too, stays while it's there. Whether the display is open
   * comes from the first setup, then from opening, closing and Rust's
   * `display-open` events only: a late answer mustn't undo them.
   */
  const apply = (next: DisplaySetup) => {
    setSetup((current) => (current ? { ...next, open: current.open } : next));
    setChoice((current) =>
      picked.current && (current === IN_A_WINDOW || next.screens.some((s) => s.name === current))
        ? current
        : (next.choice ?? IN_A_WINDOW),
    );
  };
  const fail = (err: unknown) => setError(message(err));
  const refresh = () => getDisplaySetup().then(apply, fail);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    getDisplaySetup().then(apply, fail);
    onDisplayOpen((open) => {
      setSetup((current) => current && { ...current, open });
      // Closed (from here or its own window): the list was locked while it
      // was open, so monitors plugged in meanwhile are read now.
      if (!open) void getDisplaySetup().then(apply, fail);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const open = setup?.open ?? false;

  const toggle = async () => {
    setError(null);
    setBusy(true);
    try {
      if (open) {
        await closeDisplay();
        setSetup((current) => current && { ...current, open: false });
        // The list (locked while open) is read again on Rust's
        // `display-open` event, which closing it sends.
      } else {
        setSetup(await openDisplay(choice === IN_A_WINDOW ? null : choice));
      }
    } catch (err) {
      fail(err);
    } finally {
      setBusy(false);
    }
  };

  return {
    screens: setup?.screens ?? [],
    ready: setup !== null,
    open,
    busy,
    choice,
    setChoice: choose,
    refresh,
    toggle,
    error,
  };
}
