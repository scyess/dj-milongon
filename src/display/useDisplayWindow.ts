import { useEffect, useState } from "react";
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

  /** Takes a fresh setup; keeps the DJ's choice if that monitor is still there. */
  const apply = (next: DisplaySetup) => {
    setSetup(next);
    setChoice((current) =>
      current !== IN_A_WINDOW && next.screens.some((s) => s.name === current)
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
    onDisplayOpen((open) => setSetup((current) => current && { ...current, open })).then((fn) => {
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
    setChoice,
    refresh,
    toggle,
    error,
  };
}
