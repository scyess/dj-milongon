import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  FONT_LICENSES_PATH,
  familyName,
  fontLicensesText,
  fontPackages,
  projectFontLicenses,
} from "./font-licenses.mjs";

const OFL =
  "\nThis Font Software is licensed under the SIL Open Font License, Version 1.1.\nTerms…\n";

describe("the fonts' licenses", () => {
  it("are up to date in licenses/fonts.txt (else: npm run font-licenses)", () => {
    expect(readFileSync(FONT_LICENSES_PATH, "utf8")).toBe(projectFontLicenses());
  });

  it("list every bundled font, each with its notice, then the license once", () => {
    const text = readFileSync(FONT_LICENSES_PATH, "utf8");
    for (const family of ["Lobster", "Great Vibes", "Playfair Display", "Cinzel"]) {
      expect(text).toMatch(new RegExp(`^${family}: Copyright `, "m"));
    }
    expect(text.match(/^SIL OPEN FONT LICENSE Version 1.1/gm)).toHaveLength(1);
  });

  it("take the fonts from package.json's dependencies", () => {
    expect(
      fontPackages({
        dependencies: { react: "1", "@fontsource/lobster": "5", "@fontsource/cinzel": "5" },
        devDependencies: { "@fontsource/inter": "5" },
      }),
    ).toEqual(["@fontsource/cinzel", "@fontsource/lobster"]);
    expect(fontPackages({})).toEqual([]);
  });

  it("name each font from its package's description, else its package", () => {
    expect(
      familyName(
        "Self-host the Great Vibes font in a neatly bundled NPM package.",
        "@fontsource/great-vibes",
      ),
    ).toBe("Great Vibes");
    expect(familyName(undefined, "@fontsource/great-vibes")).toBe("great-vibes");
  });

  it("join the notices, with Windows line endings too", () => {
    const text = fontLicensesText([
      { family: "A", text: `Copyright 2020 A\r\n${OFL.replace(/\n/g, "\r\n")}` },
      { family: "B", text: `Copyright 2021 B\n${OFL}` },
    ]);
    expect(text).toContain("A: Copyright 2020 A\nB: Copyright 2021 B\n\nThis Font Software");
    expect(text.endsWith("Terms…\n")).toBe(true);
  });

  it("refuse a font under another license, a differing text, or no fonts", () => {
    expect(() => fontLicensesText([{ family: "A", text: "Copyright A\nMIT License" }])).toThrow(
      "A's license isn't the SIL Open Font License 1.1.",
    );
    expect(() =>
      fontLicensesText([
        { family: "A", text: `Copyright A\n${OFL}` },
        { family: "B", text: `Copyright B\n${OFL}More.` },
      ]),
    ).toThrow("B's license text differs");
    expect(() => fontLicensesText([])).toThrow("No @fontsource fonts");
  });
});
