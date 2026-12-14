// The version rule (the owner's, 2026-12-11): every commit bumps the app's
// version, and its message says how, on one line by itself, anywhere in it
// (the first line stays the commit's title):
//
//     Version: major      (or minor, or patch)
//
// with no other "Version:" line in the message, and package.json (and
// package-lock.json) set to the version that bump gives.
//
// Used four ways:
//   node scripts/commit-version.mjs hook <message file>   Git's commit-msg hook (.githooks/)
//   node scripts/commit-version.mjs prepare <file> <source> <sha>  Git's prepare-commit-msg hook
//   node scripts/commit-version.mjs ci [<range>]           GitHub's check (default: all since the rule began)
//   npm run bump -- <major|minor|patch> [--amend]          sets and stages the next version

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const KEYWORDS = ["major", "minor", "patch"];
const FORMAT = "Version: major, Version: minor or Version: patch";

/** Git's "scissors" line: with `--verbose`, the diff below it isn't part of the message. */
const SCISSORS = "# ------------------------ >8 ------------------------";

/**
 * The message's lines as Git will keep them: nothing from the scissors line
 * on, without Git's comment lines (`#`, from the editor's template) or
 * trailing spaces (Git drops those too).
 */
function lines(message) {
  const all = message.split("\n").map((line) => line.replace(/\s+$/, ""));
  const cut = all.indexOf(SCISSORS);
  return (cut === -1 ? all : all.slice(0, cut)).filter((line) => !line.startsWith("#"));
}

/**
 * The message's bump: `{ keyword }`, or `{ error }` saying what's wrong.
 * Any line starting "Version:" counts as a version line, so a misspelled
 * one is caught rather than ignored.
 */
export function readKeyword(message) {
  const versionLines = lines(message).filter((line) => /^\s*version\s*:/i.test(line));
  if (versionLines.length === 0) {
    return {
      error: `The message must say how to bump the version, on a line by itself: ${FORMAT}. It has none.`,
    };
  }
  if (versionLines.length > 1) {
    return {
      error: `The message has ${versionLines.length} version lines; it needs exactly one: ${FORMAT}.`,
    };
  }
  const match = /^Version: (major|minor|patch)$/.exec(versionLines[0]);
  if (!match) {
    return {
      error: `"${versionLines[0].trim()}" isn't one of ${FORMAT} (exactly so, alone on its line).`,
    };
  }
  return { keyword: match[1] };
}

/** `version` bumped: "0.4.2" + "minor" → "0.5.0". Null if it isn't x.y.z. */
export function bump(version, keyword) {
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(String(version));
  if (!match) return null;
  const [major, minor, patch] = match.slice(1).map(Number);
  if (keyword === "major") return `${major + 1}.0.0`;
  if (keyword === "minor") return `${major}.${minor + 1}.0`;
  return `${major}.${minor}.${patch + 1}`;
}

/**
 * Whether the commit's versions follow its keyword: an error message, or
 * null. `before`: the parent's package.json version; `version` and
 * `lockVersion`: the commit's package.json and package-lock.json versions.
 */
export function checkVersions(before, keyword, version, lockVersion) {
  const expected = bump(before, keyword);
  if (expected === null) return `The version before this commit, "${before}", isn't x.y.z.`;
  if (version !== expected) {
    return `"Version: ${keyword}" after ${before} makes ${expected}, but package.json says ${version}. Run \`npm run bump -- ${keyword}\` to set it.`;
  }
  if (lockVersion !== version) {
    return `package-lock.json says ${lockVersion}, but package.json says ${version}. Run \`npm run bump -- ${keyword}\` to set both.`;
  }
  return null;
}

// ---- Git, for the command line (not used by the functions above) ----

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

/**
 * The commit before the first under the rule: GitHub checks the commits
 * after it (all of them, every time: it's quick, and nothing is missed
 * when runs are cancelled or history is rewritten).
 */
