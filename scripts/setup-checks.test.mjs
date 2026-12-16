import { spawnSync } from "child_process";
import { readFileSync } from "fs";
import { describe, expect, it } from "vitest";
import {
  atLeast,
  checks,
  LINUX_PACKAGES,
  probeEnv,
  report,
  versionParts,
} from "./setup-checks.mjs";

/** A Mac with everything installed; `overrides` change it. */
function mac(overrides = {}) {
  const outputs = {
    "xcode-select": "/Library/Developer/CommandLineTools",
    rustup: "rustup 1.29.3 (edbc831ce 2026-11-02)",
    "rustup component": "cargo\nllvm-tools-aarch64-apple-darwin\nrustc",
    cargo: "cargo 1.100.1",
    "cargo llvm-cov": "cargo-llvm-cov 0.6.0",
    rustc: "rustc 1.100.1 (20ddd0171 2026-11-25)",
    "rustc --print": "/Users/dj/.rustup/toolchains/1.100-aarch64-apple-darwin",
    ffmpeg: "ffmpeg version 8.0",
    gh: "gh version 2.80.0",
    vswhere: "C:\\BuildTools",
    "pkg-config": "",
    cc: "cc (Ubuntu 13.3.0) 13.3.0",
    ...overrides.outputs,
  };
  return {
    platform: "darwin",
    arch: "arm64",
    nodeVersion: "v26.13.1",
    nodeNeeded: ">=26",
    rustChannel: "1.100",
    run: (command, args) => {
      const sub = `${command} ${args[0]}`;
      const out = sub in outputs ? outputs[sub] : outputs[command];
      return out === undefined ? null : out;
    },
    exists: () => true,
    ...overrides,
  };
}

const named = (list, name) => list.find((check) => check.name === name);

describe("versions", () => {
  it("reads the numbers of a version", () => {
    expect(versionParts("v26.13.1")).toEqual([26, 13, 1]);
    expect(versionParts(">=26")).toEqual([26, 0, 0]);
    expect(versionParts("rustc 1.100.1 (20ddd0171)")).toEqual([1, 100, 1]);
    expect(versionParts("none")).toBeNull();
  });

  it("compares them", () => {
    expect(atLeast([26, 13, 1], [26, 0, 0])).toBe(true);
    expect(atLeast([1, 100, 0], [1, 100, 0])).toBe(true);
    expect(atLeast([22, 12, 0], [26, 0, 0])).toBe(false);
    expect(atLeast([1, 88, 0], [1, 100, 0])).toBe(false);
  });
});

