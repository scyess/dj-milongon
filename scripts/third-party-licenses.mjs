// `npm run third-party-licenses`: writes licenses/third-party.txt, the
// notices and licenses of the open-source libraries compiled into the app:
// Rust's standard library, the Rust crates (for both systems the installers
// are built for: what `cargo tree` says is built, without the compile-time
// crates), what those crates bring that isn't a crate (Microsoft's WebView2
// loader, on Windows), and the JavaScript packages the page ships. (The
// fonts are in licenses/fonts.txt.) MIT, BSD and Apache ask that their
// notices go with every copy, the app included; MPL-2.0 asks to say where
// its source is. The About window shows this file, and a test checks it's
// up to date: after adding or updating a dependency, run this again.
//
// Each library's own license and notice files are used (COPYRIGHT files and
// LICENSES/ folders too). A library offered under a choice of licenses
// ("MIT OR Apache-2.0") is used under one (MIT first), so the other
// choices' files are left out, never its other notices. For the few whose
// package has no license file, the license's standard text (from SPDX, in
// scripts/license-texts/) stands in, naming its authors where the text has
// a place for them (the Boost license's has none).

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const TEXTS = join(ROOT, "scripts", "license-texts");
export const THIRD_PARTY = "licenses/third-party.txt";
/** Where it is, wherever this runs from. */
export const THIRD_PARTY_PATH = join(ROOT, THIRD_PARTY);
/**
 * The systems the installers are built for (the Mac's, Windows', Linux's
 * packages): the crates differ a little.
 */
export const TARGETS = [
  "aarch64-apple-darwin",
  "x86_64-pc-windows-msvc",
  "x86_64-unknown-linux-gnu",
];

/**
 * The licenses a choice can fall on, in the order preferred (each has a
 * standard text in scripts/license-texts/), and how their files are named.
 */
const CHOSEN = [
  { id: "MIT", file: /mit/i },
  { id: "Apache-2.0", file: /apache/i },
  { id: "Zlib", file: /zlib/i },
  { id: "BSD-3-Clause", file: /bsd/i },
  { id: "MPL-2.0", file: /mpl/i },
  // The Boost license: clipboard-win's (the Windows clipboard, under Tauri's
  // clipboard plugin), whose crate has no license file.
  { id: "BSL-1.0", file: /bsl|boost/i },
];
/** How the files of other licenses offered in a choice are named, to leave them out. */
const OTHER_FILES = { Unlicense: /^unlicense/i, "0BSD": /0bsd/i };

/**
 * What a library brings that isn't a crate, with its notices: listed when
 * that crate is in the app. (A test checks each one's crate still is.)
 */
export const BUNDLED = [
  {
    crate: "webview2-com-sys",
    name: "Microsoft WebView2 loader",
    license: "BSD-3-Clause",
    url: "https://aka.ms/webview2",
    note: "WebView2LoaderStatic.lib, linked into the Windows app",
    files: ["WebView2-LICENSE.txt", "WebView2-NOTICE.txt"],
  },
];

