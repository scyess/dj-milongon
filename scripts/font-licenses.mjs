// `npm run font-licenses`: writes licenses/fonts.txt, the display fonts'
// copyright notices and their license (the SIL Open Font License 1.1, the
// same text for all of them), from the Fontsource packages in node_modules.
// The OFL asks that both go with every copy of the fonts: the app bundles
// them, and its About window shows this file. A test checks it's up to date
// (after adding a font or updating one, run this again).

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
export const FONT_LICENSES = "licenses/fonts.txt";
/** Where it is, wherever this runs from. */
export const FONT_LICENSES_PATH = join(ROOT, FONT_LICENSES);

/** The fonts the app depends on: the `@fontsource/…` packages, by name. */
export function fontPackages(packageJson) {
  return Object.keys(packageJson.dependencies ?? {})
    .filter((name) => name.startsWith("@fontsource/"))
    .sort();
}

/** "Josefin Sans" from "Self-host the Josefin Sans font in a neatly bundled NPM package." */
export function familyName(description, packageName) {
  const match = /^Self-host the (.+?) font\b/.exec(description ?? "");
  return match ? match[1] : packageName.replace(/^@fontsource\//, "");
}

/**
 * The file's text, from each font's name and its LICENSE file (its first
 * line is the font's copyright notice; the rest is the OFL, which must be
 * the same for all, or this refuses).
 */
export function fontLicensesText(fonts) {
  if (fonts.length === 0) throw new Error("No @fontsource fonts in package.json.");
  let license = null;
  const notices = fonts.map(({ family, text }) => {
    const [notice, ...rest] = text.replace(/\r\n/g, "\n").split("\n");
    const body = rest.join("\n").trim();
    if (!/SIL Open Font License, Version 1\.1/.test(body)) {
      throw new Error(`${family}'s license isn't the SIL Open Font License 1.1.`);
    }
    if (license !== null && body !== license) {
      throw new Error(`${family}'s license text differs from the other fonts'.`);
    }
    license = body;
    return `${family}: ${notice.trim()}`;
  });
  return [
    "The fonts DJ Milongón's display can use are bundled with the app (from",
    "Fontsource, https://fontsource.org). Their copyright notices:",
    "",
    ...notices,
    "",
    license,
    "",
  ].join("\n");
}

/** The file's text, read from this project's packages. */
export function projectFontLicenses(root = ROOT) {
  const packageJson = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  const fonts = fontPackages(packageJson).map((name) => {
    const dir = join(root, "node_modules", name);
    const meta = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    return {
      family: familyName(meta.description, name),
      text: readFileSync(join(dir, "LICENSE"), "utf8"),
    };
  });
  return fontLicensesText(fonts);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(FONT_LICENSES_PATH, projectFontLicenses());
  console.log(`✓ ${FONT_LICENSES}`);
}
