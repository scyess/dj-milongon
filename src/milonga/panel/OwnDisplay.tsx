import { useEffect, useState } from "react";
import { LookEditor } from "../../display/LookEditor";
import type { DisplayLook } from "../../ipc/bindings/DisplayLook";
import type { DisplayView } from "../../ipc/bindings/DisplayView";
import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { PlayPos } from "../../ipc/bindings/PlayPos";
import { getDisplayPreview } from "../../ipc/display";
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

/**
 * Where the preview shows the item as playing: a tanda at its second track
 * (its first played: every color shows), or its only one; a cortina slot.
 */
function previewAt(owner: LookOwner, view: MilongaView | null): PlayPos {
  if (owner.kind === "cortina") return { kind: "cortina", slot: owner.slot };
  const tracks = view?.tandas[owner.index]?.tracks.length ?? 0;
  return { kind: "track", tanda: owner.index, index: Math.min(1, Math.max(0, tracks - 1)) };
}

/**
 * What the display would show while the item plays, as Rust works it out
 * (its header, its tracks...), asked again after each change to the
 * milonga; null until known, or while `wanted` is false.
 */
function useScreen(owner: LookOwner, wanted: boolean): DisplayView | null {
  const view = useMilongaStore((s) => s.view);
  // Rust's answer, with where it was asked for: the panel isn't made anew
  // for another tanda, so an answer for the last one mustn't show meanwhile.
  const [answer, setAnswer] = useState<{ asked: string; screen: DisplayView } | null>(null);
  const at = previewAt(owner, view);
  // As plain values: a new `at` each render mustn't ask again.
  const place = at.kind === "track" ? at.tanda : at.slot;
  const index = at.kind === "track" ? at.index : 0;
  const key = `${at.kind} ${place} ${index}`;
  useEffect(() => {
    if (!wanted || !view) return;
    let current = true;
    const asked: PlayPos =
      at.kind === "track"
        ? { kind: "track", tanda: place, index }
        : { kind: "cortina", slot: place };
    getDisplayPreview(asked).then(
      (screen) => current && setAnswer({ asked: key, screen }),
      () => current && setAnswer(null),
    );
    return () => {
      current = false;
    };
  }, [view, at.kind, place, index, key, wanted]);
  return answer?.asked === key ? answer.screen : null;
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
  const screen = useScreen(owner, !milonga);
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
          preview={screen}
        />
      )}
    </section>
  );
}