export const RULE_START = "e7ca7d638380ac146501236a9347e31e80d8f28a";

function git(args) {
  const result = spawnSync("git", args, { cwd: ROOT, encoding: "utf8" });
  return result.status === 0 ? result.stdout : null;
}

/** Whether the clone has a commit yet. */
function hasHead() {
  return git(["rev-parse", "--verify", "-q", "HEAD"]) !== null;
}

/**
 * A file's `version` at a Git revision (`""` for what's staged), or null
 * if the file isn't there or has none.
 */
function versionAt(revision, file) {
  const text = git(["show", `${revision}:${file}`]);
  if (text === null) return null;
  try {
    return JSON.parse(text).version || null;
  } catch {
    return null;
  }
}

/**
 * A file in the clone's Git folder. `--git-path` gets it right in a linked
 * worktree too, where some files are the worktree's own.
 */
function gitPath(name) {
  const path = (git(["rev-parse", "--git-path", name]) || "").trim();
  return resolve(ROOT, path || join(".git", name));
}

/** Where `prepare` notes that the commit being made amends HEAD. */
const AMEND_MARKER = "dj-milongon-amend";

/**
 * Which commits the one being made may bump from: HEAD, or for an amend the
 * commit before HEAD. Git tells the hooks about an amend only when the
 * message is edited (`prepare` notes it): then it's certain. With `-m` or
 * `-F` it doesn't, but an amended commit keeps HEAD's author date
 * (`GIT_AUTHOR_DATE` in the hook's environment); a new commit made within
 * the same second has it too, so then either will do.
 */
function parents() {
  if (existsSync(gitPath(AMEND_MARKER))) return ["HEAD^"];
  const authorDate = (process.env.GIT_AUTHOR_DATE || "").replace(/^@/, "").trim();
  const headDate = (git(["log", "-1", "--format=%ad", "--date=raw", "HEAD"]) || "").trim();
  return authorDate !== "" && authorDate === headDate ? ["HEAD", "HEAD^"] : ["HEAD"];
}

function fail(errors) {
  console.error(`✗ ${errors.join("\n✗ ")}`);
  process.exitCode = 1;
}

/** Git's commit-msg hook: refuses a commit that breaks the rule. */
function hook(messageFile) {
  const from = parents();
  rmSync(gitPath(AMEND_MARKER), { force: true });
  // A merge's message is Git's own; its versions come from the branches.
  if (existsSync(gitPath("MERGE_HEAD"))) return;

  const read = readKeyword(readFileSync(messageFile, "utf8"));
  if (read.error) return fail([`Commit refused. ${read.error}`]);
  if (!hasHead()) return; // the first commit: nothing to bump from
  const staged = versionAt("", "package.json");
  const lock = versionAt("", "package-lock.json");
  const errors = [];
  for (const parent of from) {
    const before = versionAt(parent, "package.json");
    if (before === null) {
      errors.push(`Can't read the version at ${parent}.`);
      continue;
    }
    const error = checkVersions(before, read.keyword, staged, lock);
    if (error === null) return; // fits
    errors.push(error);
  }
  const refused = [`Commit refused. ${errors[0]}`];
  // Not bumped at all: perhaps an amend the hook couldn't recognise.
  if (from.length === 1 && from[0] === "HEAD" && staged === versionAt("HEAD", "package.json")) {
    refused.push(
      "(Amending the last commit, and its version is already right? Add --no-verify; GitHub still checks it.)",
    );
  }
  fail(refused);
}

/**
 * Git's pre-commit hook, first of all: a commit whose version wasn't bumped
 * is refused at once, before the checks take half a minute (commit-msg
 * checks the details later). An amend, or what may be one (it keeps
 * HEAD's author date), and a merge are left to commit-msg.
 */
