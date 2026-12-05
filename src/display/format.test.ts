import { describe, expect, it } from "vitest";
import { details, oneLine } from "./format";

const full = {
  orchestra: "Carlos Di Sarli",
  singer: "Roberto Rufino",
  years: "1940 – 1941",
  genre: "Tango",
  style: "Traditional",
};

describe("tanda headers", () => {
  it("show every field the tanda has", () => {
    expect(details(full)).toBe("1940 – 1941 · Traditional · Tango");
    expect(oneLine(full)).toBe(
      "Carlos Di Sarli · Roberto Rufino · 1940 – 1941 · Traditional · Tango",
    );
  });

  it("leave out the ones it doesn't", () => {
    const sparse = { ...full, singer: null, years: null, genre: null };
    expect(details(sparse)).toBe("Traditional");
    expect(oneLine(sparse)).toBe("Carlos Di Sarli · Traditional");
    expect(oneLine({ orchestra: null, singer: null, years: null, genre: null, style: null })).toBe(
      "",
    );
  });
});
