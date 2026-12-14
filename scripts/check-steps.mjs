// The decisions behind `npm run check` (scripts/check.mjs runs them): which
// checks run, in what order, and what Git's answers mean. Kept apart from
// the runner so tests cover them.

/** Where ts-rs writes the TypeScript bindings (`cargo test` regenerates them). */
export const BINDINGS = "src/ipc/bindings";

/**
 * The checks, in order (quick ones first): `scripts` are package.json's.
 * `commit` ones run only for a commit (the pre-commit hook); `extra` ones
 * only when named.
 */
export const STEPS = [
  { name: "staged", title: "Everything is staged", commit: true },
  { name: "versions", title: "Tool versions" },
  {
    name: "format",
    title: "Formatting (prettier, rustfmt)",
    scripts: ["format:check", "format:rust"],
  },
  { name: "lint", title: "ESLint", scripts: ["lint"] },
  { name: "types", title: "Type check", scripts: ["typecheck"] },
  { name: "clippy", title: "Clippy", scripts: ["lint:rust"] },
  { name: "frontend", title: "Frontend tests, with coverage", scripts: ["coverage"] },
  { name: "rust", title: "Rust tests, with coverage", scripts: ["coverage:rust"] },
  {
    name: "rust-tests",
    title: "Rust tests (no coverage)",
    scripts: ["test:rust"],
    extra: true,
  },
  { name: "bindings", title: "The TypeScript bindings are committed" },
];

/**
 * The steps to run, from the command line: all the usual ones if no step
 * is named (`--commit` adds the commit-only ones), else the named ones in
 * the order given. `{ error }` for a name that isn't a step.
 */
export function selectSteps(args) {
  const commit = args.includes("--commit");
  const names = args.filter((arg) => arg !== "--commit");
  if (names.length === 0) {
    return { steps: STEPS.filter((step) => !step.extra && (commit || !step.commit)) };
  }
  const unknown = names.filter((name) => !STEPS.some((step) => step.name === name));
  if (unknown.length > 0) {
    const known = STEPS.map((step) => step.name).join(", ");
    return { error: `No such check: ${unknown.join(", ")} (the checks: ${known}).` };
  }
  return { steps: names.map((name) => STEPS.find((step) => step.name === name)) };
}

/**
 * The files `git status --porcelain=v1` lists as different from what's
 * staged: changed but not staged (a letter in the second column),
 * deleted, or new and not added (`??`). A rename's line gives the new name.
 */
function unstagedFiles(porcelain) {
  return porcelain
    .split("\n")
    .filter((line) => line.length > 3 && line[1] !== " ")
    .map((line) => line.slice(3).replace(/^.* -> /, ""));
}

/**
 * Before a commit: what isn't staged, from `git status --porcelain=v1
 * --untracked-files=all` (in a hook, Git points it at the commit's own
 * index, so `commit -a` and `commit <path>` count right). The checks run
 * on the files as they are on disk, so these would be checked without
 * being committed (a new file forgotten passes here, fails on GitHub).
 * Null if everything is staged.
 */
export function unstagedProblem(porcelain) {
  const files = unstagedFiles(porcelain);
  if (files.length === 0) return null;
  return [
    "These aren't staged, so the checks would see them but the commit wouldn't:",
    ...files.map((file) => `  ${file}`),
    "Stage them (git add), or set them aside: git stash push --keep-index --include-untracked",
    "(or, knowing it, run the commit with CHECK_ALLOW_UNSTAGED=1).",
  ].join("\n");
}

/**
 * What's wrong with the bindings, from `git status --porcelain=v1 --
 * <BINDINGS>` after the Rust tests regenerated them (from scratch: a
 * binding whose Rust type is gone shows as deleted). Null if none. `ci`:
 * on GitHub nothing is staged, so the advice is to commit them.
 */
export function bindingsProblem(porcelain, ci = false) {
  const files = unstagedFiles(porcelain);
  if (files.length === 0) return null;
  const advice = ci
    ? "Regenerate them (npm run test:rust) and commit them with the change:"
    : "Look them over, then stage them with the change (git add; git rm for deleted ones):";
  return [
    "These TypeScript bindings differ from what's committed: the Rust types changed.",
    advice,
    ...files.map((file) => `  ${file}`),
  ].join("\n");
}
