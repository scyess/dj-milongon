import type { Modifier } from "@dnd-kit/core";
import { describe, expect, it } from "vitest";
import { sidewaysOnly } from "./columnDrag";

describe("a dragged column header", () => {
  it("moves sideways only", () => {
    const transform = { x: 40, y: 25, scaleX: 1, scaleY: 1 };
    const args = { transform } as Parameters<Modifier>[0];
    expect(sidewaysOnly(args)).toEqual({ x: 40, y: 0, scaleX: 1, scaleY: 1 });
  });
});
