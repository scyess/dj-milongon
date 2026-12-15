import { describe, expect, it } from "vitest";
import { clampSide, sideColumns, sideFromPointer, sideMax } from "./sideWidth";

describe("the side panel's width", () => {
  it("stays between 260 px and 60% of the body", () => {
    expect(sideMax(1000)).toBe(600);
    expect(clampSide(400, 1000)).toBe(400);
    expect(clampSide(100, 1000)).toBe(260);
    expect(clampSide(900, 1000)).toBe(600);
    // A narrow window: never below the narrowest.
    expect(sideMax(300)).toBe(260);
    expect(clampSide(900, 300)).toBe(260);
  });

  it("follows the pointer, which holds the border by its middle", () => {
    expect(sideFromPointer(1000, 600)).toBe(395);
  });

  it("lays out the milonga, the border and the panel", () => {
    expect(sideColumns(320)).toBe("minmax(0, 1fr) 10px max(260px, min(320px, 60%))");
  });
});
