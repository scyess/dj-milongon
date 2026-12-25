import { describe, expect, it } from "vitest";
import { LOOK } from "../test/display";
import { fontStack } from "./fonts";
import { lookStyle, luminance, quieter } from "./look";

describe("the display's look", () => {
  it("knows light colors from dark ones", () => {
    expect(luminance("#000000")).toBe(0);
    expect(luminance("#ffffff")).toBeCloseTo(1);
    expect(luminance("#f4f1ea")).toBeGreaterThan(0.8);
  });

  it("makes light text quieter by darkening it, and dark text by lightening it", () => {
    expect(quieter("#ffffff", 0.5)).toBe("#808080");
    expect(quieter("#000000", 0.5)).toBe("#808080");
    expect(quieter("#202020", 0.25)).toBe("#585858");
    expect(luminance(quieter("#f4f1ea", 0.35))).toBeLessThan(luminance("#f4f1ea"));
  });

  it("names an installed font, falling back to the default font without it", () => {
    expect(fontStack("Cinzel")).toBe('"Cinzel", Georgia, serif');
    expect(fontStack("Didot")).toBe('"Didot", "Lobster", cursive');
    // A name can't end the value or break out of its quotes.
    expect(fontStack('Odd "Font"\\\n')).toBe('"Odd \\"Font\\"\\\\ ", "Lobster", cursive');
  });

  it("becomes custom properties for the stylesheet", () => {
    expect(lookStyle(LOOK, null)).toEqual({
      "--display-font": '"Lobster", cursive',
      "--display-text": "#f4f1ea",
      "--display-muted": quieter("#f4f1ea", 0.35),
      "--display-accent": "#e8b65c",
      "--display-bg": "#0b0b0f",
      "--display-image": "none",
      "--display-image-opacity": "1",
      "--display-main-size": "1",
      "--display-corner-size": "1",
    });
    expect(
      lookStyle({ ...LOOK, imageFade: 70, mainTextSize: 120, cornerTextSize: 75 }, "asset://x.jpg"),
    ).toMatchObject({
      "--display-image": 'url("asset://x.jpg")',
      "--display-image-opacity": "0.3",
      "--display-main-size": "1.2",
      "--display-corner-size": "0.75",
    });
  });
});
