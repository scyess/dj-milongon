import { describe, expect, it } from "vitest";
import appCss from "../App.css?raw";
import { contrast, TEXT_CONTRAST } from "./legibleColor";
import { genreLooks, THEME_BACKGROUNDS } from "./genreColors";

/** A theme's value of a CSS variable in App.css: the light one first, then the dark ones. */
function values(name: string): string[] {
  return [...appCss.matchAll(new RegExp(`${name}:\\s*(#[0-9a-f]{6})`, "gi"))].map((m) =>
    m[1].toLowerCase(),
  );
}

describe("the library's genre colors", () => {
  it("know the themes' backgrounds as App.css has them", () => {
    const [pane, row] = [values("--pane-bg"), values("--row-alt")];
    expect([pane[0], row[0]]).toEqual(THEME_BACKGROUNDS.light);
    // The dark theme's, twice: by the system's setting, and chosen.
    expect(pane.slice(1)).toEqual([THEME_BACKGROUNDS.dark[0], THEME_BACKGROUNDS.dark[0]]);
    expect(row.slice(1)).toEqual([THEME_BACKGROUNDS.dark[1], THEME_BACKGROUNDS.dark[1]]);
  });

  it("give a track its genre's color, case and spaces aside, legible in each theme", () => {
    const lookOf = genreLooks([
      { genre: "Vals", color: "#ffd700" },
      { genre: "Cortina", color: "#000080" },
    ]);
    const vals = lookOf(" VALS ") as Record<string, string>;
    for (const [theme, color] of [
      ["light", vals["--genre-light"]],
      ["dark", vals["--genre-dark"]],
    ] as const) {
      for (const bg of THEME_BACKGROUNDS[theme]) {
        expect(contrast(color, bg)).toBeGreaterThanOrEqual(TEXT_CONTRAST);
      }
    }
    // Gold on the dark theme is legible as it is; navy is, on the light one.
    expect(vals["--genre-dark"]).toBe("#ffd700");
    expect((lookOf("Cortina") as Record<string, string>)["--genre-light"]).toBe("#000080");
    expect(lookOf("Tango")).toBeUndefined();
    expect(lookOf(null)).toBeUndefined();
  });
});
