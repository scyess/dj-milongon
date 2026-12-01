import type { DropTarget } from "../ipc/bindings/DropTarget";
import type { Point } from "../ipc/fileDrop";

/**
 * Drop targets are marked in the DOM with `data-drop-target`, encoded as
 * "tanda:2", "cortina:0" or "newTanda". Native drops only tell us a point,
 * so we look up which marked element is under it.
 */
export const DROP_TARGET_ATTRIBUTE = "data-drop-target";

export function encodeTarget(target: DropTarget): string {
  switch (target.kind) {
    case "newTanda":
      return "newTanda";
    case "tanda":
      return `tanda:${target.index}`;
    case "cortina":
      return `cortina:${target.slot}`;
  }
}

export function decodeTarget(encoded: string | undefined): DropTarget {
  const [kind, number] = (encoded ?? "").split(":");
  const n = Number(number);
  if (kind === "tanda" && Number.isInteger(n)) return { kind: "tanda", index: n };
  if (kind === "cortina" && Number.isInteger(n)) return { kind: "cortina", slot: n };
  return { kind: "newTanda" };
}

/** The drop target under `point`. Anywhere that isn't a tanda or cortina slot starts a new tanda. */
export function dropTargetAt(point: Point): DropTarget {
  const element = document.elementFromPoint(point.x, point.y);
  const marked = element?.closest(`[${DROP_TARGET_ATTRIBUTE}]`);
  return decodeTarget(marked?.getAttribute(DROP_TARGET_ATTRIBUTE) ?? undefined);
}
