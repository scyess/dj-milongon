import type { DropTarget } from "../ipc/bindings/DropTarget";
import type { Point } from "../ipc/fileDrop";

/**
 * Drop targets are marked in the DOM with `data-drop-target`, encoded as
 * "tanda:2", "cortina:0", "newTanda" or "newTandaAt:1" (the gap above
 * tanda 1). Native drops only tell us a point,
 * so we look up which marked element is under it.
 */
export const DROP_TARGET_ATTRIBUTE = "data-drop-target";

export function encodeTarget(target: DropTarget): string {
  switch (target.kind) {
    case "newTanda":
      return "newTanda";
    case "newTandaAt":
      return `newTandaAt:${target.index}`;
    case "tanda":
      return `tanda:${target.index}`;
    // Never a place on the page (➡'s, after a track), but named all the same.
    case "tandaAt":
      return `tandaAt:${target.index}:${target.at}`;
    case "cortina":
      return `cortina:${target.slot}`;
  }
}

/** Decodes a `data-drop-target` value; null if it isn't one. */
export function decodeTarget(encoded: string | null | undefined): DropTarget | null {
  const [kind, number] = (encoded ?? "").split(":");
  const n = Number(number);
  if (kind === "newTanda" && number === undefined) return { kind: "newTanda" };
  if (kind === "tanda" && Number.isInteger(n)) return { kind: "tanda", index: n };
  if (kind === "newTandaAt" && Number.isInteger(n)) return { kind: "newTandaAt", index: n };
  if (kind === "cortina" && Number.isInteger(n)) return { kind: "cortina", slot: n };
  return null;
}

/**
 * The drop target under `point`, or null if it isn't over one (the header,
 * the toolbar...). Only marked elements are targets, so what's highlighted is
 * always what's under the cursor.
 */
export function dropTargetAt(point: Point): DropTarget | null {
  const element = document.elementFromPoint(point.x, point.y);
  const marked = element?.closest(`[${DROP_TARGET_ATTRIBUTE}]`);
  return decodeTarget(marked?.getAttribute(DROP_TARGET_ATTRIBUTE));
}
