import { describe, expect, it } from "vitest";
import type { DropTarget } from "../ipc/bindings/DropTarget";
import { aimAt } from "../test/milonga";
import { decodeTarget, dropTargetAt, encodeTarget } from "./dropTarget";

describe("drop target encoding", () => {
  it("round-trips every kind of target", () => {
    const targets: DropTarget[] = [
      { kind: "newTanda" },
      { kind: "tanda", index: 3 },
      { kind: "cortina", slot: 0 },
      { kind: "newTandaAt", index: 2 },
    ];
    for (const target of targets) {
      expect(decodeTarget(encodeTarget(target))).toEqual(target);
    }
  });

  it("treats anything unrecognized as no target", () => {
    expect(decodeTarget(undefined)).toBeNull();
    expect(decodeTarget("")).toBeNull();
    expect(decodeTarget("tanda:x")).toBeNull();
    expect(decodeTarget("newTanda:1")).toBeNull();
    expect(decodeTarget("newTandaAt")).toBeNull();
  });
});

describe("dropTargetAt", () => {
  it("finds the marked element under the point, from any descendant", () => {
    document.body.innerHTML = `<section data-drop-target="tanda:2"><table><tr><td id="cell">x</td></tr></table></section>`;
    aimAt(document.getElementById("cell"));
    expect(dropTargetAt({ x: 1, y: 1 })).toEqual({ kind: "tanda", index: 2 });
  });

  it("finds no target when the point is over nothing marked", () => {
    document.body.innerHTML = `<div id="plain"></div>`;
    aimAt(document.getElementById("plain"));
    expect(dropTargetAt({ x: 1, y: 1 })).toBeNull();
    aimAt(null);
    expect(dropTargetAt({ x: 1, y: 1 })).toBeNull();
  });
});
