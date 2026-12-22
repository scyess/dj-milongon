import { describe, expect, it } from "vitest";
import { moveItem, moveOnto } from "./arrays";
import { DEFAULT_COLUMNS as USUAL_COLUMNS } from "./trackColumns";

describe("moving an item onto another (a column's header, a tag)", () => {
  it("takes the place of the one it's dropped on", () => {
    expect(moveOnto(USUAL_COLUMNS, "time", "title")).toEqual([
      "time",
      "title",
      "orchestra",
      "singer",
      "year",
      "genre",
      "preview",
    ]);
    expect(moveOnto(USUAL_COLUMNS, "title", "genre")).toEqual([
      "orchestra",
      "singer",
      "year",
      "genre",
      "title",
      "time",
      "preview",
    ]);
  });

  it("is nothing dropped on itself, on nothing, or for one not there", () => {
    expect(moveOnto(USUAL_COLUMNS, "year", "year")).toBeNull();
    expect(moveOnto(USUAL_COLUMNS, "year", null)).toBeNull();
    expect(moveOnto(["title"], "year", "title")).toBeNull();
  });

  it("moves by place, unchanged out of range", () => {
    expect(moveItem(["a", "b", "c"], 0, 2)).toEqual(["b", "c", "a"]);
    const same = ["a"];
    expect(moveItem(same, 0, 3)).toBe(same);
  });
});
