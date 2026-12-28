import { describe, expect, it } from "vitest";
import type { BpmProgress } from "../ipc/bindings/BpmProgress";
import { describeFindBpm, findBpmQuestion } from "./findBpm";

const progress = (over: Partial<BpmProgress>): BpmProgress => ({
  seq: 1,
  total: 0,
  done: 0,
  written: 0,
  failed: [],
  finished: true,
  cancelled: false,
  ...over,
});

describe("Find BpM's question", () => {
  it("names one track, saying the BPM it replaces", () => {
    expect(findBpmQuestion([{ name: "Recuerdo.mp3", bpm: null }])).toEqual({
      title: "Find BpM and write it to the file?",
      text: "Find the BpM of “Recuerdo.mp3” and write it into its tags? This changes the audio file itself.",
    });
    expect(findBpmQuestion([{ name: "Recuerdo.mp3", bpm: 128 }]).text).toBe(
      "Find the BpM of “Recuerdo.mp3” and write it into its tags, replacing its BPM (128)? This changes the audio file itself.",
    );
  });

  it("counts several, and how many have a BPM to replace", () => {
    const some = findBpmQuestion([
      { name: "a.mp3", bpm: 120 },
      { name: "b.mp3", bpm: null },
      { name: "c.mp3", bpm: 98 },
    ]);
    expect(some).toEqual({
      title: "Find BpM and write it to 3 files?",
      text: "Find the BpM of 3 tracks and write it into their tags? 2 have a BPM already, which will be replaced. This changes each of these audio files itself.",
    });
    const one = findBpmQuestion([
      { name: "a.mp3", bpm: 120 },
      { name: "b.mp3", bpm: null },
    ]);
    expect(one.text).toContain(" 1 has a BPM already, which will be replaced.");
    const each = findBpmQuestion([
      { name: "a.mp3", bpm: 120 },
      { name: "b.mp3", bpm: 64 },
    ]);
    expect(each.text).toContain(" Each has a BPM already, which will be replaced.");
    const none = findBpmQuestion([
      { name: "a.mp3", bpm: null },
      { name: "b.mp3", bpm: null },
    ]);
    expect(none.text).toBe(
      "Find the BpM of 2 tracks and write it into their tags? This changes each of these audio files itself.",
    );
  });
});

describe("what Find BpM did", () => {
  it("says how many were written, and which weren't, and why", () => {
    expect(describeFindBpm(progress({ total: 12, done: 12, written: 12 }))).toBe(
      "Wrote the BpM of 12 tracks.",
    );
    expect(
      describeFindBpm(
        progress({
          total: 2,
          done: 2,
          written: 1,
          failed: [{ name: "a.mp3", reason: "the file is missing" }],
        }),
      ),
    ).toBe("Wrote the BpM of 1 track. No BpM written for “a.mp3”: the file is missing.");
    const failed = ["a", "b", "c", "d"].map((n) => ({ name: `${n}.mp3`, reason: "no beat" }));
    expect(describeFindBpm(progress({ total: 4, done: 4, failed }))).toBe(
      "No BpM written for 4 tracks: “a.mp3” (no beat), “b.mp3” (no beat), “c.mp3” (no beat) and 1 more.",
    );
  });

  it("says where Cancel stopped it", () => {
    expect(describeFindBpm(progress({ total: 12, done: 3, written: 3, cancelled: true }))).toBe(
      "Stopped after 3 of 12 tracks. Wrote the BpM of 3 tracks.",
    );
    expect(describeFindBpm(progress({ total: 12, cancelled: true }))).toBe(
      "Stopped after 0 of 12 tracks. Wrote the BpM of 0 tracks.",
    );
  });
});
