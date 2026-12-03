import { describe, expect, it } from "vitest";
import { formatDuration } from "./duration";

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
