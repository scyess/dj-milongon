import type { MilongaView } from "../ipc/bindings/MilongaView";
import { useMilongaStore } from "./milongaStore";
import { RenameField } from "./RenameField";
import { REVEAL_SECTION } from "./reveal";
import { useJustSaved } from "./useJustSaved";

/**
 * The milonga's name, above the list. Clicking it renames the milonga: the
 * name is saved in the milonga file, and the file keeps its own name. An
 * empty name goes back to the file's (`RenameField`). After it: a dot while
 * it has unsaved changes, and a green "Saved" for a few seconds after each
 * save.
 */
export function MilongaTitle({ view }: { view: MilongaView | null }) {
  const justSaved = useJustSaved();
  if (!view) return <h2>Milonga</h2>;
  return (
    // Named outright: the button inside would add a space before the comma.
    <h2
      className="milonga-title"
      {...{ [REVEAL_SECTION]: "title" }}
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
      {/* Always there, empty but after a save: a live region already in the
          page is announced when its text arrives. */}
      <span className="saved-badge" role="status">
        {justSaved && !view.dirty ? "Saved" : ""}
      </span>
    </h2>
  );
}
