import { describe, expect, it } from "vitest";
import { makeLibraryTrack } from "../test/library";
import {
  applyFilter,
  choices,
  filtering,
  fold,
  narrow,
  NO_FILTER,
  NONE,
  parseYears,
  spellingOf,
  type LibraryFilter,
  sameFilter,
} from "./filter";

const TRACKS = [
  makeLibraryTrack({
    title: "Recuerdo",
    orchestra: "Osvaldo Pugliese",
    singer: "Alberto Morán",
    year: 1944,
  }),
  makeLibraryTrack({
    title: "Bahía Blanca",
    orchestra: "Carlos Di Sarli",
    singer: null,
    year: 1957,
  }),
  makeLibraryTrack({
    title: "Nada",
    orchestra: "Carlos Di Sarli",
    singer: "Alberto Podestá",
    year: 1944,
  }),
  makeLibraryTrack({
    title: "Paciencia",
    orchestra: "Juan D'Arienzo",
    singer: "Enrique Carbel",
    year: 1937,
  }),
  makeLibraryTrack({
    title: "Desde el alma",
    orchestra: "Francisco Canaro",
    genre: "Vals",
    year: null,
  }),
];

const titles = (filter: Partial<LibraryFilter>) =>
  applyFilter(TRACKS, { ...NO_FILTER, ...filter }).map((track) => track.title);

