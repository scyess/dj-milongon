import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { showTrackMenu } from "../ipc/contextMenu";
import { MetadataDialog } from "../metadata/MetadataDialog";
import { useModal } from "../shared/modal";
import { findingBpm, useBpmStore } from "./bpmStore";
import { useLibraryStore } from "./libraryStore";

/**
 * A library track's right-click menu (milestone 15, step 9; milestone 21):
 * a track already selected keeps the selection, another is selected alone;
 * the system's menu offers "Track Metadata", which opens the dialog for its
 * file, and, for the selected tracks, "Copy File Path" and "Find BpM". `open` shows it (`at`:
 * where, for the keyboard's menu key); `dialog` is the dialog, when open
 * (for the file it was opened for).
 */
export function useTrackMenu() {
  const modal = useModal<string>();
  const open = (track: LibraryTrack, at?: { x: number; y: number }) => {
    const library = useLibraryStore.getState();
    if (!library.selected.includes(track.path)) library.click(track.path, "only");
    const selected = new Set(useLibraryStore.getState().selected);
    // In the list's order.
    const all = useLibraryStore.getState().visible.filter((t) => selected.has(t.path));
    const chosen = all.filter((t) => !t.missing);
    const choices = {
      metadata: !track.missing,
      copyPath: true,
      findBpm: chosen.length > 0 && !findingBpm(useBpmStore.getState().progress),
    };
    const actions = {
      metadata: () => modal.show(track.path),
      copyPath: () => void library.copyPaths(all.map((t) => t.path)),
      findBpm: () => void useBpmStore.getState().start(chosen),
    };
    void showTrackMenu(choices, actions, at).catch((err: unknown) =>
      console.error("The track's menu couldn't open:", err),
    );
  };
  const path = modal.detail;
  const dialog =
    modal.open && path !== undefined ? (
      <MetadataDialog
        key={path}
        path={path}
        onWrite={(changes) => useLibraryStore.getState().writeMetadata(path, changes)}
        onClose={modal.close}
      />
    ) : null;
  return { open, dialog };
}
