import { describe, expect, it } from "vitest";
import { sideColumns } from "./sideWidth";

describe("the side panel's width", () => {
  it("lays out the milonga, the border and the panel", () => {
    expect(sideColumns(320)).toBe("minmax(0, 1fr) 10px max(260px, min(320px, 60%))");
  });
});
