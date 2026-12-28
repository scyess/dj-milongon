import { describe, expect, it } from "vitest";
import { withinWindow } from "./ColumnMenu";

describe("withinWindow", () => {
  const room = { width: 800, height: 600 };
  const box = { width: 200, height: 300 };

  it("leaves a menu that fits where it was opened", () => {
    expect(withinWindow(100, 50, box, room)).toEqual({ left: 100, top: 50 });
  });

  it("moves one that would spill past the right or bottom edge back in", () => {
    expect(withinWindow(700, 500, box, room)).toEqual({ left: 596, top: 296 });
  });

  it("keeps one larger than the window at its top left corner", () => {
    expect(withinWindow(10, 10, { width: 900, height: 700 }, room)).toEqual({ left: 4, top: 4 });
  });
});
