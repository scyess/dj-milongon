import type { TagChange } from "../ipc/bindings/TagChange";
import { useModal } from "../shared/modal";
import { MetadataDialog } from "./MetadataDialog";

/**
 * "Track Metadata": opens the dialog editing every tag of the file at
 * `path` (on a track's tab and a cortina slot's; the library's right-click
 * menu, later). The dialog keeps the file it was opened for, whatever the
 * tab shows meanwhile. `onWrite` writes the changes to it, giving back why
 * it couldn't.
 */
export function TrackMetadataButton({
  path,
  disabled,
  onWrite,
}: {
  path: string;
  disabled?: boolean;
  onWrite: (path: string, changes: TagChange[]) => Promise<string | null>;
}) {
  const dialog = useModal<string>();
  const opened = dialog.detail;
  return (
    <>
      <button
        type="button"
        onClick={() => dialog.show(path)}
        disabled={disabled}
        title="Every tag of this track's file, to read and edit"
      >
        Track Metadata
      </button>
      {dialog.open && opened !== undefined && (
        <MetadataDialog
          key={opened}
          path={opened}
          onWrite={(changes) => onWrite(opened, changes)}
          onClose={dialog.close}
        />
      )}
    </>
  );
}
