// The checks behind `npm run check-setup` (scripts/check-setup.mjs, which just
// calls `main`): that this machine has what running DJ Milongón from source
// needs, and exactly how to get anything missing.
// (Not named "doctor": `npm doctor`, without `run`, is npm's own health check,
// which compares Node and npm with their newest releases.)
//
// Plain JavaScript with no dependencies, written for old versions of Node
// too (no `??`, no `?.`): its first job may be to say "Node is too old".
//
// The checks get the machine's facts (`platform`, `run`, ...) as arguments,
// so the tests can describe any machine; `main` passes the real ones.

import { spawnSync } from "child_process";
import { existsSync, readFileSync } from "fs";
import { homedir } from "os";
import { dirname, join } from "path";
import { fileURLToPath } from "url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

/**
 * The Linux packages (Debian and Ubuntu names) for DJ Milongón: Tauri's own
 * list (WebKitGTK, which the build needs, and a few only an installer would,
 * later: libxdo, OpenSSL, the app indicator, librsvg), ALSA for the audio,
 * and D-Bus (Tauri's window library, through `dbus`; usually there already
 * with WebKitGTK, but not promised). https://v2.tauri.app/start/prerequisites/
 */
/** The pkg-config check for the Linux libraries the build needs. */
export const LINUX_PKG_CONFIG = ["--exists", "webkit2gtk-4.1", "alsa", "dbus-1"];

export const LINUX_PACKAGES = [
  "build-essential",
  "pkg-config",
  "curl",
  "wget",
  "file",
  "libwebkit2gtk-4.1-dev",
  "libxdo-dev",
  "libssl-dev",
  "libayatana-appindicator3-dev",
  "librsvg2-dev",
  "libasound2-dev",
  "libdbus-1-dev",
];

/** The leading number of a version: "v26.13.1" → 26, ">=26" → 26, "1.100" → 1.100 as [1, 100]. */
export function versionParts(text) {
  const match = /(\d+)(?:\.(\d+))?(?:\.(\d+))?/.exec(String(text));
  if (!match) return null;
  return [Number(match[1]), Number(match[2] || 0), Number(match[3] || 0)];
}

/** Whether version `have` is at least `need` (both from `versionParts`). */
export function atLeast(have, need) {
  for (let i = 0; i < 3; i++) {
    if (have[i] !== need[i]) return have[i] > need[i];
  }
  return true;
}

/**
 * The checks, in order. Each: `{ name, ok, required, detail, fix }`.
 * `required` false: only needed to develop (coverage, test audio), not to run.
 *
 * `facts`:
 * - `platform`, `arch`: as Node's `process.platform` and `process.arch`.
 * - `nodeVersion`: as `process.version`.
 * - `nodeNeeded`: the `engines.node` of package.json, e.g. ">=26".
 * - `rustChannel`: the `channel` of rust-toolchain.toml, e.g. "1.100".
 * - `run(command, args)`: its trimmed output, or null if it failed or isn't installed.
 * - `exists(path)`: whether a path (relative to the project) exists.
 * - `rustupInHome`: whether rustup is in its usual place (`~/.cargo/bin`),
 *   even if the PATH doesn't lead there.
 * - `appleSilicon`: on a Mac, whether the hardware is Apple Silicon (even
 *   when this Node is the Intel build, running under Rosetta).
 */
