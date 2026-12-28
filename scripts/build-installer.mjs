// `npm run build-installer`: builds this machine's installer for the current
// version, as the "Build installers" workflow does on GitHub, and puts it in
// installers/<version>/ (ignored by Git):
//   on an Apple Silicon Mac: DJ-Milongon-<version>-mac-27-apple-silicon.dmg
//   on Windows:              DJ-Milongon-<version>-windows-11-setup.exe
//   on Linux (x86_64):       DJ-Milongon-<version>-linux-x86_64.deb
//
//   npm run build-installer                    from the committed code only
//   npm run build-installer -- --force         even with uncommitted changes (to test)
//   npm run build-installer -- --publish       also put it on the version's
//                                              GitHub download page (needs `gh`)
// On Windows, run `node scripts/build-installer.mjs --publish`: PowerShell's
// npm can drop the `--`, and the option with it.
//
// The decisions are in installer-plan.mjs (tested); this file runs things.

import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmdirSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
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

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OPTIONS = ["--force", "--publish"];
const args = process.argv.slice(2);
const force = args.includes("--force");
const publish = args.includes("--publish");

function run(command, commandArgs, options = {}) {
  return spawnSync(command, commandArgs, { cwd: ROOT, encoding: "utf8", ...options });
}

function stop(message) {
  console.error(`✗ ${message}`);
  process.exit(1);
}

/** A command's output, stopping with a clear message if it isn't installed or fails. */
function must(command, commandArgs, what) {
  const result = run(command, commandArgs);
  if (result.error) stop(`${command} isn't installed (or not on the PATH): needed to ${what}.`);
  if (result.status !== 0) stop(`Couldn't ${what}: ${(result.stderr || "").trim()}`);
  return result.stdout;
}

/** The changes that would go into the installer but aren't committed. */
function changes() {
  const status = must(
    "git",
    ["status", "--porcelain=v1", "-z", "--untracked-files=normal"],
    "see what's committed",
  );
  return uncommitted(status);
}

const unknown = args.filter((arg) => !OPTIONS.includes(arg));
if (unknown.length > 0)
  stop(`Unknown option ${unknown.join(" ")} (options: ${OPTIONS.join(" ")}).`);

const version = JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8")).version;
if (!isVersion(version)) stop(`package.json's version, "${version}", isn't x.y.z.`);
const plan = installerFor(process.platform, process.arch);
if (plan.error) stop(plan.error);

// 1. The installer says which version it is: it must contain exactly that commit.
const before = changes();
if (before.length > 0 && !force) {
  stop(
    `Uncommitted changes would go into the ${version} installer:\n  ${before.join("\n  ")}\n` +
      "Commit them first (that also bumps the version), or add --force to build anyway, for testing.",
  );
}
if (publish && before.length > 0) stop("--publish only publishes committed code: commit first.");
// The JavaScript packages must be the ones package-lock.json says (after a
// pull, `npm install` may not have run yet). GitHub always installs them anew.
if (process.env.npm_execpath) {
  const listed = run(process.execPath, [process.env.npm_execpath, "ls", "--all", "--silent"]);
  if (listed.status !== 0) {
    stop("The installed JavaScript packages don't match package-lock.json: run `npm ci` first.");
  }
}
const commit = must("git", ["rev-parse", "HEAD"], "find the commit").trim();
console.log(`Building the ${version} installer from commit ${commit.slice(0, 7)}…\n`);

// 2. Build. Earlier installers are removed first, so the right one is found.
const target = process.env.CARGO_TARGET_DIR
  ? resolve(ROOT, "src-tauri", process.env.CARGO_TARGET_DIR)
  : join(ROOT, "src-tauri", "target");
const bundleDir = join(target, plan.dir);
try {
  if (existsSync(bundleDir)) {
    for (const name of readdirSync(bundleDir)) {
      if (plan.pattern.test(name)) rmSync(join(bundleDir, name));
    }
  }
} catch (err) {
  stop(`Couldn't remove an earlier installer (is it open?): ${err.message}`);
}
const tauri = join(ROOT, "node_modules", "@tauri-apps", "cli", "tauri.js");
// `--locked`: Cargo fails rather than rewrite Cargo.lock, which would make
// the installer differ from the commit.
const built = spawnSync(
  process.execPath,
  [tauri, "build", "--bundles", plan.bundle, "--", "--locked"],
  {
    cwd: ROOT,
    stdio: "inherit",
    // CI=true: Tauri then skips arranging the .dmg's window through Finder,
    // which fails without permission to control Finder.
    env: { ...process.env, CI: "true" },
  },
);
if (built.status !== 0) stop("The build failed (see above).");
const made = existsSync(bundleDir)
  ? readdirSync(bundleDir).filter((n) => plan.pattern.test(n))
  : [];
if (made.length !== 1) stop(`Expected one installer in ${bundleDir}, found ${made.length}.`);
const madePath = join(bundleDir, made[0]);

