// The Git pre-commit hook (.githooks/pre-commit), in a throwaway repository:
// the real hook and version script, with a stand-in for scripts/check.mjs
// that records it ran, and fails if asked to (CHECK_STUB_FAILS).

import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

const STUB = `import { writeFileSync } from "node:fs";
writeFileSync("check-ran", process.argv.slice(2).join(" "));
process.exit(process.env.CHECK_STUB_FAILS ? 1 : 0);
`;

const made = [];
afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

function repository() {
  const base = mkdtempSync(join(tmpdir(), "pre-commit-"));
  made.push(base);
  const dir = join(base, "repo");
  mkdirSync(join(dir, "scripts"), { recursive: true });
  mkdirSync(join(dir, ".githooks"));
  mkdirSync(join(dir, "node_modules"));
  copyFileSync("scripts/commit-version.mjs", join(dir, "scripts/commit-version.mjs"));
  writeFileSync(join(dir, "scripts/check.mjs"), STUB);
  for (const hook of ["pre-commit", "pre-merge-commit", "commit-msg", "prepare-commit-msg"]) {
    copyFileSync(`.githooks/${hook}`, join(dir, ".githooks", hook));
    chmodSync(join(dir, ".githooks", hook), 0o755);
  }
  writeFileSync(join(dir, ".gitignore"), "node_modules/\ncheck-ran\n");
  const env = { CHECK_STUB_FAILS: "" };
  for (const [key, value] of Object.entries(process.env)) {
    if (!key.startsWith("GIT_") && key !== "CHECK_STUB_FAILS") env[key] = value;
  }
  writeFileSync(join(base, "empty-config"), "");
  Object.assign(env, {
    GIT_CONFIG_GLOBAL: join(base, "empty-config"),
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_AUTHOR_NAME: "Test",
    GIT_AUTHOR_EMAIL: "test@example.com",
    GIT_COMMITTER_NAME: "Test",
    GIT_COMMITTER_EMAIL: "test@example.com",
  });
  // Every command on the throwaway repository goes through here: its own
  // environment (no GIT_* variable from a hook that runs these tests, a
  // stand-in identity: GitHub's Windows machine has none).
  const run = (command, args, extra = {}, input = undefined) =>
    spawnSync(command, args, { cwd: dir, env: { ...env, ...extra }, encoding: "utf8", input });
  const git = (...args) => run("git", args);
  const write = (version) => {
    const pkg = { name: "t", version };
    writeFileSync(join(dir, "package.json"), `${JSON.stringify(pkg, null, 2)}\n`);
    const lock = { name: "t", version, lockfileVersion: 3, packages: { "": pkg } };
    writeFileSync(join(dir, "package-lock.json"), `${JSON.stringify(lock, null, 2)}\n`);
  };
  git("init", "-q", "-b", "main");
  write("0.1.0");
  git("add", ".");
  run("git", ["commit", "-q", "-m", "First"], {
    GIT_AUTHOR_DATE: "2020-01-01T00:00:00Z",
    GIT_COMMITTER_DATE: "2020-01-01T00:00:00Z",
  });
  git("config", "core.hooksPath", ".githooks");
  return {
    dir,
    run,
    git,
    write,
    bumped: (version, keyword) => {
      write(version);
      git("add", "package.json", "package-lock.json");
      return `Change\n\nVersion: ${keyword}\n`;
    },
    commit: (message, extra = {}, ...args) =>
      run("git", ["commit", "-q", "-F", "-", ...args], extra, message),
    checkRan: () =>
      existsSync(join(dir, "check-ran")) ? readFileSync(join(dir, "check-ran"), "utf8") : null,
    reset: () => rmSync(join(dir, "check-ran"), { force: true }),
  };
}

const SLOW = { timeout: 30000 };

