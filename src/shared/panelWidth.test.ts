import { describe, expect, it } from "vitest";
import {
  clampPanel,
  panelColumn,
  panelFromPointer,
  panelMax,
  type PanelLimits,
} from "./panelWidth";

const LIMITS: PanelLimits = { usual: 300, min: 260, maxShare: 0.6 };

describe("a panel's width beside the milonga", () => {
  it("stays between its narrowest and its share of the body", () => {
    expect(panelMax(1000, LIMITS)).toBe(600);
    expect(clampPanel(400, 1000, LIMITS)).toBe(400);
    expect(clampPanel(100, 1000, LIMITS)).toBe(260);
    expect(clampPanel(900, 1000, LIMITS)).toBe(600);
    // A narrow window: never below the narrowest.
    expect(panelMax(300, LIMITS)).toBe(260);
    expect(clampPanel(900, 300, LIMITS)).toBe(260);
  });

  it("follows the pointer, which holds the border by its middle, from either side", () => {
    const body = { left: 100, right: 1100 };
    expect(panelFromPointer(body, 700, "right")).toBe(395);
    expect(panelFromPointer(body, 500, "left")).toBe(395);
  });

  it("is a grid column CSS keeps within the limits", () => {
    expect(panelColumn(320, LIMITS)).toBe("max(260px, min(320px, 60%))");
  });
});
