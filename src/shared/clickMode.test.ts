import { describe, expect, it } from "vitest";
import { clickMode, withSelectionKey } from "./clickMode";

const keys = (held: Partial<Record<"shiftKey" | "metaKey" | "ctrlKey", boolean>> = {}) => ({
  shiftKey: false,
  metaKey: false,
  ctrlKey: false,
  ...held,
});

describe("clickMode", () => {
  it("on a Mac: ⌘ adds, Shift ranges, Ctrl (a right-click) does nothing", () => {
    expect(clickMode(keys(), true)).toBe("only");
    expect(clickMode(keys({ metaKey: true }), true)).toBe("toggle");
    expect(clickMode(keys({ shiftKey: true }), true)).toBe("range");
    expect(clickMode(keys({ ctrlKey: true }), true)).toBeNull();
  });

  it("elsewhere: Ctrl adds, Shift ranges, the Windows key does nothing", () => {
    expect(clickMode(keys({ ctrlKey: true }), false)).toBe("toggle");
    expect(clickMode(keys({ shiftKey: true }), false)).toBe("range");
    expect(clickMode(keys({ metaKey: true }), false)).toBeNull();
  });

  it("a tanda's header ignores any of them", () => {
    expect(withSelectionKey(keys())).toBe(false);
    expect(withSelectionKey(keys({ ctrlKey: true }))).toBe(true);
    expect(withSelectionKey(keys({ shiftKey: true }))).toBe(true);
  });
});
