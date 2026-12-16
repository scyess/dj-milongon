import { describe, expect, it } from "vitest";
import type { Track } from "../../ipc/bindings/Track";
import { makeTrackView } from "../../test/milonga";
import { nextSort, sortCortinas } from "./cortinaSort";

const file = (title: string, durationMs: number | null): Track => ({
  ...makeTrackView({ title }).track,
  durationMs,
});
const titles = (tracks: Track[]) => tracks.map((t) => t.title);

describe("sorting the cortina list", () => {
  const folder = [
    file("rock around", 150_000),
    file("Ángel", 200_000),
    file("Bésame", null),
    file("Adiós", 150_000),
  ];

  it("keeps the folder's order with no sort", () => {
    expect(sortCortinas(folder, null)).toBe(folder);
  });

  it("sorts by title, case and accents aside, either way", () => {
    expect(titles(sortCortinas(folder, { by: "title", descending: false }))).toEqual([
      "Adiós",
      "Ángel",
      "Bésame",
      "rock around",
    ]);
    expect(titles(sortCortinas(folder, { by: "title", descending: true }))).toEqual([
      "rock around",
      "Bésame",
      "Ángel",
      "Adiós",
    ]);
  });

  it("sorts by time either way, unknown times last, ties in the folder's order", () => {
    expect(titles(sortCortinas(folder, { by: "time", descending: false }))).toEqual([
      "rock around",
      "Adiós",
      "Ángel",
      "Bésame",
    ]);
    expect(titles(sortCortinas(folder, { by: "time", descending: true }))).toEqual([
      "Ángel",
      "rock around",
      "Adiós",
      "Bésame",
    ]);
  });

  it("goes ascending, descending, then back to the folder's order; one column at a time", () => {
    const up = nextSort(null, "title");
    expect(up).toEqual({ by: "title", descending: false });
    const down = nextSort(up, "title");
    expect(down).toEqual({ by: "title", descending: true });
    expect(nextSort(down, "title")).toBeNull();
    expect(nextSort(down, "time")).toEqual({ by: "time", descending: false });
  });
});
