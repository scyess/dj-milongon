import { spawnSync } from "child_process";
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "fs";
import { tmpdir } from "os";
import { join } from "path";
import { afterEach, describe, expect, it } from "vitest";
import { bump, checkVersions, readKeyword } from "./commit-version.mjs";

describe("the version line", () => {
  it("is a line by itself, anywhere", () => {
    expect(readKeyword("Tanda fields are plain\n\nVersion: minor\n")).toEqual({ keyword: "minor" });
    expect(readKeyword("Version: patch")).toEqual({ keyword: "patch" });
    expect(readKeyword("Title\n\nVersion: major\n\nMore text\n")).toEqual({ keyword: "major" });
    expect(readKeyword("Title\r\n\r\nVersion: major\r\n")).toEqual({ keyword: "major" });
  });

  it("ignores what Git drops: the diff under the scissors, trailing spaces", () => {
    const verbose =
      "Title\n\nVersion: minor  \n# ------------------------ >8 ------------------------\n diff\n Version: something\n";
    expect(readKeyword(verbose)).toEqual({ keyword: "minor" });
  });

  it("ignores Git's comment lines", () => {
    const fromEditor =
      "Title\n\nVersion: minor\n# Please enter the commit message\n# Version: patch\n";
    expect(readKeyword(fromEditor)).toEqual({ keyword: "minor" });
  });

  it("may say major, minor or patch elsewhere in the text", () => {
    expect(readKeyword("A major rewrite; minor fixes.\n\nVersion: patch").keyword).toBe("patch");
  });

  it("refuses a message without one", () => {
    expect(readKeyword("Tanda fields are plain").error).toContain("It has none");
  });

  it("refuses more than one", () => {
    const two = "Version: minor\n\nText\n\nVersion: patch\n";
    expect(readKeyword(two).error).toContain("2 version lines");
  });

  it("refuses a misspelled one, or one with more on its line", () => {
    for (const line of [
      "Version: medium",
      "version: minor",
      "Version: minor fix",
      "Version:minor",
    ]) {
      expect(readKeyword(`${line}\n\nText`).error, line).toContain("isn't one of");
    }
  });
});

describe("bumping", () => {
  it("raises one number and resets the smaller ones", () => {
    expect(bump("0.4.2", "patch")).toBe("0.4.3");
    expect(bump("0.4.2", "minor")).toBe("0.5.0");
    expect(bump("0.4.2", "major")).toBe("1.0.0");
    expect(bump("1.3.63", "patch")).toBe("1.3.64");
    expect(bump("1.3", "patch")).toBeNull();
  });

  it("checks the commit set the version its line says", () => {
    expect(checkVersions("0.1.0", "minor", "0.2.0", "0.2.0")).toBeNull();
    expect(checkVersions("0.1.0", "minor", "0.1.0", "0.1.0")).toContain(
      "makes 0.2.0, but package.json says 0.1.0",
    );
    expect(checkVersions("0.1.0", "minor", "0.2.0", "0.1.0")).toContain(
      "package-lock.json says 0.1.0",
    );
    expect(checkVersions("next", "minor", "0.2.0", "0.2.0")).toContain("isn't x.y.z");
  });
});

/** Every throwaway repository, removed after each test. */
const made = [];
afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/**
 * Git's environment for a throwaway repository: none of the user's settings,
 * and no GIT_* variables (were the tests run from a Git hook, `GIT_DIR`
 * would point at the real repository).
 */
function isolated(dir) {
  const env = {};
  for (const [key, value] of Object.entries(process.env)) {
    if (!key.startsWith("GIT_")) env[key] = value;
  }
  const emptyConfig = join(dir, ".gitconfig-empty");
  writeFileSync(emptyConfig, "");
  return {
    ...env,
    GIT_CONFIG_GLOBAL: emptyConfig,
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_AUTHOR_NAME: "Test",
    GIT_AUTHOR_EMAIL: "test@example.com",
    GIT_COMMITTER_NAME: "Test",
    GIT_COMMITTER_EMAIL: "test@example.com",
  };
}

/**
 * A throwaway Git repository using the project's hooks and script, with a
 * first commit at 0.1.0 (which includes them, so a worktree has them too).
 */
function repository() {
  const base = mkdtempSync(join(tmpdir(), "commit-version-"));
  made.push(base);
  const dir = join(base, "repo");
  mkdirSync(join(dir, "scripts"), { recursive: true });
  mkdirSync(join(dir, ".githooks"));
  copyFileSync("scripts/commit-version.mjs", join(dir, "scripts/commit-version.mjs"));
  for (const hook of ["commit-msg", "prepare-commit-msg"]) {
    copyFileSync(`.githooks/${hook}`, join(dir, ".githooks", hook));
    chmodSync(join(dir, ".githooks", hook), 0o755);
  }
  const env = isolated(base);
  const at = (cwd) => {
    const run = (command, args, input) =>
      spawnSync(command, args, { cwd, env, encoding: "utf8", input });
    return {
      dir: cwd,
      git: (...args) => run("git", args),
      bump: (...args) => run("node", ["scripts/commit-version.mjs", "bump", ...args]),
      ci: (range) => run("node", ["scripts/commit-version.mjs", "ci", range]),
      commit: (message, ...extra) => run("git", ["commit", "-q", "-F", "-", ...extra], message),
      write: (version) => {
        const pkg = { name: "t", version };
        writeFileSync(join(cwd, "package.json"), `${JSON.stringify(pkg, null, 2)}\n`);
        const lock = { name: "t", version, lockfileVersion: 3, packages: { "": pkg } };
        writeFileSync(join(cwd, "package-lock.json"), `${JSON.stringify(lock, null, 2)}\n`);
      },
      version: () => JSON.parse(readFileSync(join(cwd, "package.json"), "utf8")).version,
    };
  };
  const repo = at(dir);
  repo.git("init", "-q", "-b", "main");
  repo.write("0.1.0");
  repo.git("add", ".");
  // Dated long ago: a test's commits are never in the same second as it,
  // which the hook would rightly take for a possible amend.
  spawnSync("git", ["commit", "-q", "-m", "First"], {
    cwd: dir,
    env: {
      ...env,
      GIT_AUTHOR_DATE: "2020-01-01T00:00:00Z",
      GIT_COMMITTER_DATE: "2020-01-01T00:00:00Z",
    },
  });
  repo.git("config", "core.hooksPath", ".githooks");
  return {
    ...repo,
    worktree: (name) => {
      repo.git("worktree", "add", "-q", join(base, name), "-b", name);
      return at(join(base, name));
    },
  };
}