function preCommit() {
  if (!hasHead() || existsSync(gitPath("MERGE_HEAD"))) return;
  if (parents().length > 1 || parents()[0] !== "HEAD") return;
  const staged = versionAt("", "package.json");
  if (staged !== null && staged === versionAt("HEAD", "package.json")) {
    fail([
      `Commit refused: the version is still ${staged}. Run \`npm run bump -- <major|minor|patch>\` first, and put the "Version: …" line in the message.`,
    ]);
  }
}

/**
 * Git's prepare-commit-msg hook: notes whether this commit amends HEAD.
 * The message comes from a commit (`source` "commit") for `--amend`, but
 * also for `-c`/`-C` (reusing another commit's message): only an amend
 * names HEAD itself.
 */
function prepare(source, sha) {
  const head = (git(["rev-parse", "--verify", "-q", "HEAD"]) || "").trim();
  if (source === "commit" && sha && sha === head) writeFileSync(gitPath(AMEND_MARKER), "");
  else rmSync(gitPath(AMEND_MARKER), { force: true });
}

/** GitHub's check: every commit in `range` (merges aside) follows the rule. */
function ci(range) {
  const listed = git(["rev-list", "--no-merges", "--reverse", range]);
  if (listed === null) return fail([`Can't list the commits in ${range}.`]);
  const errors = [];
  const shas = listed.split("\n").filter(Boolean);
  for (const sha of shas) {
    const short = sha.slice(0, 7);
    const read = readKeyword(git(["log", "-1", "--format=%B", sha]) || "");
    if (read.error) {
      errors.push(`${short}: ${read.error}`);
      continue;
    }
    const before = versionAt(`${sha}^`, "package.json");
    if (before === null) continue; // the first commit of all
    const error = checkVersions(
      before,
      read.keyword,
      versionAt(sha, "package.json"),
      versionAt(sha, "package-lock.json"),
    );
    if (error) errors.push(`${short}: ${error}`);
  }
  if (errors.length > 0) return fail(errors);
  console.log(`✓ All ${shas.length} commits say how they bump the version, and do.`);
}

/** Sets a file's top `version` (and, in package-lock.json, the root package's). */
function setVersion(file, version) {
  const path = join(ROOT, file);
  const json = JSON.parse(readFileSync(path, "utf8"));
  json.version = version;
  if (json.packages && json.packages[""]) json.packages[""].version = version;
  writeFileSync(path, `${JSON.stringify(json, null, 2)}\n`);
}

/**
 * `npm run bump -- minor`: the next version, set and staged. From HEAD's,
 * or with `--amend` from the commit before (to change the last commit's
 * bump, then amend it).
 */
function bumpCommand(keyword, flag) {
  if (!KEYWORDS.includes(keyword)) {
    return fail([`Say how to bump: npm run bump -- ${KEYWORDS.join("|")} [--amend]`]);
  }
  const from = flag === "--amend" ? "HEAD^" : "HEAD";
  const before = versionAt(from, "package.json");
  const next = bump(before, keyword);
  if (next === null) return fail([`The version at ${from}, "${before}", isn't x.y.z.`]);
  try {
    setVersion("package.json", next);
    setVersion("package-lock.json", next);
  } catch (err) {
    return fail([`Can't set the version: ${err.message}`]);
  }
  if (git(["add", "package.json", "package-lock.json"]) === null) {
    return fail([`Set ${next}, but couldn't stage package.json and package-lock.json.`]);
  }
  console.log(`Version ${before} → ${next} (package.json and package-lock.json staged).`);
  console.log(`Put this line, by itself, in the commit message:\n\nVersion: ${keyword}`);
}

const [command, ...rest] = process.argv.slice(2);
if (command === "hook") hook(rest[0]);
else if (command === "pre") preCommit();
else if (command === "prepare") prepare(rest[1], rest[2]);
else if (command === "ci") ci(rest[0] || `${RULE_START}..HEAD`);
else if (command === "bump") bumpCommand(rest[0], rest[1]);
