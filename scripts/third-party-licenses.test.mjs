import { readFileSync } from "node:fs";
import { beforeAll, describe, expect, it } from "vitest";
import {
  BUNDLED,
  THIRD_PARTY_PATH,
  byNameAndVersion,
  electedFiles,
  fillStandard,
  gplCompatible,
  isLicenseFile,
  normalize,
  projectThirdParty,
  standardChoice,
  thirdPartyText,
  treeCrates,
  webUrl,
} from "./third-party-licenses.mjs";

describe("the third-party licenses", () => {
  /** Worked out once: `cargo` may first download the crates (on a fresh machine). */
  let project;
  beforeAll(() => {
    project = projectThirdParty();
  }, 300_000);

  it("are up to date in licenses/third-party.txt (else: npm run third-party-licenses)", () => {
    const upToDate = readFileSync(THIRD_PARTY_PATH, "utf8") === project.text;
    expect(upToDate, "licenses/third-party.txt is out of date: npm run third-party-licenses").toBe(
      true,
    );
  });

  it("are all compatible with the GPL-3.0", () => {
    expect(project.libraries.length).toBeGreaterThan(100);
    const incompatible = project.libraries
      .filter((l) => !gplCompatible(l.license))
      .map((l) => `${l.name} ${l.license}`);
    expect(incompatible).toEqual([]);
  });

  it("include what crates bring that isn't a crate, while those crates are in the app", () => {
    for (const bundled of BUNDLED) {
      expect(project.libraries.map((l) => l.name)).toContain(bundled.name);
    }
  });

  it("say where symphonia's source is (MPL-2.0 asks for it), and include Rust's standard library", () => {
    expect(project.text).toMatch(
      /^ {2}symphonia (\S+) \(MPL-2\.0; .*\) https:\/\/crates\.io\/crates\/symphonia\/\1$/m,
    );
    expect(project.text).toContain("Mozilla Public License Version 2.0");
    expect(project.text).toMatch(/^ {2}Rust standard library \S+ \(MIT OR Apache-2\.0\)/m);
    expect(project.text).toMatch(/^ {2}react \S+ \(MIT\) https:\/\//m);
  });

  it("keep a library's other notices when it's used under one of its licenses", () => {
    // crossbeam-channel's LICENSE-THIRD-PARTY; siphasher's COPYING (its copyright lines).
    expect(project.text).toContain("matching.go");
    expect(project.text).toContain("Frank Denis");
  });
});

describe("telling what ships", () => {
  it("reads the crates cargo tree lists, without the root or repeats", () => {
    const output =
      "dj-milongon v0.0.0 (/x/src-tauri)\nlofty v0.26.0\nserde v1.0.1\nlofty v0.26.0 (*)\n\n";
    expect([...treeCrates(output)]).toEqual(["lofty 0.26.0", "serde 1.0.1"]);
  });

  it("recognizes license, notice and copyright files", () => {
    for (const name of [
      "LICENSE",
      "LICENSE-MIT",
      "license-apache-2.0",
      "COPYING",
      "COPYRIGHT",
      "UNLICENSE",
      "NOTICE",
      "LICENCE",
    ]) {
      expect(isLicenseFile(name)).toBe(true);
    }
    for (const name of ["LICENSE.spdx", "README.md", "Cargo.toml"]) {
      expect(isLicenseFile(name)).toBe(false);
    }
  });
});

describe("choosing among licenses", () => {
  it("prefers MIT, then Apache, Zlib, BSD, MPL and Boost", () => {
    expect(standardChoice("MIT OR Apache-2.0")).toBe("MIT");
    expect(standardChoice("Apache-2.0/MIT")).toBe("MIT");
    expect(standardChoice("Zlib OR Apache-2.0")).toBe("Apache-2.0");
    expect(standardChoice("MPL-2.0")).toBe("MPL-2.0");
    expect(standardChoice("BSL-1.0")).toBe("BSL-1.0");
  });

  it("chooses nothing when it can't: several at once, an unknown license, none", () => {
    expect(standardChoice("(MIT OR Apache-2.0) AND BSD-3-Clause")).toBeNull();
    expect(standardChoice("ISC")).toBeNull();
    expect(standardChoice(undefined)).toBeNull();
  });

  it("leaves out only the files of the licenses not chosen", () => {
    const files = ["COPYING", "LICENSE-APACHE", "LICENSE-MIT", "LICENSE-THIRD-PARTY", "NOTICE"];
    expect(electedFiles(files, "MIT OR Apache-2.0")).toEqual([
      "COPYING",
      "LICENSE-MIT",
      "LICENSE-THIRD-PARTY",
      "NOTICE",
    ]);
    expect(electedFiles(["COPYING", "LICENSE-MIT", "UNLICENSE"], "Unlicense OR MIT")).toEqual([
      "COPYING",
      "LICENSE-MIT",
    ]);
    expect(electedFiles(["LICENSE-0BSD", "LICENSE-MIT"], "0BSD OR MIT OR Apache-2.0")).toEqual([
      "LICENSE-MIT",
    ]);
    // In a LICENSES/ folder too, by the file's own name.
    expect(electedFiles([".licenses/A-Apache", ".licenses/A-MIT"], "MIT OR Apache-2.0")).toEqual([
      ".licenses/A-MIT",
    ]);
    // One license, or several at once: all of them.
    expect(electedFiles(files, "Apache-2.0")).toEqual(files);
    expect(electedFiles(files, "(MIT OR Apache-2.0) AND BSD-3-Clause")).toEqual(files);
  });
});

describe("GPL compatibility", () => {
  it("accepts compatible licenses, alone, as a choice or all at once", () => {
    expect(gplCompatible("MIT")).toBe(true);
    expect(gplCompatible("(MIT OR Apache-2.0) AND Unicode-3.0")).toBe(true);
    expect(gplCompatible("Apache-2.0 WITH LLVM-exception")).toBe(true);
    expect(gplCompatible("MIT/GPL-2.0-only")).toBe(true);
    expect(gplCompatible("GPL-2.0-only OR MIT")).toBe(true);
  });

  it("refuses an incompatible one that's required, and what it can't read", () => {
    expect(gplCompatible("MIT AND GPL-2.0-only")).toBe(false);
    expect(gplCompatible("GPL-2.0-only")).toBe(false);
    expect(gplCompatible("MIT GPL-2.0-only")).toBe(false);
    expect(gplCompatible("(MIT OR Apache-2.0")).toBe(false);
    expect(gplCompatible("MIT OR")).toBe(false);
    expect(gplCompatible("mit or apache-2.0")).toBe(false);
    expect(gplCompatible("")).toBe(false);
    expect(gplCompatible(undefined)).toBe(false);
  });
});

describe("the text", () => {
  it("fills a standard text's copyright holders", () => {
    expect(fillStandard("Copyright (c) <year> <copyright holders>\n", "Ana")).toBe(
      "Copyright (c) Ana\n",
    );
    expect(fillStandard("Copyright (c) <year> <owner>. ", "Ana")).toBe("Copyright (c) Ana. ");
  });

  it("normalizes line endings, a byte-order mark and trailing blank lines", () => {
    expect(normalize("\uFEFFa\r\nb\rc\n\n  \n")).toBe("a\nb\nc");
  });

  it("makes repository addresses openable", () => {
    expect(webUrl("git+https://github.com/pmndrs/zustand.git")).toBe(
      "https://github.com/pmndrs/zustand",
    );
    expect(webUrl({ url: "git://github.com/a/b.git" })).toBe("https://github.com/a/b");
    expect(webUrl("github:a/b")).toBe("https://github.com/a/b");
    expect(webUrl(undefined)).toBeNull();
  });

  it("sorts by name, then version numerically, the same everywhere", () => {
    const sorted = [
      { name: "windows-link", version: "0.101.0" },
      { name: "Zeta", version: "1.0.0" },
      { name: "windows-link", version: "0.2.1" },
      { name: "windows-link", version: "0.2.1-beta" },
      { name: "windows-link", version: "0.2" },
    ].sort(byNameAndVersion);
    expect(sorted.map((l) => `${l.name} ${l.version}`)).toEqual([
      "Zeta 1.0.0",
      "windows-link 0.2",
      "windows-link 0.2.1",
      "windows-link 0.2.1-beta",
      "windows-link 0.101.0",
    ]);
    expect(byNameAndVersion({ name: "a", version: "1.0" }, { name: "a", version: "1.0" })).toBe(0);
    expect(byNameAndVersion({ name: "a", version: "1.x" }, { name: "a", version: "1.2" })).toBe(1);
  });

  it("lists the libraries, then each text once under those that use it", () => {
    const mit = "MIT License\n\nCopyright (c) A\n";
    const text = thirdPartyText([
      {
        kind: "rust",
        name: "zeta",
        version: "1.0.0",
        license: "MIT",
        url: "https://z",
        texts: [mit],
      },
      {
        kind: "rust",
        name: "alpha",
        version: "2.0.0",
        license: "MIT",
        url: null,
        texts: [mit.replace(/\n\n/, "\n   \n")],
      },
      {
        kind: "rust",
        name: "Loader",
        version: "(in zeta 1.0.0)",
        license: "BSD-3-Clause",
        note: "linked in",
        url: "https://l",
        texts: ["BSD"],
      },
      {
        kind: "js",
        name: "beta",
        version: "3.0.0",
        license: "Zlib",
        standard: "Zlib",
        url: "https://b",
        texts: ["zlib License"],
      },
    ]);
    expect(text).toContain(
      "Rust:\n  Loader (in zeta 1.0.0) (BSD-3-Clause; linked in) https://l\n  alpha 2.0.0 (MIT)\n  zeta 1.0.0 (MIT) https://z\n",
    );
    expect(text).toContain(
      "JavaScript:\n  beta 3.0.0 (Zlib; no license file, so the standard Zlib text) https://b\n",
    );
    // The two MIT texts differ only in spacing: shown once, for both.
    expect(text.match(/MIT License/g)).toHaveLength(1);
    expect(text).toContain(`${"=".repeat(80)}\nalpha 2.0.0, zeta 1.0.0\n${"=".repeat(80)}`);
  });

  it("wraps a long list of users at 80 characters", () => {
    const libraries = Array.from({ length: 12 }, (_, i) => ({
      kind: "rust",
      name: `crate-number-${String(i).padStart(2, "0")}`,
      version: "1.0.0",
      license: "MIT",
      url: null,
      texts: ["same"],
    }));
    const users = thirdPartyText(libraries).split("=".repeat(80))[1].trim().split("\n");
    expect(users.length).toBeGreaterThan(1);
    expect(users.every((line) => line.length <= 81)).toBe(true);
  });
});
