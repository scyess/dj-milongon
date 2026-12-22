import { describe, expect, it } from "vitest";
import { tabKeyTarget } from "./tabKeys";

const key = (key: string, more = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  ...more,
});

describe("tabKeyTarget", () => {
  it("moves with the arrows, wrapping, and to the ends with Home and End", () => {
    expect(tabKeyTarget(key("ArrowRight"), 0, 3)).toBe(1);
    expect(tabKeyTarget(key("ArrowRight"), 2, 3)).toBe(0);
    expect(tabKeyTarget(key("ArrowLeft"), 0, 3)).toBe(2);
    expect(tabKeyTarget(key("Home"), 2, 3)).toBe(0);
    expect(tabKeyTarget(key("End"), 0, 3)).toBe(2);
  });

  it("leaves other keys, and those with a modifier, alone", () => {
    expect(tabKeyTarget(key("Enter"), 0, 3)).toBeNull();
    expect(tabKeyTarget(key("ArrowRight", { metaKey: true }), 0, 3)).toBeNull();
    expect(tabKeyTarget(key("ArrowRight", { altKey: true }), 0, 3)).toBeNull();
    expect(tabKeyTarget(key("ArrowRight"), 0, 0)).toBeNull();
  });
});
