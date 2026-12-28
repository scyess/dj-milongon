import { useEffect } from "react";
import type { Focus } from "../ipc/bindings/Focus";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { useFoldStore } from "./foldStore";
import { useMilongaStore } from "./milongaStore";
import { reveal } from "./reveal";
import { rowById } from "./selection";

/**
 * After an undo or redo, brings the change into view, once the page shows
 * the milonga, selection and tab as they are then (the next frame). A
 * track's change in a folded tanda opens it first, to be seen.
 */
export function useReveal() {
  const request = useMilongaStore((s) => s.reveal);
  useEffect(() => {
    if (!request) return;
    const tanda = tandaOfTrack(useMilongaStore.getState().view, request.focus);
    if (tanda !== null) useFoldStore.getState().open(tanda);
    const frame = requestAnimationFrame(() => reveal(request.focus));
    return () => cancelAnimationFrame(frame);
  }, [request]);
}

/** The tanda (its id) holding the track a change shows at, if it's a track's. */
export function tandaOfTrack(view: MilongaView | null, focus: Focus): ItemId | null {
  const id = focus.kind === "item" || focus.kind === "place" ? focus.id : null;
  if (id === null || id === undefined || !view) return null;
  const row = rowById(view, id);
  return row?.kind === "track" ? (view.tandas[row.at.tanda]?.id ?? null) : null;
}