describe("the commit-msg hook", () => {
  it("refuses a commit without the version line, saying why", { timeout: 30000 }, () => {
    const repo = repository();
    repo.write("0.2.0");
    repo.git("add", ".");
    const refused = repo.commit("Tanda fields are plain\n");
    expect(refused.status).not.toBe(0);
    expect(refused.stderr).toContain("Commit refused. The message must say how to bump");
  });

  it("refuses a version line that doesn't match package.json", { timeout: 30000 }, () => {
    const repo = repository();
    repo.write("0.1.1");
    repo.git("add", ".");
    const refused = repo.commit("Text\n\nVersion: minor\n");
    expect(refused.status).not.toBe(0);
    expect(refused.stderr).toContain("makes 0.2.0, but package.json says 0.1.1");
    expect(refused.stderr).toContain("npm run bump -- minor");
    expect(refused.stderr).not.toContain("--no-verify");
  });

  it("suggests --no-verify only when the version wasn't bumped at all", { timeout: 30000 }, () => {
    const repo = repository();
    const refused = repo.commit("Text\n\nVersion: patch\n", "--allow-empty");
    expect(refused.status).not.toBe(0);
    expect(refused.stderr).toContain("Add --no-verify");
  });

  it("takes a commit bumped with `npm run bump`, and its amendment", { timeout: 30000 }, () => {
    const repo = repository();
    const bumped = repo.bump("minor");
    expect(bumped.stdout).toContain("Version 0.1.0 → 0.2.0");
    expect(repo.version()).toBe("0.2.0");
    const made = repo.commit("Tanda fields are plain\n\nVersion: minor\n");
    expect(made.stderr).toBe("");
    expect(made.status).toBe(0);
    // Amending (here with -F: the author date tells) checks against the commit before.
    const amended = repo.commit("Tanda fields are plain, reworded\n\nVersion: minor\n", "--amend");
    expect(amended.stderr).toBe("");
    expect(amended.status).toBe(0);
    // Changing the last commit's bump: `bump --amend` starts from the commit before.
    expect(repo.bump("patch", "--amend").stdout).toContain("Version 0.1.0 → 0.1.1");
    expect(repo.commit("A fix after all\n\nVersion: patch\n", "--amend").status).toBe(0);
    // And the next commit is checked against the amended one again.
    repo.bump("patch");
    expect(repo.commit("A fix\n\nVersion: patch\n").status).toBe(0);
    expect(repo.version()).toBe("0.1.2");
  });

  it("doesn't take redoing a commit (-C) for an amend", { timeout: 30000 }, () => {
    const repo = repository();
    repo.bump("minor");
    repo.commit("Plain fields\n\nVersion: minor\n");
    repo.git("reset", "-q", "--soft", "HEAD~");
    const redone = repo.git("commit", "-q", "-C", "ORIG_HEAD");
    expect(redone.stderr).toBe("");
    expect(redone.status).toBe(0);
  });

  it("works in a linked worktree, amending from the editor", { timeout: 30000 }, () => {
    const repo = repository();
    const wt = repo.worktree("wt");
    wt.bump("minor");
    expect(wt.commit("In a worktree\n\nVersion: minor\n").status).toBe(0);
    // `--amend` with the editor (here one that keeps the message): Git tells the hooks.
    const amended = spawnSync("git", ["commit", "-q", "--amend"], {
      cwd: wt.dir,
      env: { ...isolated(wt.dir), GIT_EDITOR: "true" },
      encoding: "utf8",
    });
    expect(amended.stderr).toBe("");
    expect(amended.status).toBe(0);
  });

  it("is checked again on GitHub, for every commit", { timeout: 30000 }, () => {
    const repo = repository();
    repo.bump("patch");
    repo.commit("Good\n\nVersion: patch\n");
    // One that skipped the hook.
    repo.write("0.3.0");
    repo.git("add", ".");
    repo.commit("Forgot the line\n", "--no-verify");
    const ci = repo.ci("HEAD~2..HEAD");
    expect(ci.status).not.toBe(0);
    expect(ci.stderr).toMatch(/^✗ [0-9a-f]{7}: The message must say how to bump/m);
    expect(ci.stderr.split("\n").filter(Boolean)).toHaveLength(1);
    expect(repo.ci("HEAD~2..HEAD~1").stdout).toContain("✓ All 1 commits");
  });
});