/** The licenses an SPDX expression offers: `{ choices, all }` (all: "AND", every one needed). */
export function licenseChoices(expression) {
  const all = /\bAND\b/.test(expression ?? "");
  const choices = (expression ?? "")
    .replace(/[()]/g, " ")
    .split(/\s+(?:OR|AND)\s+|\//)
    .map((choice) => choice.trim())
    .filter(Boolean);
  return { choices, all };
}

/**
 * Which license to use from an expression ("MIT OR Apache-2.0"): any one
 * of its choices will do, so the first in `CHOSEN`'s order; null if none
 * fits, or the expression needs several at once ("AND").
 */
export function standardChoice(expression) {
  const { choices, all } = licenseChoices(expression);
  if (all) return null;
  return CHOSEN.find(({ id }) => choices.includes(id))?.id ?? null;
}

/**
 * The files that apply: for a choice of licenses, all but those of the
 * choices not taken (by their names); otherwise all of them.
 */
export function electedFiles(files, expression) {
  const { choices } = licenseChoices(expression);
  const id = choices.length > 1 ? standardChoice(expression) : null;
  if (!id) return files;
  const taken = CHOSEN.find((c) => c.id === id).file;
  const others = choices
    .filter((choice) => choice !== id)
    .map((choice) => CHOSEN.find((c) => c.id === choice)?.file ?? OTHER_FILES[choice])
    .filter(Boolean);
  const base = (file) => file.replace(/^.*\//, "");
  return files.filter(
    (file) => taken.test(base(file)) || !others.some((re) => re.test(base(file))),
  );
}

/** Licenses compatible with the GPL-3.0 (to include in the app, alone or as one of a choice). */
export const GPL_COMPATIBLE = new Set([
  "MIT",
  "MIT-0",
  "Apache-2.0",
  "Apache-2.0 WITH LLVM-exception",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "ISC",
  "0BSD",
  "Zlib",
  "Unlicense",
  "CC0-1.0",
  "BSL-1.0",
  "Unicode-3.0",
  "MPL-2.0",
]);

/**
 * Whether an SPDX expression can be met with GPL-compatible licenses only:
 * "A OR B" needs either, "A AND B" both (AND binds tighter); parentheses
 * group. Anything it can't read counts as incompatible.
 */
export function gplCompatible(expression) {
  const tokens =
    (expression ?? "")
      .replace(/\//g, " OR ")
      .match(/\(|\)|\bAND\b|\bOR\b|[^\s()]+(?: WITH [^\s()]+)?/g) ?? [];
  let at = 0;
  const one = () => {
    if (tokens[at] === "(") {
      at++;
      const ok = any();
      if (tokens[at] !== ")") return false;
      at++;
      return ok;
    }
    const token = tokens[at++];
    return token !== "AND" && token !== "OR" && GPL_COMPATIBLE.has(token);
  };
  const all = () => {
    let ok = one();
    while (tokens[at] === "AND") {
      at++;
      ok = one() && ok;
    }
    return ok;
  };
  const any = () => {
    let ok = all();
    while (tokens[at] === "OR") {
      at++;
      ok = all() || ok;
    }
    return ok;
  };
  return tokens.length > 0 && any() && at === tokens.length;
}

/** Whether a file in a package is a license, notice or copyright file (not `LICENSE.spdx`, a tag). */
export function isLicenseFile(name) {
  return /^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(name) && !/\.spdx$/i.test(name);
}

/** The crates `cargo tree` lists: "name v1.2.3" lines, without the root (a path) or repeats. */
export function treeCrates(output) {
  const crates = new Set();
  for (const line of output.split("\n")) {
    const match = /^(\S+) v(\S+)( \(\*\))?$/.exec(line.trim());
    if (match) crates.add(`${match[1]} ${match[2]}`);
  }
  return crates;
}

/** A standard text with its placeholder copyright holders filled in. */
export function fillStandard(text, holders) {
  return text.replace(/<year> <(copyright holders|owner)>/g, holders);
}

/** A license text as written: LF line endings, no byte-order mark, no trailing blank lines. */
export function normalize(text) {
  return text
    .replace(/^\uFEFF/, "")
    .replace(/\r\n?/g, "\n")
    .replace(/\s+$/, "");
}

/** A repository URL a person can open: "git+https://x.git" → "https://x". */
export function webUrl(repository) {
  const url = typeof repository === "string" ? repository : repository?.url;
  if (!url) return null;
  return url
    .replace(/^git\+/, "")
    .replace(/^git:\/\//, "https://")
    .replace(/^github:/, "https://github.com/")
    .replace(/\.git$/, "");
}

/** Sorts by name (by code point, the same everywhere), then version (numerically). */
export function byNameAndVersion(a, b) {
  if (a.name !== b.name) return a.name < b.name ? -1 : 1;
  const parts = (version) =>
    version.split(/[.+-]/).map((part) => (/^\d+$/.test(part) ? Number(part) : part));
  const [x, y] = [parts(a.version), parts(b.version)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    if (x[i] === y[i]) continue;
    if (x[i] === undefined) return -1;
    if (y[i] === undefined) return 1;
    if (typeof x[i] === typeof y[i]) return x[i] < y[i] ? -1 : 1;
    return typeof x[i] === "number" ? -1 : 1;
  }
  return 0;
}

const RULE = "=".repeat(80);

/** A library's line in the list. */
function listLine({ name, version, license, standard, note, url }) {
  const notes = [license ?? "see below"];
  if (note) notes.push(note);
  if (standard) notes.push(`no license file, so the standard ${standard} text`);
  return `  ${name} ${version} (${notes.join("; ")})${url ? ` ${url}` : ""}`;
}

/**
 * The file's text, from each library: `{ kind, name, version, license, url,
 * texts, standard?, note? }` (kind "rust" or "js"; texts: its license
 * texts; standard: the standard text's license, if it had no license file).
 * Libraries sharing a text are listed together above it.
 */
export function thirdPartyText(libraries) {
  const sorted = [...libraries].sort(byNameAndVersion);
  // Texts differing only in spacing (often the case) are shown once.
  const groups = new Map();
  for (const library of sorted) {
    for (const text of library.texts) {
      const key = normalize(text).replace(/\s+/g, " ");
      if (!groups.has(key)) groups.set(key, { text: normalize(text), users: [] });
      groups.get(key).users.push(`${library.name} ${library.version}`);
    }
  }
  return [
    "DJ Milongón includes these open-source libraries, compiled into the app.",
    "Their licenses and notices follow the list, each under the libraries",
    "that use it. (The display's fonts are in fonts.txt.) The source code of",
    "each library is at the address listed; the Rust crates' also on",
    "https://crates.io.",
    "",
    "Rust:",
    ...sorted.filter((l) => l.kind === "rust").map(listLine),
    "",
    "JavaScript:",
    ...sorted.filter((l) => l.kind === "js").map(listLine),
    "",
    ...[...groups.values()].map(({ text, users }) =>
      [RULE, wrap(users), RULE, "", text, ""].join("\n"),
    ),
  ].join("\n");
}

/** "a 1, b 2, …" in lines of at most 80 characters. */
function wrap(names) {
  const lines = [];
  let current = "";
  for (const name of names) {
    const next = current ? `${current}, ${name}` : name;
    if (next.length > 80 && current) {
      lines.push(`${current},`);
      current = name;
    } else {
      current = next;
    }
  }
  lines.push(current);
  return lines.join("\n");
}

/** A package's license files: at its top, and in a top-level LICENSES/ (or .licenses/) folder. */
function licenseFiles(dir) {
  const files = [];
  for (const entry of readdirSync(dir).sort()) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      if (/^\.?licen[cs]es?$/i.test(entry)) {
        for (const file of readdirSync(path).sort()) {
          if (statSync(join(path, file)).isFile()) files.push(`${entry}/${file}`);
        }
      }
    } else if (isLicenseFile(entry)) {
      files.push(entry);
    }
  }
  return files;
}

/**
 * A library's license texts: its license files (the chosen one's, for a
 * choice), or else the standard text its license names (`standard`).
 */
function licenseTexts(dir, name, license, authors) {
  const files = licenseFiles(dir);
  if (files.length > 0) {
    const texts = electedFiles(files, license).map((file) => readFileSync(join(dir, file), "utf8"));
    return { texts, standard: null };
  }
  const id = standardChoice(license);
  if (!id) throw new Error(`${name} has no license file, and no standard text fits "${license}".`);
  const holders = authors.length > 0 ? authors.join(", ") : `the ${name} authors`;
  const text = fillStandard(readFileSync(join(TEXTS, `${id}.txt`), "utf8"), holders);
  return { texts: [text], standard: id };
}

/** Cargo's output, or an error saying it's needed if it isn't on the PATH. */
function cargo(args) {
  try {
    return execFileSync("cargo", args, { encoding: "utf8", maxBuffer: 1 << 28 });
  } catch (err) {
    if (err.code === "ENOENT") {
      throw new Error(
        "cargo isn't on the PATH: it lists the Rust crates (see the README's setup).",
        { cause: err },
      );
    }
    throw err;
  }
}

/** The Rust version rust-toolchain.toml pins: the standard library's. */
export function pinnedRust(root = ROOT) {
  const toml = readFileSync(join(root, "rust-toolchain.toml"), "utf8");
  const match = /^channel\s*=\s*"([^"]+)"/m.exec(toml);
  if (!match) throw new Error("rust-toolchain.toml names no channel.");
  return match[1];
}

