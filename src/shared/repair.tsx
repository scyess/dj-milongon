import type { ReactNode } from "react";
import { create } from "zustand";
import { getRepairFolder, pickRepairFolder } from "../ipc/repair";
import { classNames } from "./classNames";
import { message } from "./message";
import "./repair.css";

/**
 * "Try to find missing files", the milonga's (milestone 10, item 4) and the
 * library's (milestone 11, step 9): what their buttons share. Each asks for
 * a folder (starting in the last one searched), then shows a spinner in its
 * place while Rust looks. One repair at a time in a window, from the first
 * click (a double-click opens one dialog): both change the milonga.
 */

/**
 * The repair running in this window, if any (from its folder dialog until
 * it's done): which button's (`target`: "milonga", "library", or a row's),
 * and whether it's past the dialog, searching. Every Repair button is off
 * meanwhile.
 */
type Repairing = { target: string; searching: boolean };

export const useRepairStore = create<{ repairing: Repairing | null }>(() => ({ repairing: null }));

/**
 * What a Repair button does once a folder is chosen; `fail` says what went
 * wrong; `home` is where the keyboard goes if the button is gone or off
 * after it, outside a list's row (its panel's own place).
 */
export type RepairAction = {
  run: (folder: string) => Promise<void>;
  fail: (message: string) => void;
  home?: (button: HTMLElement) => HTMLElement | null;
};

/**
 * A Repair button's state and its click. `busy`: this one is searching (its
 * spinner); `off`: some repair is running.
 */
export function useRepair(target: string, { run, fail, home: homeOf }: RepairAction) {
  const busy = useRepairStore(
    (s) => s.repairing?.searching === true && s.repairing.target === target,
  );
  const off = useRepairStore((s) => s.repairing !== null);
  const repair = async (button: HTMLButtonElement) => {
    const store = useRepairStore;
    if (store.getState().repairing) return;
    store.setState({ repairing: { target, searching: false } });
    // Where the keyboard's place goes if the button is gone or stays off
    // (nothing left to repair): its row (a tanda's, focusable) or list (the
    // library's), else its panel's own place.
    const home =
      button.closest<HTMLElement>("tr[tabindex], [role='grid'][tabindex]") ??
      homeOf?.(button) ??
      null;
    try {
      const folder = await pickRepairFolder(await getRepairFolder());
      if (!folder) return;
      store.setState({ repairing: { target, searching: true } });
      await run(folder);
    } catch (err) {
      fail(message(err));
    } finally {
      // The focus was on the button (it went off while it looked, and a
      // browser may have dropped it to the page then), or nowhere.
      const focused = document.activeElement;
      const lost = !focused || focused === document.body || focused === button;
      store.setState({ repairing: null });
      if (lost) {
        // Once the page has redrawn: back to the button if it can still be
        // used, else home.
        setTimeout(() => {
          const usable = button.isConnected && !button.disabled;
          const to = usable ? button : home;
          if (to?.isConnected) to.focus({ preventScroll: true });
        }, 0);
      }
    }
  };
  return { busy, off, repair };
}

/**
 * A spinner over the button's words while it looks. The words stay, unseen,
 * keeping the button's width and its name (as read out, and for voice
 * control).
 */
function Working({ busy, children }: { busy: boolean; children: ReactNode }) {
  return (
    <>
      <span className={busy ? "repair-label busy" : "repair-label"}>{children}</span>
      {busy && <span className="working" aria-hidden="true" />}
    </>
  );
}

/**
 * "Find missing tracks" (the milonga's or the library's; the owner's name,
 * 2026-12-27), tooltip "Try to find missing files": yellow, and grey (off)
 * while no file is missing (`missing`). Looks for every missing file. Read
 * out with where it looks ("Find missing tracks in the library"): the two
 * are side by side.
 */
/** Where each looks, in words (its name read out). */
const WHERE: Record<"milonga" | "library", string> = {
  milonga: "in the milonga",
  library: "in the library",
};

export function RepairAllButton({
  target,
  missing,
  action,
}: {
  target: "milonga" | "library";
  missing: boolean;
  action: RepairAction;
}) {
  const { busy, off, repair } = useRepair(target, action);
  return (
    <button
      type="button"
      className="repair-button repair-yellow repair-all"
      title={missing || busy ? "Try to find missing files" : "No files are missing"}
      aria-busy={busy}
      disabled={off || !missing}
      onClick={(e) => void repair(e.currentTarget)}
    >
      <Working busy={busy}>
        Find missing tracks <span className="visually-hidden">{WHERE[target]}</span>
      </Working>
    </button>
  );
}

/**
 * "Repair" for one missing track or cortina (`target`, its own): just after
 * its MISSING tag in a list, a tanda's or the library's, and under the side
 * panel's warning (`inPanel`). Looks for that row's file only, even if
 * others are missing from the same folder. `name` tells the buttons apart
 * when read out.
 */
export function RowRepairButton({
  target,
  name,
  action,
  inPanel = false,
}: {
  target: string;
  name: string;
  action: RepairAction;
  inPanel?: boolean;
}) {
  const { busy, off, repair } = useRepair(target, action);
  return (
    <button
      type="button"
      className={classNames(
        "repair-button repair-yellow repair-row-button",
        inPanel ? "repair-in-panel" : "repair-in-row",
      )}
      title="Try to find this file"
      aria-label={`Repair ${name}`}
      aria-busy={busy}
      disabled={off}
      // Its own, in a row: not a drag (by the pointer, or Space and Enter
      // for the keyboard's) nor a selection. Other keys reach the page
      // (Escape, ⌘Z...).
      onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        if (!inPanel && (e.key === " " || e.key === "Enter")) e.stopPropagation();
      }}
      onClick={(e) => {
        e.stopPropagation();
        void repair(e.currentTarget);
      }}
    >
      <Working busy={busy}>Repair</Working>
    </button>
  );
}
