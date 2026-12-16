import type { MilongaView } from "../ipc/bindings/MilongaView";
import { useMilongaStore } from "./milongaStore";
import { RenameField } from "./RenameField";

/**
 * The milonga's name, above the list. Clicking it renames the milonga: the
 * name is saved in the milonga file, and the file keeps its own name. An
 * empty name goes back to the file's (`RenameField`).
 */
export function MilongaTitle({ view }: { view: MilongaView | null }) {
  if (!view) return <h2>Milonga</h2>;
  return (
    // Named outright: the button inside would add a space before the comma.
    <h2
      className="milonga-title"
      aria-label={view.dirty ? `${view.name}, unsaved changes` : view.name}
    >
      <RenameField
        name={view.name}
        label="Milonga name"
        placeholder={view.path ? "Named after its file" : "Untitled milonga"}
        title="Rename the milonga"
        // The store drops it if another milonga has opened since.
        onRename={(title, milonga) =>
          void useMilongaStore.getState().edit({ kind: "setTitle", title }, milonga)
        }
      />
      {view.dirty && (
        <span className="dirty-marker" title="Unsaved changes" aria-hidden="true">
          •
        </span>
      )}
    </h2>
  );
}
