import { usePreferencesStore } from "../settings/preferencesStore";
import { classNames } from "../shared/classNames";
import { RepairAllButton, RowRepairButton, type RepairAction } from "../shared/repair";
import { useLibraryStore } from "./libraryStore";

/**
 * The library's missing tracks: "Hide missing" (a small thing after
 * milestone 11), and its "Try to find missing files" (milestone 11, step 9): the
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

/**
 * "Hide missing": the Tracks tab leaves out the tracks whose files are
 * missing; then "Show missing" (what another click does, the owner's,
 * 2026-12-23), in the accent, shows them again. A preference, so it's the
 * same in both windows and kept for the next start. Off while none is
 * missing among those the filter shows, and they're shown. (Its words change, so it's no `aria-pressed`
 * toggle: that would read out "Show missing, pressed".)
 */
export function HideMissingButton() {
  const hidden = usePreferencesStore((s) => s.preferences.libraryHideMissing);
  // Among the tracks the filter shows: what a click hides or shows.
  const missing = useLibraryStore((s) => s.missingShown);
  const tracks = missing === 1 ? "track" : "tracks";
  return (
    <button
      type="button"
      className={classNames("library-hide-missing", hidden && "pressed")}
      disabled={!hidden && missing === 0}
      title={
        missing === 0
          ? "No tracks are missing"
          : `${hidden ? "Show" : "Hide"} the ${missing} missing ${tracks}`
      }
      onClick={() => void usePreferencesStore.getState().change({ libraryHideMissing: !hidden })}
    >
      {hidden ? "Show missing" : "Hide missing"}
    </button>
  );
}
