import { RepairAllButton, RowRepairButton, type RepairAction } from "../shared/repair";
import { useLibraryStore } from "./libraryStore";

/**
 * The library's "Try to find missing files" (milestone 11, step 9): the
 * milonga's, for its missing tracks. Those found take the missing ones'
 * place (the owner's, 2026-12-22: keeping both was confusing); the open
 * milonga's rows with them, their comments and ratings, and the saved
 * tandas follow them.
 */

/** Looks for the library's missing files (or only the track at `only`'s) in the folder chosen. */
function repairAction(only?: string): RepairAction {
  return {
    run: (folder) => useLibraryStore.getState().repair(folder, only),
    fail: (error) => useLibraryStore.setState({ error }),
    // Its list, else its open tab.
    home: (button) => {
      const panel = button.closest(".library-panel");
      return (
        panel?.querySelector<HTMLElement>('[role="grid"][tabindex]') ??
        panel?.querySelector<HTMLElement>('.library-tabs [role="tab"][aria-selected="true"]') ??
        null
      );
    },
  };
}

/** "Repair library", left of "Columns ▾": grey (off) while no track is missing. */
export function LibraryRepairButton() {
  const missing = useLibraryStore((s) => s.tracks?.some((track) => track.missing) === true);
  return (
    <RepairAllButton
      target="library"
      label="Repair library"
      missing={missing}
      action={repairAction()}
    />
  );
}

/** "Repair" after a missing track's MISSING tag: looks for its file only. */
export function LibraryRowRepair({ path, title }: { path: string; title: string }) {
  return <RowRepairButton target={`library:${path}`} name={title} action={repairAction(path)} />;
}
