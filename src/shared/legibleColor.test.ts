import { describe, expect, it } from "vitest";
import { contrast, legibleOn, TEXT_CONTRAST } from "./legibleColor";

const WHITE = ["#ffffff"];
const DARK = ["#232326", "#29292d"];

/** A color's hue, in degrees, as HSL has it (enough to tell a yellow from a green). */
function hue(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
  const d = max - min;
  if (d === 0) return 0;
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
}

describe("a color kept legible on a theme's background", () => {
  it("measures contrast as WCAG does", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrast("#ffffff", "#ffffff")).toBe(1);
    expect(contrast("#767676", "#ffffff")).toBeCloseTo(4.54, 2);
  });

  it("leaves a color that contrasts enough as it is", () => {
    expect(legibleOn("#1D4ED8", WHITE)).toBe("#1d4ed8");
    expect(legibleOn("#ffd700", DARK)).toBe("#ffd700");
  });

  it("darkens a yellow on white just enough, still a yellow", () => {
    const shown = legibleOn("#ffd700", WHITE);
    expect(contrast(shown, "#ffffff")).toBeGreaterThanOrEqual(TEXT_CONTRAST);
    // Only just: a little lighter wouldn't do.
    expect(contrast(shown, "#ffffff")).toBeLessThan(TEXT_CONTRAST + 0.3);
    expect(Math.abs(hue(shown) - hue("#ffd700"))).toBeLessThan(6);
  });

  it("lightens a navy on the dark theme, on its pane and alternate rows both", () => {
    const shown = legibleOn("#000080", DARK);
    for (const bg of DARK) expect(contrast(shown, bg)).toBeGreaterThanOrEqual(TEXT_CONTRAST);
    // Still a blue: OKLCH keeps the hue as the eye sees it (HSL's drifts a little).
    expect(Math.abs(hue(shown) - hue("#000080"))).toBeLessThan(25);
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(shown.slice(i, i + 2), 16));
    expect(b).toBeGreaterThan(Math.max(r, g));
  });

  it("keeps a color the screen can't show within it (a saturated green made lighter)", () => {
    const shown = legibleOn("#00ff00", ["#000000"], 18);
    expect(shown).toMatch(/^#[0-9a-f]{6}$/);
    expect(contrast(shown, "#000000")).toBeGreaterThanOrEqual(18);
  });

  it("returns a color it can't read as it came", () => {
    expect(legibleOn("green", WHITE)).toBe("green");
  });
});