describe("the library's filter", () => {
  it("shows everything until asked", () => {
    expect(filtering(NO_FILTER)).toBe(false);
    expect(titles({})).toHaveLength(5);
    expect(filtering({ ...NO_FILTER, years: " " })).toBe(false);
  });

  it("matches any value picked in one list, and every list", () => {
    expect(titles({ orchestra: ["Carlos Di Sarli", "Juan D'Arienzo"] })).toEqual([
      "Bahía Blanca",
      "Nada",
      "Paciencia",
    ]);
    expect(titles({ orchestra: ["Carlos Di Sarli"], singer: ["Alberto Podestá"] })).toEqual([
      "Nada",
    ]);
    // An instrumental: no singer.
    expect(titles({ singer: [NONE] })).toEqual(["Bahía Blanca"]);
    expect(titles({ genre: ["Vals"] })).toEqual(["Desde el alma"]);
  });

  it("takes a year, a range either way round, or one end", () => {
    expect(titles({ years: "1944" })).toEqual(["Recuerdo", "Nada"]);
    expect(titles({ years: "1940 – 1960" })).toEqual(["Recuerdo", "Bahía Blanca", "Nada"]);
    expect(titles({ years: "1960-1940" })).toEqual(["Recuerdo", "Bahía Blanca", "Nada"]);
    expect(titles({ years: "1950–" })).toEqual(["Bahía Blanca"]);
    expect(titles({ years: "–1940" })).toEqual(["Paciencia"]);
    // Text that isn't a year (yet) doesn't filter (the field says so).
    expect(titles({ years: "194" })).toHaveLength(5);
  });

  it("reads years", () => {
    expect(parseYears("")).toBeNull();
    expect(parseYears("1942")).toEqual({ from: 1942, to: 1942 });
    expect(parseYears("1938—1945")).toEqual({ from: 1938, to: 1945 });
    expect(parseYears("1940-")).toEqual({ from: 1940, to: null });
    expect(parseYears("1938−1945")).toEqual({ from: 1938, to: 1945 });
    expect(parseYears("1938‐1945")).toEqual({ from: 1938, to: 1945 });
    expect(parseYears("-")).toBe("invalid");
    expect(parseYears("42")).toBe("invalid");
  });

  it("lists each value with what picking it would show, by the rest of the filter", () => {
    const orchestras = choices(TRACKS, { ...NO_FILTER, years: "1944" }, "orchestra");
    expect(orchestras).toEqual([
      { value: "Carlos Di Sarli", count: 1 },
      { value: "Osvaldo Pugliese", count: 1 },
    ]);
    // Its own list leaves its own picks out of the counts.
    const picked = { ...NO_FILTER, orchestra: ["Carlos Di Sarli"] };
    expect(choices(TRACKS, picked, "orchestra")).toEqual([
      { value: "Carlos Di Sarli", count: 2 },
      { value: "Francisco Canaro", count: 1 },
      { value: "Juan D'Arienzo", count: 1 },
      { value: "Osvaldo Pugliese", count: 1 },
    ]);
    // Singers: alphabetical, accents ignored, "none" last.
    expect(choices(TRACKS, NO_FILTER, "singer").map((c) => c.value)).toEqual([
      "Alberto Morán",
      "Alberto Podestá",
      "Enrique Carbel",
      NONE,
    ]);
    // A value picked is listed even when the rest shows none of it.
    const gone = { ...NO_FILTER, singer: ["Alberto Morán"], years: "1957" };
    expect(choices(TRACKS, gone, "singer")).toEqual([
      { value: "Alberto Morán", count: 0 },
      { value: NONE, count: 1 },
    ]);
  });

  it("takes a genre's capitalization as the same genre, listed with a capital", () => {
    const valses = [
      makeLibraryTrack({ title: "A", genre: "valz" }),
      makeLibraryTrack({ title: "B", genre: "valz" }),
      makeLibraryTrack({ title: "C", genre: "Valz" }),
      makeLibraryTrack({ title: "D", genre: "VALZ" }),
      makeLibraryTrack({ title: "E", genre: "Tango" }),
      makeLibraryTrack({ title: "F", genre: "tango" }),
    ];
    expect(choices(valses, NO_FILTER, "genre")).toEqual([
      { value: "Tango", count: 2 },
      { value: "Valz", count: 4 },
    ]);
    const picked = applyFilter(valses, { ...NO_FILTER, genre: ["Valz"] });
    expect(picked.map((track) => track.title)).toEqual(["A", "B", "C", "D"]);
    // All lower case: the most used spelling.
    const lower = [
      makeLibraryTrack({ genre: "milonga" }),
      makeLibraryTrack({ genre: "milonga" }),
      makeLibraryTrack({ genre: "MILONGA" }),
    ];
    expect(choices(lower, NO_FILTER, "genre")[0].value).toBe("milonga");
    // The button names it as its list does.
    expect(spellingOf(valses, "genre", "valz")).toBe("Valz");
    expect(spellingOf(valses, "genre", "Polka")).toBe("Polka");
    // Orchestras keep their spelling as it is.
    const orchestras = [
      makeLibraryTrack({ orchestra: "Di Sarli" }),
      makeLibraryTrack({ orchestra: "di sarli" }),
    ];
    expect(choices(orchestras, NO_FILTER, "orchestra")).toHaveLength(2);
  });

  it("takes a name composed either way as one", () => {
    const composed = "Alberto Morán";
    const decomposed = "Alberto Morán";
    const both = [makeLibraryTrack({ singer: composed }), makeLibraryTrack({ singer: decomposed })];
    expect(choices(both, NO_FILTER, "singer")).toEqual([{ value: composed, count: 2 }]);
  });

  it("narrows a list by any part of a word, case and accents ignored", () => {
    const singers = choices(TRACKS, NO_FILTER, "singer");
    expect(narrow(singers, "moran").map((c) => c.value)).toEqual(["Alberto Morán"]);
    expect(narrow(singers, "ODES").map((c) => c.value)).toEqual(["Alberto Podestá"]);
    expect(narrow(singers, "  ")).toHaveLength(4);
    expect(fold("Ñandú Pérez")).toBe("nandu perez");
  });
});

describe("sameFilter", () => {
  it("compares every list, in order, and the years", () => {
    const filter = { orchestra: ["A"], singer: [], genre: ["Tango"], years: "1942" };
    expect(sameFilter(filter, { ...filter, orchestra: ["A"] })).toBe(true);
    expect(sameFilter(filter, { ...filter, orchestra: ["A", "B"] })).toBe(false);
    expect(sameFilter(filter, { ...filter, genre: ["Vals"] })).toBe(false);
    expect(sameFilter(filter, { ...filter, years: "1943" })).toBe(false);
  });
});
