import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { STEPS, bindingsProblem, selectSteps, unstagedProblem } from "./check-steps.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const names = (args) => selectSteps(args).steps.map((s) => s.name);

describe("the checks", () => {
  it("run all the usual ones by default, in order", () => {
    expect(names([])).toEqual([
      "versions",
      "format",
      "lint",
      "types",
      "clippy",
      "frontend",
      "rust",
      "bindings",
    ]);
  });

  it("start, for a commit, by checking everything is staged", () => {
    expect(names(["--commit"])).toEqual(["staged", ...names([])]);
  });

  it("run the ones named, in the order named", () => {
    expect(names(["clippy", "rust-tests"])).toEqual(["clippy", "rust-tests"]);
  });

  it("refuse a name that isn't a check", () => {
    expect(selectSteps(["lint", "nope"]).error).toMatch(
      /^No such check: nope \(the checks: staged,/,
    );
  });

  it("each run package.json scripts that exist", () => {
    const scripts = JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8")).scripts;
    for (const step of STEPS.filter((s) => s.scripts)) {
      for (const script of step.scripts) expect(scripts[script], script).toBeDefined();
    }
  });

  it("all run on GitHub (every usual one on macOS)", () => {
    const workflow = readFileSync(join(ROOT, ".github/workflows/build.yml"), "utf8");
    const run = [...workflow.matchAll(/node scripts\/check\.mjs ([a-z-]+)/g)].map((m) => m[1]);
    for (const step of names([])) expect(run, step).toContain(step);
  });
});

describe("before a commit, the staged check", () => {
  it("passes when everything is staged", () => {
    expect(unstagedProblem("")).toBeNull();
    expect(
      unstagedProblem("M  src/a.ts\nA  src/b.ts\nD  src/c.ts\nR  src/d.ts -> src/e.ts\n"),
    ).toBeNull();
  });

  it("names what isn't: changes, deletions, new files", () => {
    const problem = unstagedProblem(" M src/a.ts\nAM src/b.ts\n D src/c.ts\n?? src/new.rs\n");
    expect(problem).toContain("the checks would see them but the commit wouldn't");
    for (const file of ["src/a.ts", "src/b.ts", "src/c.ts", "src/new.rs"]) {
      expect(problem).toContain(`  ${file}\n`);
    }
    expect(problem).toContain("git stash push --keep-index --include-untracked");
  });
});

describe("the bindings check", () => {
  it("passes when nothing changed, or the changes are staged", () => {
    expect(bindingsProblem("")).toBeNull();
    expect(
      bindingsProblem("M  src/ipc/bindings/PlaybackView.ts\nA  src/ipc/bindings/New.ts\n"),
    ).toBeNull();
    expect(bindingsProblem("D  src/ipc/bindings/Gone.ts\n")).toBeNull();
  });

  it("names regenerated, new and no longer generated files", () => {
    const problem = bindingsProblem(
      " M src/ipc/bindings/PlaybackView.ts\n?? src/ipc/bindings/RecoveryOffer.ts\nMM src/ipc/bindings/Edit.ts\n D src/ipc/bindings/Old.ts\n",
    );
    expect(problem).toContain("git rm for deleted ones");
    for (const name of ["PlaybackView", "RecoveryOffer", "Edit", "Old"]) {
      expect(problem).toContain(`  src/ipc/bindings/${name}.ts`);
    }
  });

  it("says to commit them, on GitHub", () => {
    expect(bindingsProblem(" M src/ipc/bindings/A.ts\n", true)).toContain(
      "commit them with the change",
    );
  });
});
