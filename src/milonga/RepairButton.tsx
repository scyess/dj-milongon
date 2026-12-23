import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import {
  RepairAllButton,
  RowRepairButton as SharedRowRepair,
  type RepairAction,
} from "../shared/repair";
import { useMilongaStore } from "./milongaStore";

/** Whether any track or cortina's file is missing. */
export function hasMissing(view: MilongaView | null): boolean {
  if (!view) return false;
  return (
    view.tandas.some((tanda) => tanda.tracks.some((track) => track.missing)) ||
    view.cortinas.some((cortina) => cortina?.missing === true)
  );
}

/** Looks for the milonga's missing files (or only the row `only`'s) in the folder chosen. */
function repairAction(only?: ItemId): RepairAction {
  return {
    run: (folder) => useMilongaStore.getState().repairMissing(folder, only),
    fail: (error) => useMilongaStore.setState({ error }),
    // The side panel's open tab.
    home: () =>
      document.querySelector<HTMLElement>('.side-tabs [role="tab"][aria-selected="true"]'),
  };
}

/**
 * "Repair milonga", tooltip "Try to find missing files" (milestone 10, item
 * 4; left of "Clear empty tandas", the owner's, 2026-12-21): yellow, and
 * grey (off) while no file is missing. Looks for every missing file.
 */
export function RepairButton() {
  const missing = useMilongaStore((s) => hasMissing(s.view));
  return (
    <RepairAllButton
      target="milonga"
      label="Repair milonga"
      missing={missing}
      action={repairAction()}
    />
  );
}

/**
 * "Repair" for one missing track or cortina: just after its MISSING tag in
 * the list (step 2), and under the side panel's warning (`inPanel`). Looks
 * for that row's file only. `name` tells the buttons apart when read out.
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
  return (
    <SharedRowRepair
      target={`milonga:${id}`}
      name={name}
      action={repairAction(id)}
      inPanel={inPanel}
    />
  );
}
