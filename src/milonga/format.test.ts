import { describe, expect, it } from "vitest";
import { makeDropResult, makeView } from "../test/milonga";
import { describeDrop, describeRepair, describeTime } from "./format";

describe("describeTime", () => {
  it("shows the time", () => {
    expect(describeTime({ ms: 723_000, unknown: 0 })).toEqual({ text: "12:03", note: null });
  });

  it("marks a time that leaves out tracks of unknown length", () => {
    expect(describeTime({ ms: 723_000, unknown: 1 })).toEqual({
      text: "12:03",
      note: "Not counting 1 track of unknown length",
    });
    expect(describeTime({ ms: 0, unknown: 2 }).note).toBe(
      "Not counting 2 tracks of unknown length",
    );
  });
});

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

describe("describeRepair", () => {
  const result = (missing: number, found: number, notFound: string[], unclear: string[]) => ({
    view: makeView(),
    missing,
    found,
    notFound,
    unclear,
  });

  it("says how many were repaired, and why the rest weren't", () => {
    expect(describeRepair(result(1, 1, [], []))).toBe("Repaired 1 of 1 missing file.");
    expect(describeRepair(result(15, 12, ["a.mp3", "b.mp3"], ["c.mp3"]))).toBe(
      "Repaired 12 of 15 missing files. 2 weren't found. “c.mp3” was found in several places, none a better match, so left as it was.",
    );
    expect(describeRepair(result(6, 0, ["a.mp3"], ["1", "2", "3", "4", "5"]))).toBe(
      "Repaired 0 of 6 missing files. 1 wasn't found. “1”, “2”, “3” and 2 more were found in several places, none a better match, so left as they were.",
    );
    expect(describeRepair(result(0, 0, [], []))).toBe("No files are missing.");
  });
});
