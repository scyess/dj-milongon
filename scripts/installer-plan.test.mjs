import { describe, expect, it } from "vitest";
import {
  installerFolder,
  installerFor,
  installerName,
  isVersion,
  publishAction,
  releaseNotes,
  repoFromUrl,
  uncommitted,
} from "./installer-plan.mjs";

describe("npm run build-installer", () => {
  it("builds the .dmg on an Apple Silicon Mac, the setup .exe on Windows, the .deb on Linux", () => {
    const mac = installerFor("darwin", "arm64");
    expect(mac.bundle).toBe("dmg");
    expect(mac.pattern.test("DJ Milongón_0.3.1_aarch64.dmg")).toBe(true);
    // Built for another processor (an Intel rustup): not this one.
    expect(mac.pattern.test("DJ Milongón_0.3.1_x64.dmg")).toBe(false);
    const windows = installerFor("win32", "x64");
    expect(windows.bundle).toBe("nsis");
    expect(windows.pattern.test("DJ Milongón_0.3.1_x64-setup.exe")).toBe(true);
    expect(windows.pattern.test("DJ Milongón_0.3.1_arm64-setup.exe")).toBe(false);
    expect(windows.pattern.test("DJ Milongón_0.3.1_x64_en-US.msi")).toBe(false);
    const linux = installerFor("linux", "x64");
    expect(linux.bundle).toBe("deb");
    expect(linux.suffix).toBe("linux-x86_64.deb");
    expect(linux.pattern.test("DJ Milongón_0.3.1_amd64.deb")).toBe(true);
    expect(linux.pattern.test("DJ Milongón_0.3.1_arm64.deb")).toBe(false);
  });

  it("refuses an Intel build of Node on a Mac, Arm on Linux, and other systems", () => {
    expect(installerFor("darwin", "x64").error).toContain("Apple Silicon");
    expect(installerFor("linux", "arm64").error).toContain("x86_64");
    expect(installerFor("freebsd", "x64").error).toContain("macOS, Windows or Linux");
  });

  it("names it as on the download page, in a folder per version", () => {
    const mac = installerFor("darwin", "arm64");
    expect(installerName("0.3.1", mac.suffix)).toBe("DJ-Milongon-0.3.1-mac-27-apple-silicon.dmg");
    const windows = installerFor("win32", "x64");
    expect(installerName("0.3.1", windows.suffix)).toBe("DJ-Milongon-0.3.1-windows-11-setup.exe");
    expect(installerFolder("0.3.1")).toBe("installers/0.3.1");
    expect(isVersion("0.3.1")).toBe(true);
    expect(isVersion("0.3")).toBe(false);
    expect(isVersion("../0.3.1")).toBe(false);
  });

  it("counts every uncommitted change that can end up in the app", () => {
    // `git status --porcelain=v1 -z`: NUL-separated, paths as they are.
    const status = [
      " M src/App.tsx",
      "M  package.json",
      "R  src/b c.ts",
      "src/a.ts", // a rename's old path
      "?? src/milonga/Milongón.tsx",
      "?? src-tauri/src/new.rs",
      "?? public/logo.png",
      "?? docs/notes.md",
      "?? .claude/temp/shot.png",
      "?? NOTES.md",
      "",
    ].join("\0");
    expect(uncommitted(status)).toEqual([
      "src/App.tsx",
      "package.json",
      "src/b c.ts",
      "src/milonga/Milongón.tsx",
      "src-tauri/src/new.rs",
      "public/logo.png",
    ]);
    expect(uncommitted("")).toEqual([]);
  });

  it("reads the GitHub repository from origin", () => {
    expect(repoFromUrl("git@github.com:scyess/dj-milongon.git")).toBe("scyess/dj-milongon");
    expect(repoFromUrl("https://github.com/scyess/dj-milongon.git\n")).toBe("scyess/dj-milongon");
    expect(repoFromUrl("https://github.com/scyess/dj-milongon/")).toBe("scyess/dj-milongon");
    expect(repoFromUrl("ssh://git@github.com/scyess/dj-milongon")).toBe("scyess/dj-milongon");
    expect(repoFromUrl("https://notgithub.com/scyess/dj-milongon")).toBeNull();
    expect(repoFromUrl("https://gitlab.com/scyess/dj-milongon")).toBeNull();
  });

  it("never moves a version to another commit", () => {
    expect(publishAction(null, "abc")).toBe("create");
    expect(publishAction("abc", "abc")).toBe("add");
    expect(publishAction("def", "abc")).toBe("refuse");
    expect(releaseNotes("0.3.1", "059ef7b0123")).toContain("version 0.3.1 (commit 059ef7b)");
  });
});
