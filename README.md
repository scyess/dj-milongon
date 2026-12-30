# DJ Milongón

[![Checks](https://github.com/scyess/dj-milongon/actions/workflows/build.yml/badge.svg)](https://github.com/scyess/dj-milongon/actions/workflows/build.yml) (Note that checks can "fail" even if everything is fine because usually GitHub is out of Mac Silicon environments to run the checks on.)

## Welcome to DJ Milongón!

I started this app because as a (very) amateur tango DJ, I couldn't find any tool that really suited my needs. It was either just thin wrappers over playlists whose order was easily messed up by an accidental sort, or gigantic apps for DJs doing things like dynamically blending tracks and adding effects. So I have tried something in the middle: Something that has all the functionality I need, putting the most useful things for building a milonga real time or ahead of time. I have tried to follow the Pareto Principle: focusing 80% the functionality on the 20% things you need to build and run a milonga. Anything else I have also tried to make easy to access, though not as easy.

### What DJ Milongón _Is_

- **A DJ application that makes tango structures first class citizens**, with tandas and cortinas at the center of the interface.
- **A tool that helps you build milongas in advance**, with tandas that are easy to move around. A library of your own tracks that is sortable and filterable by track metadata (genre, orchestra, etc.). You can update the metadata on the tracks to keep your library in line.
- **a tool that helps you build milongas on the fly**, with easy access to a library of complete tandas that you build yourself, ready to go. Color-coded tracks by genre to help you easily see what you're moving. A configurable location for cortinas so you can add them quickly. Built-in preview channel to let you listen to tracks without disturbing the dancers and without having set up any special software or hardware.
- **A built-in tanda display for dancers**, with a built-in dancer-facing display that is configurable enough to make it your own but not so configurable that you need a PhD in DJ Milongón to use it.
- **Settings to help you during a milonga**, with features like switching to dark mode and disabling double-click to play (to avoid accidentally interrupting a tanda!) Automatic cortina fading if you want it, or built-in fading if you want to do it by hand.

### What DJ Milongón _Is Not_

- **It is not a general purpose DJ or playlist app.** This is for Argentine tango milongas, y'all!
- **It does not build milongas for you.** There are plenty of tools out there that will use AI or algorithms to generate a milonga for you. Great, but this tool is for DJs to build their own.
- **It does not force you into a certain format.** T-T-V-T-T-M is great if you want to do that, but this tool makes no assumptions.
- **It does not help you organize your library of 60,000 random tracks you've collected over the years from your tango friends.** There are tools that help you do that, but honestly I'd recommend using AI or a program AI helped you write to organize those. Then once they're in good shape, import them into DJ Milongón and build some tandas!

DJ Milongón is a desktop app for DJing Argentine tango **milongas**:

- Organize your music into **tandas**, with **cortinas** between them.
- Play the milonga on your speakers while previewing tracks on headphones.
- Show the current tanda (orchestra, singer, years, genre and style) on a second screen for the dancers.

It runs on macOS (Apple Silicon, macOS 14.4 or later); Windows support is in progress. For Linux there are packages (Intel and AMD processors): a `.deb` for Ubuntu and Ubuntu Studio (22.04 and later), and an `.rpm` and an AppImage for other distributions; they're new, and still to be checked on a Linux machine. On Linux it also builds and its tests run (for development, and for agents reviewing the code). Built with [Tauri 2](https://tauri.app) (a Rust core) and React + TypeScript.

> Status: early development, built milestone by milestone (see `docs/PLAN.md`). Working so far: drag tracks from Finder into tandas, edit the milonga and its metadata, save and open milongas, play them (with headphone preview and cortina fade), show the tanda on a second screen, and settings (cortina folder, default fade, tag mapping).

## Concepts

| Term        | Meaning in the app                                                                                                                                                                                                                       |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Milonga** | A saved event playlist (one `.milonga` YAML file): tandas, with a cortina slot between each pair                                                                                                                                         |
| **Tanda**   | A set of about 3–4 tracks. Its orchestra, singer, years and genre (Tango/Vals/Milonga) come from the track tags by default and can be overridden; its style (Traditional/Nuevo/Alternative) is chosen per tanda, Traditional by default. |
| **Cortina** | A short interlude between tandas. It plays in full, or the DJ fades it early, followed by 1 second of silence.                                                                                                                           |
| **Display** | A second window for a projector or TV showing the current tanda and its tracks                                                                                                                                                           |

## Install it (if you were given an installer)

The installers aren't signed with a paid Apple or Microsoft certificate, so the first time you open the app, your computer warns you. That's expected.

**macOS** (Apple Silicon, macOS 14.4 or later): open the `.dmg` and drag **DJ Milongón** to **Applications**. Open it once: macOS says "Apple could not verify…" and offers **Done** or **Move to Trash**. Click **Done**, then open **System Settings → Privacy & Security**, scroll down to the message about DJ Milongón, and click **Open Anyway** (soon after, within about an hour). Confirm, and enter your password or use Touch ID. After that it opens normally.

**Windows**: run the installer. If Windows shows "Windows protected your PC", click **More info**, then **Run anyway**. (On a PC with Smart App Control turned on, Windows blocks unsigned apps with no way to run them; it can only be turned off in Windows Security, for good.)

**Linux** (Intel or AMD processor):

- **Ubuntu, Ubuntu Studio** (22.04 or later) and other Debian-based distributions (Linux Mint, Pop!\_OS, Debian 12 or later): the `.deb`. In a terminal, in the folder you downloaded it to: `sudo apt install ./DJ-Milongon-<version>-linux-x86_64.deb` (the `./` matters: it installs the file, and the libraries it needs with it). DJ Milongón is then in the applications menu, under Sound & Video (or Multimedia). To remove it: `sudo apt remove dj-milongon`.
- **Fedora, openSUSE**: the `.rpm`: `sudo dnf install ./DJ-Milongon-<version>-linux-x86_64.rpm` (openSUSE: `sudo zypper install …`).
- **Any other distribution**: the AppImage, one file that runs without installing: `chmod +x DJ-Milongon-<version>-linux-x86_64.AppImage`, then run it. If it says it needs FUSE (`libfuse.so.2`): on Ubuntu 22.04 `sudo apt install libfuse2`; on 24.04 and later, `sudo apt install libfuse2t64`.

The sound goes through ALSA, which PipeWire and PulseAudio serve (as on Ubuntu Studio): the output menus list the devices ALSA does.

## Run it from source

You need a few tools. `npm run check-setup` (step 1 below) checks them all and tells you how to fix anything missing.

|                            | macOS                                                     | Windows                                                                                                                          | Linux (Debian, Ubuntu)                                                       |
| -------------------------- | --------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| C compiler (and libraries) | Xcode Command Line Tools: `xcode-select --install`        | [Build Tools for Visual Studio](https://visualstudio.microsoft.com/visual-cpp-build-tools/), with "Desktop development with C++" | the compiler, WebKitGTK and ALSA: the `apt` line below                       |
| Rust                       | **rustup**, from <https://rustup.rs>                      | **rustup**, from <https://rustup.rs>                                                                                             | **rustup**, from <https://rustup.rs>                                         |
| Node.js                    | 26 or later: `brew install node`, or <https://nodejs.org> | 26 or later, from <https://nodejs.org>                                                                                           | 26 or later, from <https://nodejs.org> (a distribution's own is often older) |
| Git                        | comes with the Command Line Tools                         | <https://git-scm.com>                                                                                                            | `sudo apt install git`                                                       |

On Linux, the libraries (the same ones a Linux installer would need, later; other distributions: the same libraries under their names, listed at <https://v2.tauri.app/start/prerequisites/>, plus ALSA's):

```sh
sudo apt update && sudo apt install -y build-essential pkg-config curl wget file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libdbus-1-dev
```

Use **rustup**, not a Rust from Homebrew: the project pins its Rust version (`rust-toolchain.toml`), and rustup downloads that version (`npm run check-setup` does it, showing the progress). After installing rustup, open a new terminal so `cargo` is found. Leave a few GB of disk free: the first build writes about that much under `src-tauri/target/`.

Then, in a terminal:

```sh
git clone https://github.com/scyess/dj-milongon.git
cd dj-milongon
npm run check-setup    # 1. checks your setup, fetches the pinned Rust, says what's missing
npm install            # 2. the JavaScript packages
npm run tauri dev      # 3. builds and opens the app
```

Run `npm run check-setup` again after fixing anything it lists. The first build takes a few minutes; later ones are quick. Always start the app this way, from the project folder: `cargo run` (in `src-tauri/`) opens an empty window, because the page is served by `npm run tauri dev`.

## For agents and CI (no display needed)

To build the code and run every check and test on a fresh machine (macOS, Windows or Linux), with nothing to click: the prerequisites above, then

```sh
git clone https://github.com/scyess/dj-milongon.git
cd dj-milongon
npm ci                 # the JavaScript packages, exactly as locked (refuses a Node older than 26)
npm run check-setup    # checks the setup, fetches the pinned Rust; exits 1, saying how to fix it, if something's missing
npm test               # the frontend tests, and the scripts' (these also need cargo and git)
npm run test:rust      # the Rust tests: the whole core, on fake audio devices and Tauri's test runtime
npm run lint && npm run lint:rust && npx tsc --noEmit
```

The prerequisites with nothing to answer, on Linux (as root, leave out `sudo`):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y   # rustup, no questions
. "$HOME/.cargo/env"                                                      # cargo on the PATH, in this shell
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.3/install.sh | bash && . "$HOME/.nvm/nvm.sh"
nvm install            # the Node in .nvmrc (run in the project folder)
```

None of these needs a display, a sound card or a signed-in user: the Rust tests use fake audio devices and run the app's commands on Tauri's test runtime (no window). Only running the app itself (`npm run tauri dev`) needs a desktop. `npm run check` runs everything a commit must pass, with coverage (it needs cargo-llvm-cov, below; `CHECK_ALLOW_UNSTAGED=1` lets it run on a working copy with changes). GitHub's "Checks" workflow does all of this on fresh macOS, Windows and Linux machines on every push, following these steps. To measure the file work as each track starts, on a milonga of your own: `cargo run --release --manifest-path src-tauri/Cargo.toml --example measure -- <a .milonga file>`. `CLAUDE.md` describes the architecture; `docs/PLAN.md` the requirements and decisions.

## Develop it

```sh
npm test               # frontend tests (Vitest)
npm run test:rust      # Rust tests
npm run lint           # ESLint
npm run lint:rust      # Clippy
npx tsc --noEmit       # type check
npm run format         # Prettier
npm run coverage       # frontend coverage
npm run coverage:rust  # Rust coverage (needs cargo-llvm-cov, below)
npm run check          # all of the checks a commit must pass (below)
```

**Every commit passes the checks first.** A Git hook, turned on by `npm install` for this project only, runs `npm run check` before each commit, whichever tool makes it: formatting (Prettier and rustfmt), ESLint, the type check, Clippy, both test suites with their coverage minimums, and the TypeScript bindings being committed. If one fails, the commit is refused, with the failure shown. It refuses a commit while something isn't staged (a new file forgotten would pass the checks here and fail on GitHub): stage it, or set it aside with `git stash push --keep-index --include-untracked`. It takes about half a minute, and needs cargo-llvm-cov (below). GitHub's "Checks" run the same checks on every push; `git commit --no-verify` skips the hook, but not those.

**Every commit bumps the version.** Its message needs one line, by itself, saying how: `Version: major`, `Version: minor` or `Version: patch`. The commit must also set the version that gives (in `package.json` and `package-lock.json`). `npm run bump -- minor` (or `patch`, or `major`) sets and stages it. A Git hook, turned on by `npm install` for this project only, refuses a commit that breaks the rule and says why; GitHub checks pushed commits again. For example:

```sh
npm run bump -- patch
git commit -m "Fix the fade time" -m "Version: patch"
```

Undoing and rewriting under the rule:

- **Amending the last commit**: the hook knows it's an amend, and checks against the commit before. To change its bump, `npm run bump -- patch --amend` (counting from the commit before), then amend.
- **Undoing a commit**: `git revert --no-commit <commit>`, then `npm run bump -- patch`, then commit with `Version: patch`. (A plain `git revert` commits without the hook, and puts the version back.)
- **Rebasing, squashing, cherry-picking**: Git doesn't run the hooks for these (merges do get the checks, through `pre-merge-commit`), and each commit after a dropped or moved one conflicts in `package.json`: set each to its bump again (`npm run bump`). GitHub's check catches anything left.
- **Commits made on GitHub's website** have no version line: GitHub's check fails, and the next `git pull --rebase` conflicts. Better avoided.

Only for developing (`npm run check-setup` lists them as optional):

- **cargo-llvm-cov**, for Rust coverage, which every commit's checks need: `rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --version 0.9.2 --locked`, in the project folder.
- **ffmpeg**, only to make the test audio files again (`src-tauri/tests/fixtures/make-fixtures.sh`): `brew install ffmpeg`, or from <https://ffmpeg.org>.
- **rust-src**, for code navigation into Rust's standard library in your editor (rust-analyzer): `rustup component add rust-src`, in the project folder.

The project is developed with [Claude Code](https://claude.com/claude-code): `CLAUDE.md` describes the architecture and conventions, and `docs/PLAN.md` the plan and its decisions. Its hooks (`.claude/hooks/`) format each edited file and, before a commit, check the version was bumped (the Git hook above runs the checks); they need nothing beyond the tools listed here.

## Build the installers

The installers for the current version are built on GitHub, only when asked: on the repository's **Actions** tab, choose **Build installers**, then **Run workflow** (or run `npm run build-installers-on-github`, which needs the [GitHub command line](https://cli.github.com), logged in with `gh auth login`). It builds `main` as it is on GitHub, so push first, and wait for that commit's **Checks** to pass: this doesn't run the tests. About 15 minutes later, the **Releases** page has a page for that version with `DJ-Milongon-<version>-mac-27-apple-silicon.dmg`, `DJ-Milongon-<version>-windows-11-setup.exe` and the Linux packages, `DJ-Milongon-<version>-linux-x86_64.deb`, `.rpm` and `.AppImage` (built on Ubuntu 22.04, so the `.deb` installs there and on every later Ubuntu), which anyone can download. Building a version again (from the same commit) replaces its files. If one system's build fails (GitHub sometimes has no Apple Silicon machine free), the other's installer is still published, and **Re-run failed jobs** on that run adds the missing one later (within a day: the built files are kept that long). Don't cancel a run whose Mac job is waiting for a machine: let it give up, so the other installer is still published. Or add the `.dmg` from your Mac: `npm run build-installer -- --publish`.

To build this machine's installer yourself instead (the `.dmg` on an Apple Silicon Mac, the setup `.exe` on Windows, the `.deb` on Linux; none can build another's):

```sh
npm run build-installer                 # → installers/<version>/DJ-Milongon-<version>-…
npm run build-installer -- --publish    # and put it on the version's download page (needs gh)
```

It builds only committed code, since the installer is labelled with that commit's version (`-- --force` builds anyway, to test), with the packages `package-lock.json` says (else: `npm ci`). On a Mac it checks the app inside is signed. The `installers/` folder isn't committed. `--publish` adds only this system's installer to the page; the other is added by its own `--publish` or the workflow. On Windows, write `node scripts/build-installer.mjs --publish` (PowerShell's npm can drop the `--`, and the option with it).

## Keeping dependencies up to date

Two free checks watch the app's dependencies (the Rust crates in `src-tauri/Cargo.lock` and the npm packages in `package-lock.json`):

- **Dependabot alerts** (repository **Settings** → **Advanced Security**: "Dependency graph" and "Dependabot alerts" on) email you when a security advisory is published for a version the app uses. Leave "Dependabot security updates" off: its automatic pull requests wouldn't carry the version bump every commit needs.
- The **Dependencies** workflow (`.github/workflows/dependencies.yml`) runs on the 1st of each month, and from the **Actions** tab (**Dependencies** → **Run workflow**). It **fails**, and GitHub emails you, when a dependency has a known vulnerability (Rust or npm, of any severity), or a Rust crate has a memory-safety bug ("unsound") or a version withdrawn by its author ("yanked"). Either way, its run's **summary page** lists the newer versions available, and the crates marked "unmaintained" (some come with Tauri; listed only). GitHub pauses the monthly run after 60 days without activity in the repository: the Actions tab offers to enable it again.

To act on it (deliberately, in a normal commit):

```sh
cargo update --manifest-path src-tauri/Cargo.toml -p <crate>    # one Rust crate, within Cargo.toml's versions
                                                                # (two versions of it in Cargo.lock: -p <crate>@<version>)
cargo update --manifest-path src-tauri/Cargo.toml               # or all of them
npm update <package>                                            # one npm package, within package.json's versions
npm audit fix                                                   # a vulnerable package the app doesn't name itself
npm run third-party-licenses                                    # the licenses list must follow (a test checks)
npm run check                                                   # then commit, with a version bump
```

A newer major version (listed by the workflow but outside what `Cargo.toml` or `package.json` allow) means changing the version there first, and reading that package's release notes. `cargo update` stays within what the pinned Rust can build.

## Troubleshooting

- **`npm run tauri dev` opens nothing, or brings the installed DJ Milongón forward**: only one copy of the app runs at a time, and the development build counts as the same app. Quit the installed one first.
- **Getting back an earlier version of a milonga**: each time you save, the version it replaces is kept beside it as `<name>.milonga.previous` (one version back only: the next save replaces it). To go back to it, rename it in Finder or File Explorer to end in `.milonga` and open it.
- **The app crashed, or quit, with unsaved changes**: while a milonga has unsaved changes, the app keeps a copy of them in its own folder (`~/Library/Application Support/com.djmilongon/recovery/` on macOS, `%APPDATA%\com.djmilongon\recovery\` on Windows, `~/.local/share/com.djmilongon/recovery/` on Linux), refreshed a second after each change. If it ends without saving them, the next start asks whether to restore them; nothing is restored without asking. The copy is removed once you save, open or start another milonga, or discard the changes. Changes made in the last second before a crash may be missing.
- **The music stopped when an output's device was unplugged**: with a device chosen in the output's menu (not "System default"), unplugging it pauses that output where it was, and the bar says so. Plug it back in: within about a second the app finds it again (for ten minutes; after that, press ▶), and ▶ plays on from the same place. Or choose another device in the menu. Nothing ever plays through a device you didn't choose. On "System default", macOS moves the sound to the next device by itself.
- **Something went wrong during a milonga**: the app notes problems it couldn't show you at the time in a problem log, `problems.log`, with the date and time (UTC). **Settings → Problem log** says where it is: on macOS `~/Library/Logs/com.djmilongon/`, on Windows `%LOCALAPPDATA%\com.djmilongon\logs\`, on Linux `~/.local/share/com.djmilongon/logs/`. It never names your music files. It stays small: past 1 MB it becomes `problems.old.log`. If a warning appears across the top of the window, it says what to do; restarting the app clears it.
- **`cargo: command not found`** (or `rustup`): open a new terminal after installing rustup. If that doesn't help: on macOS, add `. "$HOME/.cargo/env"` to `~/.zshrc`; on Windows, add `%USERPROFILE%\.cargo\bin` to your `PATH`.
- **`npm doctor` says to use a newer Node or npm**: that's npm's own health check (note: no `run`), which compares with the newest releases. This project's check is `npm run check-setup`; any Node from 26 on is fine.
- **`npm install` fails with "Unsupported engine"**: your Node is older than 26. Install Node 26 or later (see above), then run `npm install` again.
- **Rust errors about the edition, `let` chains, or "requires rustc 1.100"**: the Rust in use isn't rustup's. Run `npm run check-setup`; if it says "Rust is installed without rustup", remove the other Rust (e.g. `brew uninstall rust`) and install rustup.
- **`xcrun: error: invalid active developer path`**: the Xcode Command Line Tools are missing: `xcode-select --install`.
- **The build stops saying you must agree to the Xcode license**: run `sudo xcodebuild -license accept`.
- **"toolchain '1.100' is not installed"**: run `npm run check-setup` (it installs it), or `rustup toolchain install 1.100`.
- **npm warns that it skipped `fsevents`'s install script**: harmless; nothing to do.
- **An empty window, or "could not connect to localhost:1420"**: start the app with `npm run tauri dev` from the project folder, not with `cargo run`. If port 1420 is taken by another program, close it.
- **Linux**: there are packages (see "Install it"); the code builds and its tests run (see "For agents and CI"). If the build stops on `webkit2gtk-4.1` or `alsa` not found by `pkg-config`, install the libraries (the `apt` line in "Run it from source"); `npm run check-setup` checks for them.

## License

Copyright © 2026 Andrew Thalheimer

DJ Milongón is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.

It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public License in [`LICENSE`](LICENSE) for more details.

The app shows the license under **About DJ Milongón** (in the DJ Milongón menu on macOS, the Help menu on Windows).

The display's fonts (Cinzel, Cormorant Garamond, Great Vibes, Josefin Sans, Lobster and Playfair Display, from [Fontsource](https://fontsource.org)) come with the app under the SIL Open Font License 1.1: their notices and license are in [`licenses/fonts.txt`](licenses/fonts.txt), and in the About window. After adding or updating a font, run `npm run font-licenses` (a test checks that file is up to date).

The open-source libraries compiled into the app (Rust crates and JavaScript packages) are listed with their licenses and notices in [`licenses/third-party.txt`](licenses/third-party.txt), also in the About window. After adding or updating a dependency, run `npm run third-party-licenses` (a test checks that file is up to date, and that every library's license is compatible with the GPL).
