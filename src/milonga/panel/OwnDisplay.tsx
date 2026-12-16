import { LookEditor } from "../../display/LookEditor";
import type { DisplayLook } from "../../ipc/bindings/DisplayLook";
import type { Edit } from "../../ipc/bindings/Edit";
import type { OwnLook } from "../../ipc/bindings/OwnLook";
import { useMilongaStore } from "../milongaStore";
import { REVEAL_SECTION } from "../reveal";

/** Which item's look: a tanda's, or a cortina slot's. */
type LookOwner = { kind: "tanda"; index: number } | { kind: "cortina"; slot: number };

/** Uses the milonga's look: the default (Rust leaves it out of the view then). */
function usesMilonga(own: OwnLook): boolean {
  return own.useMilonga !== false;
}

function choiceEdit(owner: LookOwner, useMilonga: boolean): Edit {
  return owner.kind === "tanda"
    ? { kind: "setTandaUsesMilongaLook", index: owner.index, useMilonga }
    : { kind: "setCortinaUsesMilongaLook", slot: owner.slot, useMilonga };
}

function lookEdit(owner: LookOwner, look: DisplayLook): Edit {
  return owner.kind === "tanda"
    ? { kind: "setTandaLook", index: owner.index, look }
    : { kind: "setCortinaLook", slot: owner.slot, look };
}

/**
 * A tanda's or cortina slot's look for the display, while it plays: the
 * milonga's ("Use Milonga Display", the default), or its own. Its own starts
 * as a copy of the milonga's the first time, and is kept (unused) when the
 * box is checked again (Rust's rules: `OwnLook`).
 */
export function OwnDisplay({
  owner,
  own,
  item,
}: {
  owner: LookOwner;
  own: OwnLook;
  /** The tanda's or slot's id: the editor's drafts belong to it. */
  item: number;
}) {
  const generation = useMilongaStore((s) => s.generation);
  const { edit } = useMilongaStore.getState();
  const milonga = usesMilonga(own);
  return (
    <section className="display-panel" aria-label="Display" {...{ [REVEAL_SECTION]: "display" }}>
      <h3 className="panel-title">Display</h3>
      <label className="setting-check">
        <input
          type="checkbox"
          checked={milonga}
          onChange={(e) => void edit(choiceEdit(owner, e.target.checked), generation)}
        />
        Use Milonga Display
      </label>
      {!milonga && (
        <LookEditor
          key={item}
          look={own.look ?? null}
          milonga={generation}
          onChange={(look, made) => edit(lookEdit(owner, look), made)}
        />
      )}
    </section>
  );
}
