import { useState } from "react";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { getRepairFolder, pickRepairFolder } from "../ipc/milonga";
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
 * "Repair milonga", tooltip "Try to find missing files" (milestone 10, item 4; left of "Clear
 * empty tandas", the owner's, 2026-12-21): shown while files are missing.
 * Asks for a folder (starting in the last one searched), then looks for
 * every missing file there; while it does, a spinner shows in its place.
 */
export function RepairButton() {
  const missing = useMilongaStore((s) => hasMissing(s.view));
  const [busy, setBusy] = useState(false);
  if (!missing && !busy) return null;

  const repair = async () => {
    try {
      const folder = await pickRepairFolder(await getRepairFolder());
      if (!folder) return;
      setBusy(true);
      await useMilongaStore.getState().repairMissing(folder);
    } catch (err) {
      useMilongaStore.setState({ error: message(err) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <button
      type="button"
      className="repair-button"
      title="Try to find missing files"
      aria-busy={busy}
      disabled={busy}
      onClick={() => void repair()}
    >
      {/* The words stay while it looks, unseen, keeping the button's
          width and its name (as read out, and for voice control). */}
      <span className={busy ? "repair-label busy" : "repair-label"}>Repair milonga</span>
      {busy && <span className="working" aria-hidden="true" />}
    </button>
  );
}
