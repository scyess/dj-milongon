import { describe, expect, it } from "vitest";
import { makeDropResult, makeView } from "../test/milonga";
import { describeDrop, describeExport } from "./format";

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

describe("describeExport", () => {
  it("says how many files it listed, and why any were left out", () => {
    expect(describeExport({ path: "/p/Saturday.m3u8", files: 48, leftOut: 0 })).toBe(
      "Exported 48 files to “Saturday.m3u8”.",
    );
    expect(describeExport({ path: "/p/Sat.m3u", files: 1, leftOut: 1 })).toBe(
      "Exported 1 file to “Sat.m3u”. 1 file was left out: a line break in a file's name can't go in a playlist.",
    );
    expect(describeExport({ path: "/p/Sat.m3u", files: 0, leftOut: 2 })).toMatch(
      /^Exported 0 files to “Sat.m3u”. 2 files were left out/,
    );
  });
});
