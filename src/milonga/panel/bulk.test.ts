import { describe, expect, it } from "vitest";
import { makeTanda, makeTrackView, makeView } from "../../test/milonga";
import type { Row } from "../selection";
import { anyEdited, bulkChanges, bulkReset, canClearAll, shared, writePlan } from "./bulk";

// Two Pugliese tracks: one with Morán, one with Chanel (its genre edited).
const recuerdo = makeTrackView({ title: "Recuerdo", year: 1944 });
const yumba = makeTrackView({ title: "La yumba", year: 1946, singer: "Roberto Chanel" }, false, {
  genre: "Milonga",
});
const tracks = [recuerdo, yumba];

describe("editing several tracks", () => {
  it("shows a field's value only when they all share it", () => {
    expect(shared(tracks, "orchestra")).toBe("Osvaldo Pugliese");
    expect(shared(tracks, "singer")).toBeNull();
    expect(shared(tracks, "genre"), "one edited to Milonga").toBeNull();
    expect(shared(tracks, "genre", "tags"), "their files agree").toBe("Tango");
    expect(anyEdited(tracks, "genre")).toBe(true);
    expect(anyEdited(tracks, "singer")).toBe(false);
  });

  it("sets only that field, by id, against each track's own file", () => {
    expect(bulkChanges(tracks, "singer", "Roberto Chanel")).toEqual([
      { id: recuerdo.id, overrides: { singer: "Roberto Chanel" } },
      // Its own file's singer: no edit for this one.
      { id: yumba.id, overrides: { singer: null } },
    ]);
    expect(bulkChanges(tracks, "year", "1950")).toEqual([
      { id: recuerdo.id, overrides: { year: 1950 } },
      { id: yumba.id, overrides: { year: 1950 } },
    ]);
    expect(bulkChanges(tracks, "year", "fifty")).toBe("invalid");
    // An empty year hides it where the file has one; an empty title is the file's.
    const noYear = makeTrackView({ title: "Untagged", year: null });
    expect(bulkChanges([recuerdo, noYear], "year", "")).toEqual([
      { id: recuerdo.id, overrides: { year: "" } },
      { id: noYear.id, overrides: { year: null } },
    ]);
    expect(bulkChanges(tracks, "title", "")).toEqual([
      { id: recuerdo.id, overrides: { title: null } },
      { id: yumba.id, overrides: { title: null } },
    ]);
  });

  it("offers Clear for all on a Mixed field, never the title", () => {
    expect(canClearAll(tracks, "singer")).toBe(true);
    expect(canClearAll(tracks, "orchestra"), "shared: emptied by typing").toBe(false);
    expect(shared(tracks, "title")).toBeNull();
    expect(canClearAll(tracks, "title")).toBe(false);
    // Cleared: hidden where a file has a value; no edit where it has none.
    const noSinger = makeTrackView({ title: "Instrumental", singer: null });
    expect(bulkChanges([recuerdo, noSinger], "singer", "")).toEqual([
      { id: recuerdo.id, overrides: { singer: "" } },
      { id: noSinger.id, overrides: { singer: null } },
    ]);
  });

  it("takes a field back to each file's value", () => {
    expect(bulkReset(tracks)).toEqual([
      { id: recuerdo.id, overrides: {} },
      { id: yumba.id, overrides: {} },
    ]);
  });
});

describe("what writing several tracks writes", () => {
  const row = (tanda: number, index: number): Row => ({ kind: "track", at: { tanda, index } });

  it("each edited file once; missing files skipped and counted", () => {
    const missing = makeTrackView({ title: "Gone" }, true, { genre: "Vals" });
    const view = makeView({
      tandas: [{ ...makeTanda([]), tracks: [recuerdo, yumba, missing] }],
    });
    const plan = writePlan(view, [row(0, 0), row(0, 1), row(0, 2)]);
    expect(plan.writes.map(({ track }) => track.id)).toEqual([yumba.id]);
    expect(plan).toMatchObject({ conflict: null, missing: 1 });
  });

  it("the same file twice: once with the same edits, not at all with different ones", () => {
    const again = { ...yumba, id: 9001 };
    const same = makeView({ tandas: [{ ...makeTanda([]), tracks: [yumba, again] }] });
    expect(writePlan(same, [row(0, 0), row(0, 1)]).writes).toHaveLength(1);
    const other = { ...yumba, id: 9002, overrides: { genre: "Vals" } };
    const differ = makeView({ tandas: [{ ...makeTanda([]), tracks: [yumba, other] }] });
    expect(writePlan(differ, [row(0, 0), row(0, 1)]).conflict).toBe("La yumba.mp3");
  });
});