describe("npm run check-setup", () => {
  it("finds a Mac with everything ready", () => {
    const { text, ready } = report(checks(mac()));
    expect(ready).toBe(true);
    expect(text).not.toContain("✗");
    expect(text).toContain("Ready. Run the app with `npm run tauri dev`");
  });

  it("says when Node is too old", () => {
    const node = named(checks(mac({ nodeVersion: "v20.11.0" })), "Node.js");
    expect(node.ok).toBe(false);
    expect(node.fix).toContain("brew install node");
  });

  it("asks for rustup when Rust came from elsewhere, and for anything else missing", () => {
    const list = checks(mac({ outputs: { rustup: undefined, "xcode-select": undefined } }));
    expect(named(list, "rustup").detail).toBe("Rust is installed without rustup");
    expect(named(list, "rustup").fix).toContain("brew uninstall rust");
    expect(named(list, "Xcode Command Line Tools").fix).toContain("xcode-select --install");
    // Rust's version can't be checked without rustup.
    expect(named(list, "Rust")).toBeUndefined();

    const none = checks(mac({ outputs: { rustup: undefined, cargo: undefined } }));
    expect(named(none, "rustup").fix).toContain("https://rustup.rs");
  });

  it("recognises rustup installed but not on the PATH", () => {
    const offPath = { rustupInHome: true, outputs: { rustup: undefined, cargo: undefined } };
    const onMac = named(checks(mac(offPath)), "rustup");
    expect(onMac.ok).toBe(false);
    expect(onMac.detail).toBe("installed in ~/.cargo/bin, but not on your PATH");
    expect(onMac.fix).toContain('. "$HOME/.cargo/env"');
    const onWindows = named(checks(mac({ ...offPath, platform: "win32" })), "rustup");
    expect(onWindows.fix).toBe(
      "Open a new terminal (the installer added it to the PATH for new ones).",
    );
  });

  it("says when the pinned Rust isn't there, or is older", () => {
    expect(named(checks(mac({ outputs: { rustc: undefined } })), "Rust").ok).toBe(false);
    const old = named(checks(mac({ outputs: { rustc: "rustc 1.88.0" } })), "Rust");
    expect(old.ok).toBe(false);
    expect(old.fix).toContain("rustup toolchain install 1.100");
    const newer = named(checks(mac({ outputs: { rustc: "rustc 1.101.0" } })), "Rust");
    expect(newer.ok).toBe(true);
  });

  it("says when another Rust (Homebrew's) comes first on the PATH", () => {
    const brew = named(
      checks(mac({ outputs: { "rustc --print": "/opt/homebrew/Cellar/rust/1.100.0" } })),
      "Rust",
    );
    expect(brew.ok).toBe(false);
    expect(brew.detail).toContain("another Rust comes first on your PATH");
    expect(brew.fix).toContain("brew uninstall rust");
    const windows = checks(
      mac({
        platform: "win32",
        outputs: {
          "rustc --print": "C:\\Users\\dj\\.rustup\\toolchains\\1.100-x86_64-pc-windows-msvc",
        },
      }),
    );
    expect(named(windows, "Rust").ok).toBe(true);
  });

  it("tells an Intel build of Node on an Apple Silicon Mac apart from an Intel Mac", () => {
    const rosetta = named(checks(mac({ arch: "x64", appleSilicon: true })), "Apple Silicon Mac");
    expect(rosetta.detail).toContain("this Node is the Intel build");
    expect(rosetta.fix).toContain("Apple Silicon Node.js");
    expect(rosetta.required).toBe(false);
  });

  it("asks for `npm install` before the packages are there", () => {
    const { text, ready } = report(checks(mac({ exists: () => false })));
    expect(ready).toBe(false);
    expect(text).toContain("✗ npm packages");
    expect(text).toContain("Run `npm install`");
  });

  it("only mentions the tools for developing, and an Intel Mac", () => {
    const list = checks(
      mac({ arch: "x64", outputs: { ffmpeg: undefined, "rustup component": "cargo" } }),
    );
    const { text, ready } = report(list);
    expect(ready).toBe(true);
    expect(text).toContain("– Apple Silicon Mac: x64");
    expect(text).toContain("– ffmpeg (developing only)");
    const noGh = report(checks(mac({ outputs: { gh: undefined } })));
    expect(noGh.ready).toBe(true);
    expect(noGh.text).toContain("– GitHub CLI (developing only)");
    expect(text).toContain("– cargo-llvm-cov (needed to commit)");
  });

  it("checks Windows for the Visual Studio build tools", () => {
    const ready = checks(mac({ platform: "win32", arch: "x64" }));
    expect(named(ready, "Visual Studio C++ Build Tools").ok).toBe(true);
    expect(named(ready, "Xcode Command Line Tools")).toBeUndefined();
    const missing = checks(mac({ platform: "win32", outputs: { vswhere: undefined } }));
    expect(named(missing, "Visual Studio C++ Build Tools").fix).toContain(
      "Desktop development with C++",
    );
    expect(named(missing, "Node.js").fix).not.toContain("brew");
  });

  it("checks Linux for the libraries it builds with, and says how to get them", () => {
    const asked = [];
    const machine = mac({ platform: "linux", arch: "x64" });
    const run = machine.run;
    machine.run = (command, args) => {
      asked.push([command, ...args].join(" "));
      return run(command, args);
    };
    const ready = checks(machine);
    expect(named(ready, "Linux build libraries").ok).toBe(true);
    expect(asked).toContain("pkg-config --exists webkit2gtk-4.1 alsa dbus-1");
    expect(asked).toContain("cc --version");
    expect(report(ready).ready).toBe(true);
    expect(named(ready, "ffmpeg (developing only)").fix).toContain("apt install ffmpeg");
    expect(named(ready, "Node.js").fix).toContain("often older");
    // No C compiler: not ready either.
    const noCompiler = checks(mac({ platform: "linux", outputs: { cc: undefined } }));
    expect(named(noCompiler, "Linux build libraries").ok).toBe(false);
    const missing = report(
      checks(mac({ platform: "linux", arch: "x64", outputs: { "pkg-config": undefined } })),
    );
    expect(missing.ready).toBe(false);
    expect(missing.text).toContain("sudo apt update && sudo apt install -y build-essential");
    expect(missing.text).toContain("libwebkit2gtk-4.1-dev");
    expect(missing.text).toContain("libasound2-dev");
  });

  it("asks for the same Linux packages as the README", () => {
    const readme = readFileSync("README.md", "utf8");
    expect(readme).toContain(`sudo apt update && sudo apt install -y ${LINUX_PACKAGES.join(" ")}`);
  });

  it("says what's ready on a machine with no desktop: building and testing", () => {
    const ready = checks(mac({ platform: "linux", arch: "x64" }));
    expect(report(ready, true).text).toContain("Ready to build and test");
    expect(report(ready, true).text).not.toContain("npm run tauri dev");
    expect(report(ready).text).toContain("npm run tauri dev");
  });

  it("says plainly which systems are supported", () => {
    const { text, ready } = report(checks(mac({ platform: "freebsd" })));
    expect(ready).toBe(false);
    expect(text).toContain("Only macOS, Windows and Linux are supported");
  });
});

describe("the check-setup command", () => {
  it("never lets rustup install anything while checking", () => {
    const env = probeEnv({ PATH: "/bin", RUSTUP_AUTO_INSTALL: "1" });
    expect(env).toEqual({ PATH: "/bin", RUSTUP_AUTO_INSTALL: "0" });
  });

  // Starts a dozen programs: slow on Windows machines, so a longer time limit.
  it("runs and reports, whatever this machine has", { timeout: 30000 }, () => {
    const result = spawnSync(process.execPath, ["scripts/check-setup.mjs"], { encoding: "utf8" });
    expect(result.stdout).toMatch(/^[✓✗] Node\.js: /m);
    expect(result.stdout).toMatch(/^(Ready|Not ready)/m);
  });

  it("keeps the app's version in package.json only", () => {
    const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
    expect(conf.version).toBe("../package.json");
    expect(readFileSync("src-tauri/Cargo.toml", "utf8")).not.toMatch(/^version\s*=/m);
    expect(JSON.parse(readFileSync("package.json", "utf8")).version).toMatch(/^\d+\.\d+\.\d+$/);
  });

  it("pins the same Rust in rust-toolchain.toml and Cargo.toml", () => {
    const channel = /channel\s*=\s*"([^"]+)"/.exec(readFileSync("rust-toolchain.toml", "utf8"));
    const minimum = /rust-version\s*=\s*"([^"]+)"/.exec(
      readFileSync("src-tauri/Cargo.toml", "utf8"),
    );
    expect(minimum?.[1]).toBe(channel?.[1]);
  });
});
