import { describe, expect, it } from "vitest";
import { makeDropped, makeTrack } from "../test/tracks";
import { describeDrop, formatDuration } from "./format";

describe("formatDuration", () => {
  it("formats minutes and zero-padded seconds", () => {
    expect(formatDuration(181_000)).toBe("3:01");
    expect(formatDuration(59_600)).toBe("1:00");
    expect(formatDuration(0)).toBe("0:00");
  });

  it("is empty when unknown", () => {
    expect(formatDuration(null)).toBe("");
  });
});

describe("describeDrop", () => {
  it("says nothing when every dropped item was audio", () => {
    expect(describeDrop(makeDropped([makeTrack()]))).toBeNull();
  });

  it("mentions skipped items", () => {
    expect(describeDrop(makeDropped([makeTrack()], 1))).toBe("Skipped 1 item that isn't audio.");
    expect(describeDrop(makeDropped([makeTrack()], 3))).toBe("Skipped 3 items that aren't audio.");
  });

  it("says when nothing usable was dropped", () => {
    expect(describeDrop(makeDropped([], 2))).toBe("No audio files found in what you dropped.");
    expect(describeDrop(makeDropped([]))).toBe("No audio files found in what you dropped.");
  });
});