/** Rust's standard library, the crates in either system's app, and what they bring. */
export function rustLibraries(root = ROOT) {
  const manifest = join(root, "src-tauri", "Cargo.toml");
  const shipped = new Set();
  for (const target of TARGETS) {
    // Normal dependencies built for that system, without the compile-time
    // ones (procedural macros, and what only they use).
    const args = ["tree", "--locked", "--manifest-path", manifest, "--target", target];
    args.push("-e", "normal", "-e", "no-proc-macro", "--prefix", "none", "-f", "{p}");
    for (const crate of treeCrates(cargo(args))) shipped.add(crate);
  }
  const metadata = JSON.parse(
    cargo(["metadata", "--format-version", "1", "--locked", "--manifest-path", manifest]),
  );
  const crates = metadata.packages.filter((p) => shipped.has(`${p.name} ${p.version}`));
  if (crates.length !== shipped.size) {
    throw new Error("cargo metadata is missing crates that cargo tree lists.");
  }
  const libraries = crates.map((crate) => ({
    kind: "rust",
    name: crate.name,
    version: crate.version,
    license: crate.license,
    // The exact version's source, which MPL-2.0 asks for; else the repository.
    url:
      crate.license === "MPL-2.0"
        ? `https://crates.io/crates/${crate.name}/${crate.version}`
        : (webUrl(crate.repository) ?? `https://crates.io/crates/${crate.name}`),
    ...licenseTexts(
      dirname(crate.manifest_path),
      crate.name,
      crate.license,
      (crate.authors ?? []).map((author) => author.replace(/\s*<[^>]*>/, "")),
    ),
  }));
  for (const bundled of BUNDLED) {
    const crate = crates.find((c) => c.name === bundled.crate);
    if (!crate) continue;
    libraries.push({
      kind: "rust",
      name: bundled.name,
      version: `(in ${crate.name} ${crate.version})`,
      license: bundled.license,
      note: bundled.note,
      url: bundled.url,
      texts: bundled.files.map((file) => readFileSync(join(TEXTS, "bundled", file), "utf8")),
    });
  }
  libraries.push({
    kind: "rust",
    name: "Rust standard library",
    version: pinnedRust(root),
    license: "MIT OR Apache-2.0",
    url: "https://github.com/rust-lang/rust",
    texts: [readFileSync(join(TEXTS, "bundled", "Rust-LICENSE-MIT.txt"), "utf8")],
  });
  return libraries;
}