export function checks(facts) {
  const list = [];
  const add = (name, ok, required, detail, fix) => list.push({ name, ok, required, detail, fix });

  // Node: what runs this script, so it's there; is it new enough?
  const need = versionParts(facts.nodeNeeded);
  const have = versionParts(facts.nodeVersion);
  add(
    "Node.js",
    !need || !have || atLeast(have, need),
    true,
    `${facts.nodeVersion} (needs ${facts.nodeNeeded})`,
    facts.platform === "darwin"
      ? "Install Node.js 26 or later: `brew install node`, or from https://nodejs.org"
      : facts.platform === "linux"
        ? "Install Node.js 26 or later from https://nodejs.org (a distribution's own package is often older)"
        : "Install Node.js 26 or later from https://nodejs.org",
  );

  // The operating system and its build tools.
  if (facts.platform === "darwin") {
    const rosetta = facts.arch === "x64" && facts.appleSilicon;
    add(
      "Apple Silicon Mac",
      facts.arch === "arm64",
      false,
      rosetta ? "yes, but this Node is the Intel build (running under Rosetta)" : facts.arch,
      rosetta
        ? "Install the Apple Silicon Node.js (from https://nodejs.org, or `brew install node` in a terminal not running under Rosetta)."
        : "Intel Macs aren't supported (macOS 27 runs only on Apple Silicon); it may still build.",
    );
    add(
      "Xcode Command Line Tools",
      facts.run("xcode-select", ["-p"]) !== null,
      true,
      "the C compiler and macOS SDK Rust builds with",
      "Run `xcode-select --install` and follow the dialog.",
    );
  } else if (facts.platform === "win32") {
    add(
      "Visual Studio C++ Build Tools",
      facts.run("vswhere", [
        "-products",
        "*",
        "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
        "-property",
        "installationPath",
      ]) !== null,
      true,
      "the C++ compiler and Windows SDK Rust builds with",
      'Install "Build Tools for Visual Studio" from https://visualstudio.microsoft.com/visual-cpp-build-tools/ with "Desktop development with C++".',
    );
  } else if (facts.platform === "linux") {
    // Building and testing (for development, CI and agents); the app isn't
    // released for Linux yet. The libraries, found through pkg-config.
    add(
      "Linux build libraries",
      facts.run("cc", ["--version"]) !== null && facts.run("pkg-config", LINUX_PKG_CONFIG) !== null,
      true,
      "the C compiler, WebKitGTK 4.1, ALSA and D-Bus, which the Rust build needs",
      `On Debian or Ubuntu: \`sudo apt update && sudo apt install -y ${LINUX_PACKAGES.join(" ")}\`. Other distributions: the same libraries, as listed at https://v2.tauri.app/start/prerequisites/ (and ALSA's).`,
    );
  } else {
    add(
      "Operating system",
      false,
      true,
      facts.platform,
      "Only macOS, Windows and Linux are supported.",
    );
  }

  // Rust, through rustup: rust-toolchain.toml then picks the right version.
  const rustup = facts.run("rustup", ["--version"]);
  const cargo = facts.run("cargo", ["--version"]);
  let rustupDetail = "not found";
  let rustupFix = "Install rustup from https://rustup.rs (then open a new terminal).";
  if (rustup !== null) {
    rustupDetail = rustup.split("\n")[0];
  } else if (facts.rustupInHome) {
    // The most likely trap: installed, but this terminal doesn't know where.
    rustupDetail = "installed in ~/.cargo/bin, but not on your PATH";
    rustupFix =
      facts.platform === "win32"
        ? "Open a new terminal (the installer added it to the PATH for new ones)."
        : "Open a new terminal. If that doesn't help, add this line to ~/.zshrc (or your shell's startup file) and open a new terminal: . \"$HOME/.cargo/env\"";
  } else if (cargo !== null) {
    rustupDetail = "Rust is installed without rustup";
    rustupFix =
      "This project needs rustup (it installs the Rust version the project pins). Uninstall the other Rust (e.g. `brew uninstall rust`), then install rustup from https://rustup.rs";
  }
  add("rustup", rustup !== null, true, rustupDetail, rustupFix);
  if (rustup !== null) {
    // In the project, rustup uses the pinned version (`main` installs it first).
    const rustc = facts.run("rustc", ["--version"]);
    const sysroot = facts.run("rustc", ["--print", "sysroot"]);
    const pinned = versionParts(facts.rustChannel);
    const actual = versionParts(rustc);
    // rustup's Rust lives in its `toolchains` folder; any other came first on the PATH.
    const fromRustup = sysroot === null || /[\\/]toolchains[\\/]/.test(sysroot);
    let detail = rustc !== null ? `${rustc} (pinned: ${facts.rustChannel})` : "rustc didn't run";
    let fix = `Run \`rustup toolchain install ${facts.rustChannel}\` (if that fails, \`rustup self update\` first).`;
    if (!fromRustup) {
      detail = `another Rust comes first on your PATH (${sysroot})`;
      fix =
        "Remove the other Rust (e.g. `brew uninstall rust`), or put ~/.cargo/bin before it on your PATH.";
    }
    add(
      "Rust",
      rustc !== null && fromRustup && (!pinned || !actual || atLeast(actual, pinned)),
      true,
      detail,
      fix,
    );
  }

  // The JavaScript packages.
  add(
    "npm packages",
    facts.exists("node_modules/@tauri-apps/cli"),
    true,
    "the app's JavaScript dependencies and the Tauri command line",
    "Run `npm install` in the project folder.",
  );

  // Only to develop.
  const llvmTools =
    rustup !== null &&
    (facts.run("rustup", ["component", "list", "--installed"]) || "").includes("llvm-tools");
  add(
    "cargo-llvm-cov (needed to commit)",
    facts.run("cargo", ["llvm-cov", "--version"]) !== null && llvmTools,
    false,
    "Rust test coverage: `npm run coverage:rust`",
    "In the project folder: `rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --version 0.9.2 --locked`",
  );
  add(
    "GitHub CLI (developing only)",
    facts.run("gh", ["--version"]) !== null,
    false,
    "only to start the installer build from the terminal (`npm run build-installers-on-github`)",
    facts.platform === "darwin"
      ? "`brew install gh`, then `gh auth login`"
      : "Install it from https://cli.github.com, then `gh auth login`",
  );
  add(
    "ffmpeg (developing only)",
    facts.run("ffmpeg", ["-version"]) !== null,
    false,
    "only to make the test audio files again (src-tauri/tests/fixtures/make-fixtures.sh)",
    facts.platform === "darwin"
      ? "`brew install ffmpeg`"
      : facts.platform === "linux"
        ? "`sudo apt install ffmpeg` (or your distribution's package)"
        : "Install ffmpeg from https://ffmpeg.org",
  );
  return list;
}

