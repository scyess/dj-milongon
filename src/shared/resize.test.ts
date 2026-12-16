import { describe, expect, it } from "vitest";
import { arrowStep, clampRound } from "./resize";

describe("resize helpers", () => {
  it("clamp to whole pixels", () => {
    expect(clampRound(12.6, 0, 100)).toBe(13);
    expect(clampRound(-5, 0, 100)).toBe(0);
    expect(clampRound(500, 0, 100)).toBe(100);
  });

  it("turn arrow keys into steps, bigger with Shift", () => {
    expect(arrowStep({ key: "ArrowDown", shiftKey: false }, "ArrowUp", "ArrowDown")).toBe(10);
    expect(arrowStep({ key: "ArrowUp", shiftKey: true }, "ArrowUp", "ArrowDown")).toBe(-50);
    expect(arrowStep({ key: "Home", shiftKey: false }, "ArrowUp", "ArrowDown")).toBeUndefined();
  });
});
