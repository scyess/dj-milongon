import { describe, expect, it } from "vitest";
import {
  countOverrides,
  overriddenFields,
  textOverride,
  titleOverride,
  yearOverride,
} from "./overrides";

describe("textOverride", () => {
  it("is none when the typed value matches the file's", () => {
    expect(textOverride("Alberto Morán", "Alberto Morán")).toBeNull();
    expect(textOverride("  Alberto Morán ", "Alberto Morán")).toBeNull();
    expect(textOverride("", null)).toBeNull();
  });

  it("overrides with a different value, or with nothing to hide the file's", () => {
    expect(textOverride("Roberto Chanel", "Alberto Morán")).toBe("Roberto Chanel");
    expect(textOverride("Roberto Chanel", null)).toBe("Roberto Chanel");
    expect(textOverride("  ", "Alberto Morán")).toBe("");
  });
});

describe("titleOverride", () => {
  it("never hides the title", () => {
    expect(titleOverride("", "Recuerdo")).toBeNull();
    expect(titleOverride("Recuerdo", "Recuerdo")).toBeNull();
    expect(titleOverride("La yumba", "Recuerdo")).toBe("La yumba");
  });
});

describe("yearOverride", () => {
  it("accepts plausible four-digit years that differ from the file's", () => {
    expect(yearOverride("1946", 1944)).toBe(1946);
    expect(yearOverride("1944", 1944)).toBeNull();
  });

  it("hides the file's year when emptied", () => {
    expect(yearOverride("", 1944)).toBe("");
    expect(yearOverride("  ", 1944)).toBe("");
    expect(yearOverride("", null), "nothing to hide").toBeNull();
  });

  it("rejects anything else", () => {
    expect(yearOverride("46", null)).toBe("invalid");
    expect(yearOverride("19x6", null)).toBe("invalid");
    expect(yearOverride("1200", null)).toBe("invalid");
  });
});

describe("countOverrides", () => {
  it("counts set fields, including blanks", () => {
    expect(countOverrides({})).toBe(0);
    expect(countOverrides({ singer: "", year: 1946, title: null })).toBe(2);
  });
});

describe("overriddenFields", () => {
  it("names the fields changed in the milonga, in the panel's order", () => {
    expect(overriddenFields({})).toEqual([]);
    expect(overriddenFields({ genre: "Vals", title: "", year: null, orchestra: "Canaro" })).toEqual(
      ["Title", "Orchestra", "Genre"],
    );
  });
});
