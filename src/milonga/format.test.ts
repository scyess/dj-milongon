import { describe, expect, it } from "vitest";
import { makeDropResult, makeView } from "../test/milonga";
import { describeDrop } from "./format";

describe("describeDrop", () => {
  const view = makeView();

  it("says nothing when the drop went in as expected", () => {
    expect(describeDrop(makeDropResult(view, { added: 4 }))).toBeNull();
  });

  it("says when nothing usable was dropped", () => {
    expect(describeDrop(makeDropResult(view, { added: 0, skipped: 2 }))).toBe(
      "No audio files found in what you dropped.",
    );
  });

  it("mentions skipped items", () => {
    expect(describeDrop(makeDropResult(view, { skipped: 1 }))).toBe(
      "Skipped 1 item that isn't audio.",
    );
    expect(describeDrop(makeDropResult(view, { skipped: 3 }))).toBe(
      "Skipped 3 items that aren't audio.",
    );
  });

  it("explains that a cortina slot takes one file", () => {
    expect(describeDrop(makeDropResult(view, { unused: 2, skipped: 1 }))).toBe(
      "A cortina slot holds one file, so only the first of 3 was used. Skipped 1 item that isn't audio.",
    );
  });
});