// Nothing changed during the build (several minutes: another terminal, an editor).
const after = changes();
if (!force && after.length > 0) {
  stop(
    `Files changed during the build, so the installer may not match the commit:\n  ${after.join("\n  ")}`,
  );
}

// 3. On a Mac: the app inside must be signed (ad hoc), or macOS calls it
// "damaged". Checked before the installer gets its final name.
if (plan.bundle === "dmg") {
  const mountPoint = mkdtempSync(join(tmpdir(), "dj-milongon-dmg-"));
  let verified = null;
  const attached = run("hdiutil", [
    "attach",
    "-nobrowse",
    "-readonly",
    "-mountpoint",
    mountPoint,
    madePath,
  ]);
  try {
    if (attached.status === 0) {
      const app = readdirSync(mountPoint).find((name) => name.endsWith(".app"));
      verified = app
        ? run("codesign", ["--verify", "--deep", "--strict", join(mountPoint, app)])
        : { status: 1, stderr: "there's no app inside" };
    }
  } finally {
    if (attached.status === 0 && run("hdiutil", ["detach", "-quiet", mountPoint]).status !== 0) {
      run("hdiutil", ["detach", "-force", "-quiet", mountPoint]);
    }
    // Not recursive: if it's somehow still mounted, this fails rather than
    // reaching into the disk image.
    try {
      rmdirSync(mountPoint);
    } catch {
      console.warn(`(Couldn't remove ${mountPoint}; it can be deleted by hand.)`);
    }
  }
  if (attached.status !== 0) stop(`Couldn't open ${madePath} to check it.`);
  if (verified.status !== 0) stop(`The app in the .dmg isn't properly signed: ${verified.stderr}`);
  console.log("\n✓ The app inside is signed (ad hoc).");
}

// 4. Its final name and place.
const folder = join(ROOT, installerFolder(version));
const final = join(folder, installerName(version, plan.suffix));
try {
  mkdirSync(folder, { recursive: true });
  copyFileSync(madePath, final);
} catch (err) {
  stop(`Couldn't copy the installer to ${final}: ${err.message}`);
}
console.log(`✓ ${final}`);

// 5. --publish: onto the version's download page, with the workflow's rules.
if (publish) {
  const repo = repoFromUrl(
    must("git", ["remote", "get-url", "origin"], "find the GitHub repository"),
  );
  if (!repo) stop("origin isn't a GitHub repository.");
  const gh = (ghArgs) => run("gh", ghArgs, { env: { ...process.env, GH_REPO: repo } });
  const ghHint =
    process.platform === "darwin"
      ? "`brew install gh`, then `gh auth login`"
      : "install it from https://cli.github.com, then `gh auth login`";
  if (gh(["--version"]).error) stop(`--publish needs the GitHub command line: ${ghHint}.`);
  if (gh(["auth", "status"]).status !== 0)
    stop("The GitHub command line isn't logged in: `gh auth login`.");
  // The page is tagged at this commit on GitHub: it must be on main there.
  const compare = gh(["api", `repos/${repo}/compare/main...${commit}`, "--jq", ".status"]);
  if (compare.status !== 0) stop("This commit isn't on GitHub yet: push first.");
  if (!["identical", "behind"].includes(compare.stdout.trim())) {
    stop("This commit isn't on GitHub's main: push it there first.");
  }
  const tag = `v${version}`;
  // On an error, gh prints GitHub's message, not a commit: only its exit
  // status tells. "No such tag" is a 404 or 422; anything else stops here.
  const tagged = gh(["api", `repos/${repo}/commits/${tag}`, "--jq", ".sha"]);
  if (tagged.status !== 0 && !/HTTP (404|422)/.test(tagged.stderr || "")) {
    stop(`Couldn't ask GitHub about ${tag}: ${(tagged.stderr || "").trim()}`);
  }
  const action = publishAction(tagged.status === 0 ? tagged.stdout.trim() : null, commit);
  if (action === "refuse") {
    stop(
      `${tag} is tagged at ${tagged.stdout.trim().slice(0, 7)}, not ${commit.slice(0, 7)}: bump the version.`,
    );
  }
  const hasPage = gh(["release", "view", tag]).status === 0;
  const done = hasPage
    ? gh(["release", "upload", tag, final, "--clobber"])
    : gh([
        "release",
        "create",
        tag,
        final,
        "--target",
        commit,
        "--title",
        `DJ Milongón ${version}`,
        "--notes",
        releaseNotes(version, commit),
      ]);
  if (done.status !== 0) stop(`Couldn't publish to ${tag}: ${(done.stderr || "").trim()}`);
  console.log(`✓ On the ${tag} download page: https://github.com/${repo}/releases/tag/${tag}`);
  console.log(
    "  It has only this system's installer until the other is added (its own --publish, or the workflow).",
  );
}
