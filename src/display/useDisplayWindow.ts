import { useEffect } from "react";
import { create } from "zustand";
import { useShallow } from "zustand/react/shallow";
import type { DisplaySetup } from "../ipc/bindings/DisplaySetup";
import { closeDisplay, getDisplaySetup, onDisplayOpen, openDisplay } from "../ipc/display";
import { message } from "../shared/message";

/** The "Display on" value for "In a window" (monitors are listed by name). */
export const IN_A_WINDOW = "";

type DisplayWindowState = {
  setup: DisplaySetup | null;
  /** Where to display: a monitor's name, or `IN_A_WINDOW`. */
  choice: string;
  /** The DJ has chosen where to display: from then on, the choice is theirs. */
  picked: boolean;
  error: string | null;
  /** Opening or closing is under way (a second click would race it). */
  busy: boolean;
};

const initial: DisplayWindowState = {
  setup: null,
  choice: IN_A_WINDOW,
  picked: false,
  error: null,
  busy: false,
};

/**
 * The display window, shared by everything that opens it (the Display
 * section, the 🖥️ by the milonga's name: the owner's, 2026-12-19), so they
 * always agree on whether it's open and where it goes. (In Java terms, one
 * model object with several views.) Reset after each test by the tests'
 * setup (`resetDisplayWindow`), as App's tests use it too.
 */
const useDisplayWindowStore = create<DisplayWindowState>(() => initial);
const { getState: get, setState: set } = useDisplayWindowStore;

/**
 * Takes a fresh setup: the monitors, and Rust's offer until the DJ chooses
 * (a projector plugged in after launch is then offered); the DJ's choice,
 * "In a window" too, stays while it's there. Whether the display is open
 * comes from the first setup, then from opening, closing and Rust's
 * `display-open` events only: a late answer mustn't undo them.
 */
function apply(next: DisplaySetup) {
  const { setup, choice, picked } = get();
  const kept =
    picked && (choice === IN_A_WINDOW || next.screens.some((screen) => screen.name === choice));
  set({
    setup: setup ? { ...next, open: setup.open } : next,
    choice: kept ? choice : (next.choice ?? IN_A_WINDOW),
  });
}

const fail = (err: unknown) => set({ error: message(err) });

/** Re-reads the monitors, so a projector plugged in late shows up. */
export function refresh() {
  return getDisplaySetup().then(apply, fail);
}

/** "Display on": the DJ's choice, theirs from then on. */
export function chooseScreen(next: string) {
  set({ choice: next, picked: true });
}

/** Clears the last error (a dialog opened afresh). */
export function clearError() {
  set({ error: null });
}

/** Whether opening or closing can start now: the monitors read, nothing under way. */
function canAct({ setup, busy }: Pick<DisplayWindowState, "setup" | "busy">): boolean {
  return setup !== null && !busy;
}

/** How many components use it: Rust is listened to while any does. */
let users = 0;
let stopListening: (() => void) | undefined;

function retain(): () => void {
  users += 1;
  if (users === 1) {
    let cancelled = false;
    void refresh();
    onDisplayOpen((open) => {
      const { setup } = get();
      if (setup) set({ setup: { ...setup, open } });
      // Closed (from here or its own window): the list was locked while it
      // was open, so monitors plugged in meanwhile are read now.
      if (!open) void refresh();
    }).then((fn) => {
      if (cancelled) fn();
      else stopListening = fn;
    });
    // Until Rust has the listener: stopping means "drop it when it comes".
    stopListening = () => {
      cancelled = true;
    };
  }
  let released = false;
  return () => {
    // Once only, and never below none (see `resetDisplayWindow`).
    if (released) return;
    released = true;
    users = Math.max(0, users - 1);
    if (users === 0) {
      stopListening?.();
      stopListening = undefined;
    }
  };
}

/**
 * Opens the display on the chosen monitor (or in a window). Whether it's
 * open once done; nothing if it's open already, or something's under way.
 */
export async function openDisplayWindow(): Promise<boolean> {
  const state = get();
  if (!canAct(state) || state.setup?.open) return state.setup?.open ?? false;
  set({ error: null, busy: true });
  try {
    set({ setup: await openDisplay(state.choice === IN_A_WINDOW ? null : state.choice) });
  } catch (err) {
    fail(err);
  } finally {
    set({ busy: false });
  }
  return get().setup?.open ?? false;
}

/** Closes the display; nothing if it's closed, or something's under way. */
export async function closeDisplayWindow() {
  const state = get();
  if (!canAct(state) || !state.setup?.open) return;
  set({ error: null, busy: true });
  try {
    await closeDisplay();
    const now = get().setup;
    if (now) set({ setup: { ...now, open: false } });
    // The list (locked while open) is read again on Rust's `display-open`
    // event, which closing it sends.
  } catch (err) {
    fail(err);
  } finally {
    set({ busy: false });
  }
}

/** The Display section's one button: closes it if open, else opens it. */
async function toggle() {
  if (get().setup?.open) await closeDisplayWindow();
  else await openDisplayWindow();
}

/**
 * Forgets everything (the tests, between them). After the components using
 * it are gone (the tests' `cleanup` first): it counts no users from here.
 */
export function resetDisplayWindow() {
  stopListening?.();
  stopListening = undefined;
  users = 0;
  set(initial);
}

/**
 * Opening and closing the display window: the connected monitors, the one
 * chosen (a monitor, full screen, or "In a window"), and whether it's open,
 * the same wherever it's used.
 */
export function useDisplayWindow() {
  useEffect(() => retain(), []);
  // Only what's read, compared field by field: a change elsewhere in the
  // store doesn't redraw its users.
  const { setup, choice, error, busy } = useDisplayWindowStore(
    useShallow(({ setup, choice, error, busy }) => ({ setup, choice, error, busy })),
  );
  const open = setup?.open ?? false;
  return {
    screens: setup?.screens ?? [],
    ready: setup !== null,
    open,
    busy,
    /** Whether opening or closing can start now (the same rule as the actions'). */
    canAct: canAct({ setup, busy }),
    /** What a button that opens or closes it says. */
    toggleLabel: open ? "Close display" : "Open display",
    choice,
    error,
    // Module functions: the same every render.
    setChoice: chooseScreen,
    refresh,
    toggle,
  };
}
