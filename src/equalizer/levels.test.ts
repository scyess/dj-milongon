import { describe, expect, it } from "vitest";
import { FLAT, presetOf, readLevel, showBalance, showLevel, withLevel } from "./levels";

describe("the equalizer's levels", () => {
  it("are shown with their sign, to a tenth of a dB", () => {
    expect([3, -2.5, 0, 15, -0.04, 0.06].map(showLevel)).toEqual([
      "+3",
      "−2.5",
      "0",
      "+15",
      "0",
      "+0.1",
    ]);
  });

  it("are read as typed, in any usual way", () => {
    expect(["3", "+3", "-2.5", "−2,5", " 4 dB ", ".5", "-0", "15", "-15"].map(readLevel)).toEqual([
      3, 3, -2.5, -2.5, 4, 0.5, 0, 15, -15,
    ]);
  });

  it("refuse what isn't a level in the range", () => {
    for (const text of ["", "abc", "15.1", "-16", "3+", "1e1", "--2", "Infinity"]) {
      expect(readLevel(text), text).toBeNull();
    }
  });

  it("change one at a time, the pre-amp or a band", () => {
    expect(withLevel(FLAT, null, -3)).toEqual({ ...FLAT, preamp: -3 });
    const raised = withLevel(FLAT, 9, 6);
    expect(raised.bands[9]).toBe(6);
    expect(FLAT.bands[9]).toBe(0);
  });
});

describe("the balance", () => {
  it("is shown as the center or how far to a side", () => {
    expect([0, 0.4, 30, -45, -100].map(showBalance)).toEqual([
      "Center",
      "Center",
      "Right 30",
      "Left 45",
      "Left 100",
    ]);
  });
});

describe("the preset shown", () => {
  it("is the first whose pre-amp and bands the levels are, whatever the balance and mono", () => {
    const warm = withLevel(FLAT, 0, 4);
    const presets = [
      { name: "A warm", levels: warm },
      { name: "B warm too", levels: warm },
      { name: "Flat", levels: FLAT },
    ];
    expect(presetOf(presets, { ...warm, balance: 30, mono: true })).toBe("A warm");
    expect(presetOf(presets, FLAT)).toBe("Flat");
    expect(presetOf(presets, withLevel(warm, 1, 0.1))).toBeNull();
    expect(presetOf([], FLAT)).toBeNull();
    // Alike: the one chosen, else the first.
    const alike = [...presets, { name: "Z warm", levels: warm }];
    expect(presetOf(alike, warm, "Z warm")).toBe("Z warm");
    expect(presetOf(alike, warm, "Flat")).toBe("A warm");
  });
});
