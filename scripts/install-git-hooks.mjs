// Run by `npm install` (package.json's "prepare"): turns on this project's
// Git hooks (.githooks/: every commit's checks, and its version line), in this clone
// only (`git config` without --global). Does nothing outside a Git clone,
// or if the clone already uses other hooks.
import { spawnSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const git = (args) => spawnSync("git", args, { cwd: root, encoding: "utf8" });

// Only when the project itself is the clone (not a folder inside another
// repository, e.g. the source downloaded as a zip into one).
const top = git(["rev-parse", "--show-toplevel"]);
const isClone = top.status === 0 && realpathSync(top.stdout.trim()) === realpathSync(root);

if (isClone) {
  const current = (git(["config", "--get", "core.hooksPath"]).stdout || "").trim();
  if (current === "" || current === ".githooks") {
    git(["config", "core.hooksPath", ".githooks"]);
  } else {
    console.warn(
      `This clone's Git hooks are in ${current}, so the project's (.githooks/) aren't turned on.`,
    );
  }
}
