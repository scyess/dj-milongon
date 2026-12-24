import { describe, expect, it } from "vitest";
import { toBars, xOf } from "./bars";

describe("a waveform's bars", () => {
  it("are each their columns' loudest, scaled to the track's loudest", () => {
    const waveform = { peaks: [10, 50, 100, 20], levels: [5, 25, 40, 10] };
    expect(toBars(waveform, 2)).toEqual([
      { peak: 0.5, level: 0.25 },
      { peak: 1, level: 0.4 },
    ]);
    // More bars than columns: a column repeats.
    expect(toBars(waveform, 8).map((b) => b.peak)).toEqual([0.1, 0.1, 0.5, 0.5, 1, 1, 0.2, 0.2]);
  });

  it("are none for no room or no columns, and silence stays flat", () => {
    expect(toBars({ peaks: [1, 2], levels: [1, 2] }, 0)).toEqual([]);
    expect(toBars({ peaks: [], levels: [] }, 10)).toEqual([]);
    expect(toBars({ peaks: [0, 0], levels: [0, 0] }, 2)).toEqual([
      { peak: 0, level: 0 },
      { peak: 0, level: 0 },
    ]);
  });

  it("place a time across the width, within it", () => {
    expect(xOf(30_000, 120_000, 400)).toBe(100);
    expect(xOf(200_000, 120_000, 400)).toBe(400);
    expect(xOf(-5, 120_000, 400)).toBe(0);
    expect(xOf(30_000, null, 400)).toBe(0);
  });
});
