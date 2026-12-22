import { describe, expect, it } from "vitest";
import { nextSort, sameSort, sortedBy, sortWord } from "./sort";

describe("sorting a list by a column", () => {
  it("goes ascending, descending, then back to the list's own order as a header is clicked", () => {
    expect(nextSort(null, "year")).toEqual({ by: "year", descending: false });
    expect(nextSort({ by: "year", descending: false }, "year")).toEqual({
      by: "year",
      descending: true,
    });
    expect(nextSort({ by: "year", descending: true }, "year")).toBeNull();
    expect(nextSort({ by: "year", descending: true }, "title")).toEqual({
      by: "title",
      descending: false,
    });
  });

  it("says how a column is sorted, in words", () => {
    expect(sortWord({ by: "year", descending: true }, "year")).toBe("descending");
    expect(sortWord({ by: "year", descending: false }, "year")).toBe("ascending");
    expect(sortWord({ by: "year", descending: false }, "title")).toBeNull();
    expect(sortWord(null, "title")).toBeNull();
  });

  it("tells sorts apart by what they say, not which object", () => {
    expect(sameSort({ by: "a", descending: true }, { by: "a", descending: true })).toBe(true);
    expect(sameSort({ by: "a", descending: true }, { by: "a", descending: false })).toBe(false);
    expect(sameSort(null, null)).toBe(true);
    expect(sameSort(null, { by: "a", descending: false })).toBe(false);
  });

  it("sorts text as a person reads it, numbers as numbers, no value last, ties in order", () => {
    const items = [
      { n: "Track 10", v: 2 },
      { n: "ángel", v: null },
      { n: "Track 9", v: 2 },
      { n: "Bésame", v: 1 },
    ];
    const byName = sortedBy(items, (i) => i.n, false).map((i) => i.n);
    expect(byName).toEqual(["ángel", "Bésame", "Track 9", "Track 10"]);
    const byValue = sortedBy(items, (i) => i.v, true).map((i) => i.n);
    expect(byValue).toEqual(["Track 10", "Track 9", "Bésame", "ángel"]);
  });
});
