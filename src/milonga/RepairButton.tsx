import type { ReactNode } from "react";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { getRepairFolder, pickRepairFolder } from "../ipc/milonga";
import { classNames } from "../shared/classNames";
import { message } from "../shared/message";
import { useMilongaStore } from "./milongaStore";

/** Whether any track or cortina's file is missing. */
export function hasMissing(view: MilongaView | null): boolean {
  if (!view) return false;
  return (
    view.tandas.some((tanda) => tanda.tracks.some((track) => track.missing)) ||
    view.cortinas.some((cortina) => cortina?.missing === true)
  );
}

/**
 * Asks for a folder (starting in the last one searched), then looks there
 * for the missing files: every one, or only the row `only`'s. One repair at
 * a time, from the first click (a double-click opens one dialog): the
 * store's `repairing`, which every Repair button reads. `busy`: this one is
 * searching (its spinner); `off`: some repair is running.
 */
function useRepair(only?: ItemId) {
  const target = only ?? "all";
  const busy = useMilongaStore(
    (s) => s.repairing?.searching === true && s.repairing.target === target,
  );
  const off = useMilongaStore((s) => s.repairing !== null);
  const repair = async (button: HTMLElement) => {
    const store = useMilongaStore;
    if (store.getState().repairing) return;
    store.setState({ repairing: { target, searching: false } });
    // Found, the button goes: the keyboard's place goes back to its row
    // (a track's, focusable), else to the side panel's open tab.
    const home =
      button.closest<HTMLElement>("tr[tabindex]") ??
      document.querySelector<HTMLElement>('.side-tabs [role="tab"][aria-selected="true"]');
    try {
      const folder = await pickRepairFolder(await getRepairFolder());
      if (!folder) return;
      store.setState({ repairing: { target, searching: true } });
      await store.getState().repairMissing(folder, only);
    } catch (err) {
      store.setState({ error: message(err) });
    } finally {
      store.setState({ repairing: null });
      const lost = !document.activeElement || document.activeElement === document.body;
      if (!button.isConnected && lost && home?.isConnected) home.focus({ preventScroll: true });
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
 * "Repair milonga", tooltip "Try to find missing files" (milestone 10, item
 * 4; left of "Clear empty tandas", the owner's, 2026-12-21): shown while
 * files are missing. Looks for every missing file.
 */
export function RepairButton() {
  const missing = useMilongaStore((s) => hasMissing(s.view));
  const { busy, off, repair } = useRepair();
  if (!missing && !busy) return null;
  return (
    <button
      type="button"
      className="repair-button"
      title="Try to find missing files"
      aria-busy={busy}
      disabled={off}
      onClick={(e) => void repair(e.currentTarget)}
    >
      <Working busy={busy}>Repair milonga</Working>
    </button>
  );
}

/**
 * "Repair" for one missing track or cortina: just after its MISSING tag in
 * the list (step 2), and under the side panel's warning (`inPanel`). Looks
 * for that row's file only, even if others are missing from the same
 * folder. `name` tells the buttons apart when read out.
 */
export function RowRepairButton({
  id,
  name,
  inPanel = false,
}: {
  id: ItemId;
  name: string;
  inPanel?: boolean;
}) {
  const { busy, off, repair } = useRepair(id);
  return (
    <button
      type="button"
      className={classNames(
        "repair-button repair-row-button",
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
