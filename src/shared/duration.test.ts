import { describe, expect, it } from "vitest";
import { describeTime, formatDuration } from "./duration";

describe("formatDuration", () => {
  it("formats minutes and zero-padded seconds", () => {
    expect(formatDuration(181_000)).toBe("3:01");
    expect(formatDuration(59_600)).toBe("1:00");
    expect(formatDuration(0)).toBe("0:00");
  });

  it("adds hours from an hour on", () => {
    expect(formatDuration(4_993_000)).toBe("1:23:13");
    expect(formatDuration(3_600_000)).toBe("1:00:00");
    expect(formatDuration(3_599_600)).toBe("1:00:00");
    expect(formatDuration(36_061_000)).toBe("10:01:01");
  });

  it("is empty when unknown", () => {
    expect(formatDuration(null)).toBe("");
  });
});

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
