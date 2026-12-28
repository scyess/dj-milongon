// What `npm run build-installer` decides, apart from running anything
// (scripts/build-installer.mjs does that), so it can be tested.

/**
 * The installer this machine can build: `{ bundle, dir, pattern, suffix }`
 * (Tauri's bundle type, its folder under Cargo's `target/`, how to find it
 * there, and the end of its name), or `{ error }`. Each system builds only
 * its own; the pattern also checks the processor it was built for.
 */
export function installerFor(platform, arch) {
  if (platform === "darwin") {
    if (arch !== "arm64") {
      return {
        error:
          "The Mac installer is for Apple Silicon: build it on an Apple Silicon Mac, with the Apple Silicon Node.js.",
      };
    }
    return {
      bundle: "dmg",
      dir: "release/bundle/dmg",
      pattern: /_aarch64\.dmg$/,
      suffix: "mac-27-apple-silicon.dmg",
    };
  }
  if (platform === "win32") {
    return {
      bundle: "nsis",
      dir: "release/bundle/nsis",
      pattern: /_x64-setup\.exe$/,
      suffix: "windows-11-setup.exe",
    };
  }
  if (platform === "linux") {
    if (arch !== "x64") {
      return { error: "The Linux packages are for Intel and AMD processors (x86_64)." };
    }
    // The .deb, the one that matters (Ubuntu, Ubuntu Studio); the workflow
    // also builds the .rpm and the AppImage.
    return {
      bundle: "deb",
      dir: "release/bundle/deb",
      pattern: /_amd64\.deb$/,
      suffix: "linux-x86_64.deb",
    };
  }
  return { error: "Installers can only be built on macOS, Windows or Linux." };
}

/** Whether a version is x.y.z (it goes into a file name and a tag). */
export function isVersion(version) {
  return /^\d+\.\d+\.\d+$/.test(String(version));
}

/** The installer's name, as on the download page: "DJ-Milongon-0.3.1-mac-27-apple-silicon.dmg". */
export function installerName(version, suffix) {
  return `DJ-Milongon-${version}-${suffix}`;
}

/** Where it goes: "installers/0.3.1/" (ignored by Git). */
export function installerFolder(version) {
  return `installers/${version}`;
}

/** New files that can't end up in the app: notes and Claude's files. */
const NOT_IN_THE_APP = [/^docs\//, /^\.claude\//, /^[^/]+\.md$/];

/**
 * The uncommitted changes that would go into the installer, from
 * `git status --porcelain=v1 -z --untracked-files=normal`: NUL-separated,
 * unquoted paths (accents, spaces). Every change to a committed file,
 * staged or not, and every new file but notes (a new file in `public/`,
 * a page, a config can all end up in the app). A rename's entry is
 * followed by its old path, which is skipped.
 */
export function uncommitted(porcelainZ) {
  const fields = porcelainZ.split("\0");
  const changes = [];
  for (let i = 0; i < fields.length; i++) {
    const entry = fields[i];
    if (entry.length < 4) continue;
    const status = entry.slice(0, 2);
    const path = entry.slice(3);
    if (status[0] === "R" || status[0] === "C") i++; // the old path
    if (status === "??" && NOT_IN_THE_APP.some((rule) => rule.test(path))) continue;
    changes.push(path);
  }
  return changes;
}

/** "owner/repo" from a GitHub remote URL (ssh or https), or null. */
export function repoFromUrl(url) {
  const match =
    /^(?:git@github\.com:|https:\/\/github\.com\/|ssh:\/\/git@github\.com\/)([^/]+\/[^/]+?)(?:\.git)?\/?$/.exec(
      url.trim(),
    );
  return match ? match[1] : null;
}

/**
 * What publishing does, given the commit the version's tag points at on
 * GitHub (null: no tag yet) and the commit being published: create the
 * page, add to it, or refuse (a version is never moved to another commit).
 */
export function publishAction(taggedCommit, commit) {
  if (taggedCommit === null) return "create";
  return taggedCommit === commit ? "add" : "refuse";
}

/** The download page's text: each system's installer is added as it's built. */
export function releaseNotes(version, commit) {
  return `Installers for version ${version} (commit ${commit.slice(0, 7)}). On Ubuntu or Ubuntu Studio, the .deb. The Mac and Windows installers aren't signed with a paid certificate, so the first time you open the app your computer warns you: see "Install it" in the README.`;
}
