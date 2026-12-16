import type { TandaView } from "../ipc/bindings/TandaView";
import { useMilongaStore } from "./milongaStore";
import { RenameField } from "./RenameField";

/**
 * A tanda's name (or "Tanda N"), renamed by clicking it: in its header, and
 * as the Tanda tab's heading. An empty name goes back to "Tanda N".
 */
export function TandaName({ tanda }: { tanda: TandaView }) {
  return (
    <RenameField
      name={tanda.label}
      // Its own name, or empty without one ("Tanda N" is the hint, from Rust).
      initial={tanda.name ?? ""}
      label="Tanda name"
      placeholder={tanda.placeLabel}
      title="Rename this tanda"
      // By id, in the milonga the rename began in (the store checks both).
      onRename={(name, milonga) =>
        void useMilongaStore.getState().renameTanda(tanda.id, name, milonga)
      }
    />
  );
}
