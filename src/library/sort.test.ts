import { describe, expect, it } from "vitest";
import { makeLibraryTrack } from "../test/library";
import { sortTracks } from "./sort";

const TRACKS = [
  makeLibraryTrack({
    title: "Nada",
    orchestra: "Carlos Di Sarli",
    year: 1944,
    durationMs: 170_000,
  }),
  makeLibraryTrack({
    title: "Ándate",
    orchestra: "Osvaldo Pugliese",
    year: null,
    durationMs: 190_000,
  }),
  makeLibraryTrack({ title: "bahía", orchestra: null, year: 1957, durationMs: null }),
  makeLibraryTrack({
    title: "Track 10",
    orchestra: "Carlos Di Sarli",
    year: 1944,
    durationMs: 160_000,
  }),
  makeLibraryTrack({
    title: "Track 9",
    orchestra: "Juan D'Arienzo",
    year: 1937,
    durationMs: 150_000,
  }),
];

const titles = (by: Parameters<typeof sortTracks>[1]) =>
  sortTracks(TRACKS, by).map((track) => track.title);

describe("sorting the library", () => {
  it("leaves the tracks in path order with no sort", () => {
    expect(sortTracks(TRACKS, null)).toBe(TRACKS);
    expect(sortTracks(TRACKS, { by: "preview", descending: false })).toBe(TRACKS);
  });

  it("sorts text ignoring accents and case, numbers within it as numbers", () => {
    expect(titles({ by: "title", descending: false })).toEqual([
      "Ándate",
      "bahía",
      "Nada",
      "Track 9",
      "Track 10",
    ]);
  });

  it("puts tracks without a value last either way, ties kept in path order", () => {
    expect(titles({ by: "orchestra", descending: false })).toEqual([
      "Nada",
      "Track 10",
      "Track 9",
      "Ándate",
      "bahía",
    ]);
    expect(titles({ by: "year", descending: true })).toEqual([
      "bahía",
      "Nada",
      "Track 10",
      "Track 9",
      "Ándate",
    ]);
    expect(titles({ by: "time", descending: false })).toEqual([
      "Track 9",
      "Track 10",
      "Nada",
      "Ándate",
      "bahía",
    ]);
  });

  it("puts a blank title last, as a blank anything", () => {
    const blank = [makeLibraryTrack({ title: " " }), makeLibraryTrack({ title: "Nada" })];
    expect(sortTracks(blank, { by: "title", descending: false }).map((t) => t.title)).toEqual([
      "Nada",
      " ",
    ]);
  });
});
