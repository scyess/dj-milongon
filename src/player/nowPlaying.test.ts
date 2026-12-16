import { describe, expect, it } from "vitest";
import type { NowPlaying } from "../ipc/bindings/NowPlaying";
import { makeTanda, makeTrackView, makeView } from "../test/milonga";
import { describeItem, samePos } from "./nowPlaying";

const view = makeView({
  tandas: [makeTanda(["Recuerdo", "La yumba"]), makeTanda(["Bahía Blanca"])],
  cortinas: [makeTrackView({ title: "Fly me to the moon", orchestra: "Frank Sinatra" })],
});

function item(at: NowPlaying["at"], path = "/music/x.mp3"): NowPlaying {
  return { at, cortina: at?.kind === "cortina", path, positionMs: 0, durationMs: null };
}

describe("describeItem", () => {
  it("places a track in its tanda by the tanda's name, if it has one", () => {
    const named = {
      ...view,
      tandas: view.tandas.map((t, i) => (i === 1 ? { ...t, label: "Di Sarli set" } : t)),
    };
    expect(describeItem(named, item({ kind: "track", tanda: 1, index: 0 })).place).toBe(
      "Di Sarli set, track 1",
    );
  });

  it("names tracks and cortinas as the milonga shows them", () => {
    expect(describeItem(view, item({ kind: "track", tanda: 0, index: 1 }))).toEqual({
      title: "La yumba",
      detail: "Osvaldo Pugliese",
      place: "Tanda 1, track 2",
    });
    expect(describeItem(view, item({ kind: "cortina", slot: 0 }))).toEqual({
      title: "Fly me to the moon",
      detail: "Frank Sinatra",
      place: "Cortina 1",
    });
  });

  it("falls back to the file name for an item no longer in the milonga", () => {
    expect(describeItem(view, item(null, "/music/Gone.flac"))).toEqual({
      title: "Gone.flac",
      detail: null,
      place: "No longer in the milonga",
    });
  });
});

describe("samePos", () => {
  it("compares positions", () => {
    const track = { kind: "track", tanda: 1, index: 0 } as const;
    expect(samePos(track, { kind: "track", tanda: 1, index: 0 })).toBe(true);
    expect(samePos(track, { kind: "track", tanda: 1, index: 1 })).toBe(false);
    expect(samePos(track, { kind: "cortina", slot: 1 })).toBe(false);
    expect(samePos({ kind: "cortina", slot: 1 }, { kind: "cortina", slot: 1 })).toBe(true);
    expect(samePos(null, track)).toBe(false);
  });
});
