import { describe, expect, it } from "vitest";
import { DEFAULT_COLUMNS, moveColumn } from "./columns";

describe("moving a track column", () => {
  it("takes the place of the column it's dropped on", () => {
    expect(moveColumn(DEFAULT_COLUMNS, "time", "title")).toEqual([
      "time",
      "title",
      "orchestra",
      "singer",
      "year",
      "genre",
      "preview",
    ]);
    expect(moveColumn(DEFAULT_COLUMNS, "title", "genre")).toEqual([
      "orchestra",
      "singer",
      "year",
      "genre",
      "title",
      "time",
      "preview",
    ]);
  });

  it("changes nothing dropped on itself or on something unknown", () => {
    expect(moveColumn(DEFAULT_COLUMNS, "year", "year")).toBe(DEFAULT_COLUMNS);
  });
});
