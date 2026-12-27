import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import { showTrackMenu } from "../ipc/contextMenu";
import { MetadataDialog } from "../metadata/MetadataDialog";
import { useModal } from "../shared/modal";
import { useLibraryStore } from "./libraryStore";

/**
 * A library track's right-click menu (milestone 15, step 9): the track is
 * selected, alone, and the system's menu offers "Track Metadata", which
 * opens the dialog for its file. `open` shows it (`at`: where, for the
 * keyboard's menu key); `dialog` is the dialog, when open (for the file it
 * was opened for).
 */
export function useTrackMenu() {
  const modal = useModal<string>();
  const open = (track: LibraryTrack, at?: { x: number; y: number }) => {
    useLibraryStore.getState().click(track.path, "only");
    void showTrackMenu(track.missing, () => modal.show(track.path), at).catch((err: unknown) =>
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