/** The JavaScript packages the page ships (production ones, fonts aside). */
export function jsLibraries(root = ROOT) {
  const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
  return (
    Object.entries(lock.packages)
      .filter(([path, entry]) => path && !entry.dev && !entry.devOptional)
      .filter(([path]) => !path.includes("node_modules/@fontsource/"))
      // Optional ones are installed on some systems only: listing them would
      // make the file differ between systems. (The app has none for now.)
      .filter(([, entry]) => !entry.optional)
      .map(([path, entry]) => {
        const dir = join(root, path);
        if (!existsSync(dir)) throw new Error(`${path} isn't installed: run \`npm ci\` first.`);
        const meta = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
        const name = path.replace(/^.*node_modules\//, "");
        const license = entry.license ?? meta.license;
        const author = typeof meta.author === "string" ? meta.author : meta.author?.name;
        return {
          kind: "js",
          name,
          version: entry.version,
          license,
          url: webUrl(meta.repository) ?? `https://www.npmjs.com/package/${name}`,
          ...licenseTexts(dir, name, license, author ? [author] : []),
        };
      })
  );
}

/** Every library, and the file's text, from this project's dependencies. */
export function projectThirdParty(root = ROOT) {
  const libraries = [...rustLibraries(root), ...jsLibraries(root)];
  return { libraries, text: thirdPartyText(libraries) };
}

if (import.meta.main) {
  writeFileSync(THIRD_PARTY_PATH, projectThirdParty().text);
  console.log(`✓ ${THIRD_PARTY}`);
}
