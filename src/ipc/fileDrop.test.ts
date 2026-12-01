import { describe, expect, it } from "vitest";
import { toCssPixels } from "./fileDrop";

describe("toCssPixels", () => {
  const mac = { windows: false, scale: 2 };

  it("uses macOS positions in points, minus the inset above the page, even on Retina", () => {
    expect(toCssPixels({ x: 300, y: 120 }, { ...mac, topInset: 30 })).toEqual({ x: 300, y: 90 });
  });

  it("needs no correction when the page fills the webview (full screen)", () => {
    expect(toCssPixels({ x: 300, y: 120 }, { ...mac, topInset: 0 })).toEqual({ x: 300, y: 120 });
  });

  it("scales Windows positions, which are physical pixels", () => {
    const windows = { windows: true, scale: 1.5, topInset: 0 };
    expect(toCssPixels({ x: 300, y: 120 }, windows)).toEqual({ x: 200, y: 80 });
  });
});