describe("the pre-commit hook", () => {
  it("runs the checks for a commit, and lets it through when they pass", SLOW, () => {
    const repo = repository();
    const done = repo.commit(repo.bumped("0.1.1", "patch"));
    expect(done.stderr).toBe("");
    expect(done.status).toBe(0);
    expect(repo.checkRan()).toBe("--commit");
  });

  it("refuses the commit when a check fails, plain or with -a", SLOW, () => {
    const repo = repository();
    const message = repo.bumped("0.1.1", "patch");
    const refused = repo.commit(message, { CHECK_STUB_FAILS: "1" });
    expect(refused.status).not.toBe(0);
    writeFileSync(join(repo.dir, "notes.txt"), "x");
    repo.git("add", "notes.txt");
    writeFileSync(join(repo.dir, "notes.txt"), "y");
    const all = repo.commit(message, { CHECK_STUB_FAILS: "1" }, "-a");
    expect(all.status).not.toBe(0);
    expect(repo.git("rev-list", "--count", "HEAD").stdout.trim()).toBe("1");
  });

  it("refuses a commit without a version bump at once, before the checks", SLOW, () => {
    const repo = repository();
    writeFileSync(join(repo.dir, "notes.txt"), "x");
    repo.git("add", "notes.txt");
    const refused = repo.commit("Change\n\nVersion: patch\n");
    expect(refused.status).not.toBe(0);
    expect(refused.stderr).toContain("the version is still 0.1.0");
    expect(repo.checkRan()).toBeNull();
  });

  it("leaves an amend's version to the commit-msg hook", SLOW, () => {
    const repo = repository();
    expect(repo.commit(repo.bumped("0.1.1", "patch")).status).toBe(0);
    repo.reset();
    writeFileSync(join(repo.dir, "notes.txt"), "x");
    repo.git("add", "notes.txt");
    // No new bump: the amended commit keeps its own.
    const amended = repo.commit("Change, amended\n\nVersion: patch\n", {}, "--amend");
    expect(amended.stderr).toBe("");
    expect(amended.status).toBe(0);
    expect(repo.checkRan()).toBe("--commit");
  });

  it("checks a merge commit too", SLOW, () => {
    const repo = repository();
    repo.git("checkout", "-q", "-b", "side");
    expect(repo.commit(repo.bumped("0.1.1", "patch")).status).toBe(0);
    repo.git("checkout", "-q", "main");
    expect(repo.commit(repo.bumped("0.2.0", "minor")).status).toBe(0);
    repo.reset();
    // A merge without conflicts: Git runs pre-merge-commit, not pre-commit.
    writeFileSync(join(repo.dir, "other.txt"), "x");
    repo.git("add", "other.txt");
    repo.git("commit", "-q", "--no-verify", "-m", "x\n\nVersion: patch");
    repo.reset();
    const merged = repo.run(
      "git",
      ["merge", "-q", "--no-ff", "-X", "ours", "-m", "Merge", "side"],
      { CHECK_STUB_FAILS: "1" },
    );
    expect(merged.status).not.toBe(0);
    expect(repo.checkRan()).toBe("--commit");
    expect(repo.git("rev-list", "--merges", "--count", "HEAD").stdout.trim()).toBe("0");
  });

  it("says what to do when the packages aren't installed (a new worktree)", SLOW, () => {
    const repo = repository();
    rmSync(join(repo.dir, "node_modules"), { recursive: true });
    const refused = repo.commit(repo.bumped("0.1.1", "patch"));
    expect(refused.status).not.toBe(0);
    expect(refused.stderr).toContain("npm ci");
    expect(repo.checkRan()).toBeNull();
  });
});

describe("the hooks", () => {
  it("are committed executable (else Git skips them, on macOS and Linux)", () => {
    // The real repository, as it is (inside the hook, the commit's index).
    const listed = spawnSync("git", ["ls-files", "-s", ".githooks"], { encoding: "utf8" });
    expect(listed.status).toBe(0);
    const lines = listed.stdout.trim().split("\n").filter(Boolean);
    // All four, so an empty listing can't pass.
    expect(lines.map((line) => line.split("\t")[1]).sort()).toEqual([
      ".githooks/commit-msg",
      ".githooks/pre-commit",
      ".githooks/pre-merge-commit",
      ".githooks/prepare-commit-msg",
    ]);
    for (const line of lines) expect(line.startsWith("100755 "), line).toBe(true);
  });
});