/**
 * The report to print, and whether everything needed to run is there.
 * `headless`: no desktop to open the app in (Linux without a display, as in
 * CI and agents' containers): ready means ready to build and test.
 */
export function report(list, headless = false) {
  const lines = [];
  let ready = true;
  for (const check of list) {
    const mark = check.ok ? "✓" : check.required ? "✗" : "–";
    lines.push(`${mark} ${check.name}: ${check.detail}`);
    if (!check.ok) {
      lines.push(`    ${check.fix}`);
      if (check.required) ready = false;
    }
  }
  lines.push("");
  let readyText =
    "Ready. Run the app with `npm run tauri dev` (the first build takes a few minutes).";
  if (headless) {
    readyText =
      "Ready to build and test (`npm test`, `npm run test:rust`, `npm run check`). Running the app needs a desktop session.";
  }
  lines.push(
    ready ? readyText : "Not ready: fix the ✗ items above, then run `npm run check-setup` again.",
  );
  return { text: lines.join("\n"), ready };
}

/**
 * The environment for the checks' commands: rustup told not to install the
 * pinned Rust by itself. Otherwise even `rustup --version`, in this folder,
 * would start downloading it, silently and against the checks' time limit;
 * `installPinnedRust` does it instead, showing the progress.
 */
export function probeEnv(env) {
  return Object.assign({}, env, { RUSTUP_AUTO_INSTALL: "0" });
}

/** Runs a command; its trimmed output, or null if it failed, isn't installed, or hangs. */
export function run(command, args) {
  let program = command;
  if (command === "vswhere") {
    const base = process.env["ProgramFiles(x86)"] || "C:\\Program Files (x86)";
    program = join(base, "Microsoft Visual Studio", "Installer", "vswhere.exe");
  }
  const result = spawnSync(program, args, {
    cwd: ROOT,
    encoding: "utf8",
    env: probeEnv(process.env),
    timeout: 60000,
  });
  if (result.error || result.status !== 0) return null;
  const output = (result.stdout || "").trim();
  // vswhere succeeds with no output when nothing matches.
  return command === "vswhere" && output === "" ? null : output;
}

/**
 * The first time, installs the Rust the project pins, showing rustup's
 * progress: it downloads a few hundred MB, and a silent wait looks hung.
 */
function installPinnedRust(channel) {
  if (!channel || run("rustup", ["--version"]) === null) return;
  const installed = run("rustup", ["toolchain", "list"]) || "";
  if (installed.split("\n").some((line) => line.indexOf(channel + "-") === 0)) return;
  console.log(
    `Installing Rust ${channel}, which this project uses (a few minutes, the first time)…`,
  );
  // As rust-toolchain.toml says: the minimal profile (no docs: many small
  // files, slow to unpack on Windows), plus clippy and rustfmt.
  const args = ["toolchain", "install", channel, "--profile", "minimal"];
  spawnSync("rustup", args.concat(["--component", "clippy", "--component", "rustfmt"]), {
    cwd: ROOT,
    stdio: "inherit",
  });
  console.log("");
}

/** `npm run check-setup`: prints the report; exit code 1 if not ready. */
export function main() {
  const pkg = JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8"));
  const toolchain = readFileSync(join(ROOT, "rust-toolchain.toml"), "utf8");
  const match = /channel\s*=\s*"([^"]+)"/.exec(toolchain);
  const channel = match ? match[1] : "";
  installPinnedRust(channel);
  const cargoHome = process.env.CARGO_HOME || join(homedir(), ".cargo");
  const headless =
    process.platform === "linux" && !process.env.DISPLAY && !process.env.WAYLAND_DISPLAY;
  const { text, ready } = report(
    checks({
      platform: process.platform,
      arch: process.arch,
      nodeVersion: process.version,
      nodeNeeded: (pkg.engines && pkg.engines.node) || "",
      rustChannel: channel,
      run,
      exists: (path) => existsSync(join(ROOT, path)),
      rustupInHome: existsSync(
        join(cargoHome, "bin", process.platform === "win32" ? "rustup.exe" : "rustup"),
      ),
      appleSilicon:
        process.platform === "darwin" && run("sysctl", ["-in", "hw.optional.arm64"]) === "1",
    }),
    headless,
  );
  console.log(text);
  process.exitCode = ready ? 0 : 1;
}
