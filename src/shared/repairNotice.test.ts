import { describe, expect, it } from "vitest";
import { describeRepair } from "./repairNotice";

const result = (missing: number, found: number, notFound: string[], unclear: string[]) => ({
  missing,
  found,
  notFound,
  unclear,
});

describe("describeRepair", () => {
  it("says how many the milonga repaired, and why the rest weren't", () => {
    expect(describeRepair(result(1, 1, [], []))).toBe("Repaired 1 of 1 missing file.");
    expect(describeRepair(result(15, 12, ["a.mp3", "b.mp3"], ["c.mp3"]))).toBe(
      "Repaired 12 of 15 missing files. 2 weren't found. “c.mp3” was found in several places, none a better match, so left as it was.",
    );
    expect(describeRepair(result(6, 0, ["a.mp3"], ["1", "2", "3", "4", "5"]))).toBe(
      "Repaired 0 of 6 missing files. 1 wasn't found. “1”, “2”, “3” and 2 more were found in several places, none a better match, so left as they were.",
    );
    expect(describeRepair(result(0, 0, [], []))).toBe("No files are missing.");
  });

  it("says how many the library's repair also repaired in the milonga", () => {
    expect(describeRepair({ ...result(4, 3, ["d.mp3"], []), inMilonga: 2 })).toBe(
      "Repaired 3 of 4 missing files. 2 were repaired in the milonga too. 1 wasn't found.",
    );
    expect(describeRepair({ ...result(1, 1, [], []), inMilonga: 1 })).toBe(
      "Repaired 1 of 1 missing file. 1 was repaired in the milonga too.",
    );
  });
});
