# Vibe Check: DJ Milongon - Implementation Guide

## 1. Instructions for the implementing LLM

This document is self-contained for the work: the checklist, specialized prompts, and acceptance
criteria carry everything needed to fix the system, so implementation does not depend on reading the
associated Vibe Check report. The report remains the customer-facing record of the findings and is a
useful reference for verifying finding IDs and severities. Implement the work in the checklist,
using the specialized prompts for detailed instructions and acceptance criteria. Do not merely
describe what should be changed.

### Recommended skills and tools

Use the following skills when available and appropriate. Follow their actual installed instructions;
do not assume that a named skill exists or install an untrusted skill automatically.

| Skill or capability | Purpose |
|---|---|
| Caveman | Keep routine communication concise. Retain all technical detail, warnings, and verification results. |
| Ponytail | Favor the smallest complete correction. No speculative abstraction, new frameworks, or plugins the project does not need. |
| gh-stack or an equivalent stack tool | Keep independently verifiable corrections in separate branches so the owner can review and merge each alone. The project commits directly to `main` today; ask before changing that habit. |
| dry-refactoring or an equivalent duplication check | Confirm the duplication behind MAINT-01 and verify the consolidation. |
| The project's own test commands, used red-green-refactor | Write and run a failing test first, then the smallest passing change, then refactor. |

### How to work

- **Project first:** inspect the structure, manifests and lockfiles, build and test configuration, and
  the conventions written in `CLAUDE.md` and `docs/PLAN.md` before implementing. Use the stack the
  project already uses. Do not introduce a new framework, plugin, generator, or dependency unless the
  task requires it and existing mechanisms were checked first.
- **Verify first:** verify each finding against the checked-out revision before fixing it. Repository
  contents change; the citations below are from the evaluated revision and may have moved.
- **Evidence before claims:** establish the current behavior and how it will be verified. For each
  behavioral change, write and run a failing test before implementing it, then run the same test after
  the change. If a task must proceed without red-green-refactor, state why before making changes.
- **Verify against the original risk:** passing new or existing tests is not proof that the finding is
  corrected. Confirm the observable outcome described in this guide's completion criteria.
- **Stay in scope:** implement only findings assigned to the current phase unless the owner authorizes
  more. Record unrelated defects as follow-ups instead of fixing them silently.
- **Check your own work:** after each task, review the diff and the recorded results as an adversarial
  reviewer would. Look for regressions, bypasses, misleading assertions, and missing updates to the
  project's own documentation and rules.
- **Report accurately:** state what passed, failed, or was not run, including checks that could not be
  executed in the environment.

### Engineering requirements

- Follow the project's stated rules, which are binding on this work: no `unwrap()` or `expect()`
  outside tests and `main`/`run`; Rust modules colocate their tests; TypeScript tests sit beside the
  file they cover; `rustfmt` and `prettier` formatting must pass; `cargo clippy -D warnings`,
  `npx eslint .` and `npx tsc --noEmit` must stay clean.
- ts-rs generated bindings under `src/ipc/bindings/` are committed. Any Rust change to a command
  signature or to a serialized type must regenerate them through `npm run test:rust` and commit them
  with the change.
- Keep the documented lock order `session, player, preview, outputs, settings, display` when touching
  code that takes more than one lock, and keep the UI import rule: `src/milonga/` may use
  `src/player/`, never the reverse.
- Update module header comments when a module's responsibility changes. The project documents rejected
  alternatives in `docs/PLAN.md`; when a task changes a documented decision, add a dated entry there.
- Use synthetic data for new tests and fixtures. Do not copy the owner's real set lists, music files
  or settings into tests, repositories, prompts or external services. Extend the existing generated
  fixture script rather than adding real audio files.
- Inspect the working tree and preserve anything already in progress. Work on a separate branch or
  worktree where available. Make small coherent commits following repository conventions. Do not push,
  merge, deploy, tag, or change the GitHub repository's settings without explicit authorization.
- Protect secrets. The application stores no credentials today; do not add any, and do not print the
  owner's device names or library paths into logs, tests or commits.
- Evaluate the save-path and logging changes for data loss, compatibility, and recovery risk before
  implementing them. Both touch files the operator relies on during an event.
- Vibe Check, Please. does not assess compliance with laws, regulations, contractual requirements, or
  adherence to standards and frameworks. Implement the specific technical corrections in this guide;
  do not expand the task into compliance or certification work.

## 2. Implementation checklist

### Project context

| Item | Details |
|---|---|
| System | DJ Milongon, a Tauri 2 desktop application (Rust core, React 19 + TypeScript interface) that one operator uses to run the music for an Argentine tango event, with a second display window and headphone preview. |
| Source report | Vibe Check: DJ Milongon, 8 December 2026. Twelve open findings: REL-01 (Medium), SEC-01, REL-02, DATA-04, REL-03, TEST-01, TEST-02, TEST-03, MAINT-01, MAINT-02, DOC-01, DOC-02 (all Low). |
| Implementation scope | The whole repository: `src-tauri/` (Rust core, Tauri configuration, capabilities), `src/` (interface, generated bindings), `.claude/` (existing check hook), build and CI configuration. The owner's machine, music library and set lists are out of scope. |
| Starting revision | Report baseline: `main` at `de79837f3d551141e4f1c2031acbc95fe77010a8` (22 commits, clean tree). Verify the current revision and working-tree state before starting; later work has already landed on this branch. |
| Development and test commands | `npm ci`; `npx tsc --noEmit`; `npx vitest run`; `npm run coverage`; `npx eslint .`; `npx prettier --check .`; `npm run test:rust`; `npm run lint:rust`; `cargo fmt --manifest-path src-tauri/Cargo.toml --check`; `npm run tauri dev` and `npm run tauri build`. Both Rust commands need the host's GLib/GObject development libraries: they fail on Linux without them, and the application is built for macOS. |
| Constraints | macOS is the current target; Windows support is planned, not built. No network features and no telemetry are deliberate product properties - do not add a network call. The interface never mutates the model; commands return a full snapshot. Coverage gates: Rust 95 percent lines with named exclusions; frontend lines 90 / functions 90 / branches 85 / statements 90. |
| Release blockers | Not blocking continued personal use. Before wider use or sharing: REL-01, REL-02, TEST-01, TEST-02 must be complete, and INV-01 (the Rust suite running somewhere other than the owner's machine) must have a result. |

### Phase 0 - Establish the baseline

- [ ] Read the Vibe Check report, this guide, `CLAUDE.md`, `README.md` and `docs/PLAN.md` in full.
- [ ] Record the current revision, branch, and working-tree status. Note any work already in progress
  and leave it intact.
- [ ] Re-verify the findings against the checked-out revision. In particular confirm that the
  deck-event handler still discards its result, that the settings struct still has three fields, and
  that the coverage exclusions still list the command, library and entry-point files. Record any
  finding already corrected by later work.
- [ ] Establish a recoverable working state on a new branch. Confirm the toolchain available locally
  and note whether the Rust suite can actually build here; if it cannot, record that as a baseline
  limitation, not a failure.
- [ ] Run the baseline commands listed in the project context table and record every result,
  including checks that could not run.
- [ ] Confirm the sequence below. The owner's planned milestone 7 work overlaps IMP-09; agree who does
  that item before starting.

### Phase 1 - Make an event diagnosable (REL-01)

- [ ] **IMP-01 - Give the application a durable record of its own failures, and stop discarding errors
  in the playback event handling**
  - Findings: REL-01
  - Prerequisites: none
  - Prompt: P-01
  - Completion criteria: a dated entry naming the operation and reason appears in a file in the
    application's data directory for a forced failure inside the deck-event handler; the frontend
    shows an on-screen note when playback bookkeeping falls behind; a test asserts the record is
    written; `cargo clippy -D warnings` and the Rust coverage gate still pass.

### Phase 2 - Give the operator's data a way back and a guard (REL-02, DATA-04)

- [ ] **IMP-02 - Keep a recoverable copy of set-list work: a previous version on save, and a recovery
  copy of unsaved edits**
  - Findings: REL-02
  - Prerequisites: none
  - Prompt: P-02
  - Completion criteria: saving the same file twice leaves the earlier version retrievable; quitting
    with unsaved changes and restarting offers to recover the edits, or states plainly that they were
    lost; a test saves twice and asserts the previous version still exists; existing atomic-save
    behavior and its tests are unchanged.
- [ ] **IMP-11 - Make the music-file write-back crash-safe: write a temporary copy and rename it
  over the original**
  - Findings: DATA-04
  - Prerequisites: none
  - Prompt: P-10
  - Completion criteria: a write-back whose save fails partway leaves the original audio file
    unchanged, proven by a test that forces the failure; a successful write still verifies by
    re-reading and still keeps overrides the file's tags cannot express; every existing write-back
    test (written fields, cover art, custom fields, refusals) passes unchanged; no temporary copy
    is left beside the operator's files on failure.
- [ ] **EXT-01 - Confirm the owner's own copy arrangements**
  - Reference: REL-02, REL-03, DATA-04
  - Responsible party: the owner
  - Completion criteria: a written answer naming any off-account copy of the repository and whether
    the folder holding `.milonga` files and the music collection folder are covered by an
    operating-system backup.
  - Prerequisite for: closing REL-02 and DATA-04 in a later evaluation, not for IMP-02 or IMP-11.

### Phase 3 - Make verification impossible to bypass (TEST-01, REL-03)

- [ ] **IMP-03 - Move the check gate into the repository and add one automated build**
  - Findings: TEST-01, REL-03
  - Prerequisites: a local environment where the Rust suite builds, or IMP-03's CI step runs it
    instead
  - Prompt: P-03
  - Completion criteria: committing a change that fails a test is refused when made directly with
    `git commit`, from any tool; an automated build on the hosted repository runs formatting, linting,
    the type check, both test suites and both coverage gates on a pushed commit and reports its
    toolchain versions; the toolchain is recorded in files the tooling reads.
- [ ] **INV-01 - Establish that the Rust suite passes at the current revision, and scan Rust
  dependencies**
  - Reference: TEST-01 evidence gap; REL-03; the report's Testing and Security open questions
  - Prompt: P-INV01
  - Completion criteria: the output of `npm run test:rust` and `npm run lint:rust` at the current
    revision, and the output of a dependency advisory and currency check for the Rust crates.

### Phase 4 - Cover the join between the two halves (TEST-02, TEST-03)

- [ ] **IMP-04 - Add a test layer that exercises the real command and event surface**
  - Findings: TEST-02
  - Prerequisites: IMP-03, so the new layer runs on every commit
  - Prompt: P-04
  - Completion criteria: tests exercise the file, edit, playback, preview and display commands through
    the real registration, asserting the returned shapes, the events that follow, and the refusal of
    invalid actions; the command and library files are removed from the Rust coverage exclusion list
    and the 95 percent gate still passes.
- [ ] **IMP-05 - Make a mismatch between generated bindings and the core a failure**
  - Findings: TEST-03
  - Prerequisites: IMP-03
  - Prompt: P-05
  - Completion criteria: changing a serialized Rust type without regenerating `src/ipc/bindings/` makes
    the check routine fail with a message naming the file; regenerating and committing makes it pass.

### Phase 5 - Keep one copy of the editing rules (MAINT-01)

- [ ] **IMP-06 - Remove the duplicated cortina-slot and position rules, or bind both copies to a parity
  test**
  - Findings: MAINT-01
  - Prerequisites: IMP-04 makes the choice between the two options; both are acceptable
  - Prompt: P-06
  - Completion criteria: either the interface no longer calculates positions after an edit and uses a
    value returned by the core, or a test drives the same remove and move sequences through both
    implementations and fails when they disagree. Either way a deliberate one-sided change to a
    removal rule must cause a failure.

### Phase 6 - Correct the entry documents (DOC-01, DOC-02)

- [ ] **IMP-07 - Bring `CLAUDE.md` back in step with the code**
  - Findings: DOC-01, DOC-02
  - Prerequisites: none
  - Prompt: P-07
  - Completion criteria: every present-tense statement in `CLAUDE.md` describes code that exists at the
    revision; the coverage sentence matches `package.json` and `vitest.config.ts` or points at them.

### Phase 7 - Harden the window boundary (SEC-01)

- [ ] **IMP-09 - Restrict each window to the actions it needs and set a content policy**
  - Findings: SEC-01
  - Prerequisites: coordination with the owner's planned milestone 7 work, which already covers this
  - Prompt: P-09
  - Completion criteria: the display window cannot call any milonga, playback, preview, file or tag
    command; both windows have a content policy that blocks script and media from outside the
    application bundle; a test asserts the rejection; the second screen still works.

### Phase 8 - Performance evidence, then an optional move (MAINT-02)

- [ ] **INV-02 - Measure the file work on the real-time path**
  - Reference: MAINT-02
  - Prompt: P-INV02
  - Completion criteria: recorded timings for file open, decode start and silence measurement on an
    internal, an external and a network volume with a realistic set list, plus the response time of a
    simple editing action during the same playback.
- [ ] **IMP-08 - Move the file reading off the lock-holding path, if the measurements justify it**
  - Findings: MAINT-02
  - Prerequisites: INV-02 shows a meaningful cost; otherwise this task is deferred with that evidence
  - Prompt: P-08
  - Completion criteria: the same measurement repeated with the interface responsive throughout, and
    no change in audible gap behavior.

### Open questions and external actions

- [ ] **INV-03 - Establish the playback behaviors that were only reasoned about**
  - Reference: the report's Correctness and Reliability open questions: the device disappearing
    mid-playback, the gap measured after the playing item is removed, and tag write-back for a file
    that appears twice in one set list.
  - Prompt: P-INV03
  - Completion criteria: each question is either reproduced with a description of the observed
    behavior, or ruled out, on the owner's machine with real audio output.
- [ ] **INV-04 - Test the set-list reader against a deliberately hostile file**
  - Reference: the report's Security open question about the YAML parser.
  - Prompt: P-INV04
  - Completion criteria: a test feeds a crafted set-list file to the loader and records the observed
    result under a time and memory guard; if it fails badly, a corrective task is proposed.
- [ ] **EXT-02 - Review dependency updates on a schedule rather than at upgrade time**
  - Reference: the report's ongoing practices; REL-03, TEST-01
  - Responsible party: the owner
  - Completion criteria: a recorded check (for example monthly) of the frontend and Rust dependency
    currency and advisories, with any update made deliberately.

### Final phase - Review and verification

- [ ] Recheck each implemented task against its specialized prompt, the original finding, and the
  expected verification result in the report.
- [ ] Run the full baseline command set again and compare with the Phase 0 results. Investigate every
  newly failing check. Confirm both coverage gates still pass and that nothing was weakened to make
  them pass.
- [ ] Review the complete change set using prompt REVIEW-01. The implementing LLM addresses any new
  issues within the authorized scope and reruns affected checks; a delegated reviewer only reports
  findings.
- [ ] Verify that `README.md`, `CLAUDE.md` and `docs/PLAN.md` describe the new behavior, that any
  changed decision has a dated entry in the decision log, and that no unrelated change or sensitive
  path was introduced.
- [ ] Complete Section 4. Identify outstanding risks, external actions, and release prerequisites by
  the original finding IDs.

### Checklist execution rules

Work through tasks in dependency order. For each task, establish the current behavior, implement the
necessary change, verify the outcome, and record the results before marking it complete. If a
prerequisite is blocked, continue with independent authorized work where safe. IMP-01, IMP-02, IMP-03
and IMP-07 are independent of one another and can be done in any order or in parallel branches.

Mark a checkbox complete only when its completion criteria have been demonstrated. If work is
partially complete, blocked, deferred, or already satisfied, record its actual status and supporting
evidence. Never claim that a finding is fixed because code was edited or a test was written but not
successfully executed. A documented external procedure is not evidence that it has been performed.
The Rust-side acceptance criteria for IMP-01, IMP-04, IMP-05, IMP-06 and IMP-09 cannot be demonstrated
on a machine that cannot build the core; say so rather than reporting them as passing.

## 3. Specialized prompts

Use the prompt associated with each checklist task. These prompts supplement the common instructions
in Section 1 and must be interpreted in the context of the actual system. They are usable individually
in a new coding session when supplied with this guide, the repository, and the cited report evidence.

### P-01 - Record the application's own failures durably (REL-01)

```text
Address REL-01 (nothing is recorded when an unexpected failure happens, and one error path is
discarded silently) in the Rust core of DJ Milongon.

Problem and context:
The application plays uninterrupted music for a live event and is operated by one person in a
darkened room. Failures that do not reach the screen leave no trace. Three properties must be
preserved while fixing this: music must not be interrupted by the act of reporting, no network
dependency may be introduced (the application has no network features by design), and the existing
graceful handling of anticipated failures (device fallback, skip-with-notice, refusal of unsafe
device changes) must not change.

Starting evidence (verify against the current revision):
- src-tauri/src/commands.rs: the two long-running deck-event threads start around lines 350-377. The
  closure handling each event returns a Result whose value is discarded, so a lock or display-feed
  failure inside the handler drops that event with no message.
- Console-only reporting through eprintln! at roughly commands.rs:339, 532, 612, 651, 679, 724. The
  console is not visible when the application is launched from the desktop.
- No logging dependency and no panic hook anywhere in src-tauri. Cargo.toml sets panic = "abort" for
  the release profile.
- src-tauri/src/settings.rs already resolves the application config directory and can be reused to
  locate the application data directory.

Required outcome:
1. A dated, plain-text record of application problems exists in the application's own data directory,
   findable without a terminal, and stays small (bounded size or rotation).
2. Every failure currently discarded or console-only produces such a record, including failures
   inside the deck-event handler.
3. When a deck-event thread ends, that fact is recorded rather than passing unnoticed.
4. The interface shows a plain on-screen note when the application detects that its playback
   bookkeeping has stopped following the audio, so the operator can act during an event.
5. A test demonstrates the record is written for a failing handler.

Implementation instructions:
Prefer the smallest complete mechanism. A small first-party writer (append, rotate when the file
exceeds a fixed small size) is acceptable and keeps the dependency count unchanged; use an external
logging crate only if the project already has a reason to. Write failures where they are detected, not
from a central panic site. Do not write the operator's track paths into the record by default: name
the operation and a short reason. Do not log per-event or per-position traffic, which would write
continuously during playback. Keep the write off the audio path: it must not block the deck and must
not hold a session lock while doing file input/output. Add the on-screen note as a field on the
existing playback view payload rather than inventing a new channel. Keep the no-unwrap and no-expect
rule.

Verification:
RED first: a Rust test that forces the failing path (a failing display feed or an injected handler
error) and asserts that a dated line naming the operation appears in the log file used by that test.
Confirm it fails for the expected reason before implementing. Then:
- npm run test:rust, npm run lint:rust, and cargo fmt --manifest-path src-tauri/Cargo.toml --check are
  all clean.
- npm run coverage: the Rust 95 percent lines gate still passes with the new module included.
- Manual: start the application, force the failure, confirm the record appears in the application data
  directory with the expected entry, and confirm the interface showed a note.
- Confirm the record stays bounded after a simulated long session with many events.

Dependencies and boundaries:
No prerequisite. Do not change playback semantics, the display event protocol, or the settings file
format in this task. Do not add remote error reporting.

Deliverable:
Changed files, the RED and GREEN test evidence, the forced-failure walkthrough, and the status of
REL-01 against the criteria above.
```

### P-02 - Give set-list work a way back (REL-02)

```text
Address REL-02 (a saved set list has no earlier version, and unsaved work has no recovery point) in
DJ Milongon.

Problem and context:
The operator's set list is a single YAML file. Saving renames a temporary file over the target, which
protects the previous version from a crash during the write and then discards it. Nothing keeps a copy
of work in progress. Intended behavior to preserve: saves stay atomic and crash-safe, files written by
a newer schema version are still refused, and the save and close flows keep their existing
confirmations.

Starting evidence (verify against the current revision):
- src-tauri/src/milonga/file.rs: the save path writes a hidden temporary file, flushes it, renames it
  over the target, and removes the temporary file on failure. Existing tests cover that behavior.
- src/milonga/milongaStore.ts holds the dirty flag and the save action; src/App.tsx holds the
  unsaved-changes confirmation.
- No autosave, version-keeping or recovery behavior exists anywhere in the tree.

Required outcome:
1. After saving the same file twice with different content, the earlier version is retrievable.
2. Work in progress has a recovery copy, and after an unclean quit the application either offers to
   restore it or plainly states that the unsaved edits are gone.
3. The project's documentation states which copies exist and how far back they go.

Implementation instructions:
Choose the smallest mechanism that meets both outcomes and record the choice with a date in the
decision log in docs/PLAN.md. Two acceptable forms: keep one previous-version file beside the set list
on each save, or keep a recovery copy of unsaved edits in the application data directory and offer it
on next start. Do not build a version browser, a diff view, or a multi-version history. Keep recovery
copies in the application's own directory rather than beside the operator's files unless the owner asks
otherwise. Make sure the mechanism cannot resurrect a set list the operator deliberately deleted, and
that it does not weaken the newer-schema refusal. Reuse the existing atomic-write helper instead of
duplicating it.

Verification:
RED first: a Rust test that saves the same path twice with different content and asserts the earlier
content is still retrievable; confirm it fails before implementing. Then:
- The existing atomic-save and schema-migration tests still pass unchanged.
- Manual: quit with unsaved changes, restart, and confirm the recovery offer or the plain statement.
- Manual: confirm deleting a set list does not silently bring it back through the recovery path.
- npm run coverage and npm run test:rust still pass.

Dependencies and boundaries:
No prerequisite. EXT-01 (the owner's own backup arrangements) runs in parallel and does not remove the
need for this work. Do not change the on-disk schema version in this task.

Deliverable:
Changed files, RED and GREEN evidence, the manual walkthrough, the decision-log entry, and the status
of REL-02.
```

### P-03 - Put verification where it cannot be bypassed (TEST-01, REL-03)

```text
Address TEST-01 (the full check routine runs only inside one development assistant) and REL-03 (the
toolchain is pinned only in prose and nothing builds the committed code) in DJ Milongon.

Problem and context:
The complete gate exists and is correct: formatting, clippy, eslint, the type check, both test suites
and both coverage gates. It is enforced only by an assistant hook (.claude/settings.json plus
.claude/hooks/pre-commit-check.sh) that fires when that assistant is about to run git commit. Changes
committed any other way reach the branch the operator builds and takes to an event, unchecked. Nothing
builds the committed code automatically, and no file records the toolchain versions the project builds
with.

Starting evidence (verify against the current revision):
- .claude/hooks/pre-commit-check.sh runs the formatting check, clippy -D warnings, eslint and the type
  check, requires cargo-llvm-cov, then runs both coverage suites, and exits 2 to block the commit.
- README.md states the tool requirements in prose. There is no rust-toolchain file and no engines
  field in package.json.
- No .github directory and no other continuous-integration configuration exists. package-lock.json and
  src-tauri/Cargo.lock are committed.

Required outcome:
1. The same commands run on every commit, whatever tool made it, and a failing check blocks the commit.
2. One automated build installs from the committed lockfiles and runs the same checks on pushed
   commits, reporting its toolchain versions.
3. The toolchain the project builds with is recorded in the form the tooling reads.

Implementation instructions:
Reuse the existing script's command list rather than writing a new one. Move it to a location that both
the git hook and the automated build call, and keep a versioned hook in the repository (a committed
hooks directory wired through core.hooksPath, or a small documented setup step). Keep the assistant
hook until the repository-level equivalent is demonstrated. For the automated build, one workflow that
installs system dependencies, restores from the lockfiles and runs that script is enough; the Rust
suite needs the host's GLib and GObject development packages, so name them explicitly. Record the Rust
and Node versions the project is known to build with. Do not add a Windows build unless the owner asks.

Verification:
- Make a change that fails one frontend test and commit it directly with git commit: the commit must be
  refused. Revert the failing change and confirm the commit then succeeds.
- Make a change that fails a Rust test and confirm the automated build for that branch reports it
  without the owner's machine being involved.
- Confirm the automated build output names the toolchain versions and both coverage gate results.
- Confirm the generated-binding regeneration and comparison step from P-05 is part of the same script.

Dependencies and boundaries:
Enabling a hosted workflow on the owner's GitHub account requires the owner's explicit authorization. If
it is not granted, deliver the versioned hook and the workflow file and record the build as blocked. Do
not change what the checks test in this task.

Deliverable:
Changed files, the refused-commit demonstration, the automated build result or the authorization
blocker, and the status of TEST-01 and REL-03.
```

### P-04 - Cover the join between the interface and the core (TEST-02)

```text
Address TEST-02 (no automated test exercises the bridge between the interface and the core logic) in
DJ Milongon.

Problem and context:
The interface calls the core through registered commands and receives events back. Core tests call the
logic directly; interface tests replace the bridge with a mock and hand-written payloads. The file that
carries the bridge - the command list, argument naming, event emission and the deck-event threads - is
also excluded from the Rust coverage gate. A rename, a misnamed argument or a forgotten emit compiles,
passes every check, and fails only in use. Preserve: the full-snapshot-per-command design, the event
targeting that sends display events only to the display window, and the existing mock-based interface
tests, which should keep working.

Starting evidence (verify against the current revision):
- src-tauri/src/commands.rs holds every command, the event emission and the deck-event threads.
  src-tauri/src/lib.rs registers the commands in a generate_handler! list.
- package.json sets the Rust coverage gate with an exclusion list that removes main.rs, lib.rs and
  commands.rs (among others).
- The evaluation confirmed the wiring matches at the report baseline by name-by-name comparison
  (commands defined, registered, and invoked in src/ipc: 24 each, both directions).

Required outcome:
1. Tests exercise the real command surface end to end inside the core: the file, edit, playback,
   preview and display commands, asserting the returned shapes, the events that follow, and the
   refusal of invalid actions.
2. The command and library files come back inside the coverage gate, and the gate still passes.
3. A deliberate rename or removal of a command in the interface's call list cannot pass unnoticed: the
   new layer, or a check that compares the three lists, fails.

Implementation instructions:
Prefer a Rust integration test layer that builds the real application state and calls the command
functions directly, asserting both success and refusal paths, over a browser-level framework. The
existing integration test directory and the fixture audio already support this. Reuse the existing
device fake rather than adding hardware requirements. Add the small check that compares defined,
registered and invoked command names so the parity property is enforced, not re-derived by hand. If
full command coverage cannot reach 95 percent without weakening the gate, say so explicitly rather than
adding exclusions; list what remains uncovered.

Verification:
RED first: a test that invokes one command through the real registration and asserts its returned
shape, and a test that renames nothing but asserts the defined/registered/invoked parity check exists
and fails when a name is removed from the registration list. Confirm the failure before implementing.
Then:
- npm run test:rust and npm run coverage pass with commands.rs and lib.rs no longer excluded.
- Deliberately misname one command in the interface's call list and confirm the new protection fails;
  revert it.
- npm run coverage (frontend) and npx tsc --noEmit unchanged.

Dependencies and boundaries:
IMP-03 should land first so this layer runs on every commit. Do not change command semantics or
payload shapes in this task; if a payload is wrong, report it as a defect rather than fixing it silently.

Deliverable:
Changed files, RED and GREEN evidence, the coverage report before and after, the deliberate-misname
demonstration, and the status of TEST-02.
```

### P-05 - Make generated-contract drift a failure (TEST-03)

```text
Address TEST-03 (nothing checks that the generated TypeScript bindings still match the Rust types) in
DJ Milongon.

Problem and context:
The interface's TypeScript definitions for IPC payloads are generated from the Rust types by ts-rs and
committed under src/ipc/bindings/. They are generated as a side effect of running the Rust tests, and
the project expects them to be committed with the change that regenerates them. Nothing verifies that
this happened, so the type check can validate the interface against a stale contract and the mismatch
surfaces only at runtime.

Starting evidence (verify against the current revision):
- .cargo/config.toml sets the output directory for generated bindings.
- CLAUDE.md and docs/PLAN.md record the commit-with-the-change expectation.
- The pre-commit script runs the Rust tests, which regenerate the files, but never compares them with
  the committed copies. 28 generated files are tracked.
- A spot check at the report baseline found the committed bindings matching the Rust types.

Required outcome:
A mismatch is a reported failure: after regeneration, any difference between the generated files and
the committed files stops the check routine with a message naming the files, telling the developer to
commit them.

Implementation instructions:
Add the comparison to the shared check script created by IMP-03, after the Rust test run: regenerate,
then compare the tracked files (a git status or diff check on the bindings directory is enough). Do not
stop committing the generated files, and do not generate them during the type check. Keep the
comparison fast and deterministic, and make sure the generated output is stable across machines by
checking whether ts-rs output depends on the environment; if it does, exclude the unstable parts and
say what you excluded.

Verification:
RED first: change one field on a serialized Rust type, run the check routine without regenerating, and
confirm it fails naming the file; confirm the failure happens for the expected reason. Then regenerate,
run the routine, and confirm it passes. Also confirm the routine still passes when nothing changed.

Dependencies and boundaries:
Depends on IMP-03 having created the shared script. Do not regenerate and commit bindings for unrelated
types as part of this change.

Deliverable:
Changed files, the RED failure output, the GREEN pass output, and the status of TEST-03.
```

### P-06 - Keep one copy of the editing rules (MAINT-01)

```text
Address MAINT-01 (the rules for where items move during an edit are maintained twice, in two
languages) in DJ Milongon.

Problem and context:
When the operator removes or reorders a tanda, a track, or a cortina slot, the core recalculates
positions and the interface independently recalculates the same positions so that the side panel keeps
following the selected item. Both copies agree today. Nothing keeps them in step, so a change made on
one side only still compiles and passes both suites, after which the panel can follow the wrong item.
Preserve: the core's removal and merge semantics, including that removing the first or last tanda also
removes one cortina slot and that removing a middle tanda merges its two slots; and the existing
selection behavior the operator relies on.

Starting evidence (verify against the current revision):
- The core rules: the remove and move functions in src-tauri/src/milonga/model.rs, including the
  cortina-slot handling around the tanda removal function.
- The interface copy: src/milonga/selection.ts, which contains slot-index arithmetic after removal,
  item movement and move-target rules, and a comment recording an assumption about slot counts that
  nothing enforces.
- The two test suites are separate; neither compares the two implementations.

Required outcome:
Either the interface no longer calculates positions after an edit and instead uses what the core
returns, or both copies exist and a test drives the same edit sequences through both and fails when the
answers differ. In both cases a deliberate one-sided change to a removal or move rule must cause a
failure.

Implementation instructions:
Prefer removing the duplication over guarding it: adding the resulting selection (or the new position of
the selected item) to what the core returns after an edit is the smallest change that leaves one
implementation, and it fits the project's existing pattern of returning a full snapshot. If that turns
out to complicate the interface's selection model more than it simplifies the duplication, keep both
copies and write the parity test instead, and record that choice with a date in docs/PLAN.md. Do not
rewrite the selection model beyond what this requires. Keep the UI import rule in place.

Verification:
RED first: a parity test, or a core test asserting the returned selection, for the cases first tanda,
middle tanda, last tanda, removing a track, and moving across a cortina slot; confirm it fails for the
expected reason before the change lands. Then:
- Both suites pass, both coverage gates pass.
- Deliberately change one removal rule on one side only and confirm a check fails; revert.
- Manual: select a track, remove the tanda before it, and confirm the panel still follows the same
  track; repeat for removals before, after and around the selection.

Dependencies and boundaries:
IMP-04 is a useful prerequisite if the parity-test option is chosen. Do not change the on-disk format.

Deliverable:
Changed files, which option was chosen and why, RED and GREEN evidence, the one-sided-change
demonstration, and the status of MAINT-01.
```

### P-07 - Bring the entry documents back in step with the code (DOC-01, DOC-02)

```text
Address DOC-01 (the entry document describes settings that have not been built as if they exist) and
DOC-02 (the coverage requirement is described with numbers and exclusions that do not match the
configuration) in DJ Milongon's CLAUDE.md.

Problem and context:
CLAUDE.md is the working contract read first by whoever changes the code, including the owner's
automated assistants. Three of its statements describe unbuilt features as present, and its coverage
sentence does not match the configured gates. The project's own convention is to mark finished work
with a check mark in CLAUDE.md and docs/PLAN.md; these statements carry no such mark. docs/PLAN.md
places the same three items correctly in the next milestone.

Starting evidence (verify against the current revision):
- The CLAUDE.md cortina glossary entry says an optional cortina folder is set in app settings and that
  the fade length has an app-wide default each milonga can override.
- The CLAUDE.md architecture entry describes the tag-field mapping as configurable.
- src-tauri/src/settings.rs holds exactly two device choices and one display screen, and its header
  comment says the next milestone adds the cortina folder, the default fade time and the tag mapping.
- The fade default is a compile-time constant in the model; the tag mapping is hard-coded.
- The CLAUDE.md coverage sentence states 95 percent for Rust with two exclusions and 90 percent for the
  frontend. package.json's Rust coverage command excludes main.rs, lib.rs, commands.rs, the device
  module, the test-helper module and the integration test directory; vitest.config.ts sets lines 90,
  functions 90, branches 85, statements 90.

Required outcome:
Every present-tense statement in CLAUDE.md describes code that exists at the revision where the
document is read. The coverage description matches the configuration, or points the reader to the
commands and files that define it so it cannot drift again.

Implementation instructions:
Mark the three unbuilt items as planned, in the same visual style the document already uses, or move
them into the planned-work section. Restate the coverage line with all four frontend thresholds and the
full Rust exclusion list, or replace the numbers with the commands that own them. Do not restate the
milestone roadmap or the decision log. If this task is performed after the milestone that adds those
settings, verify the statements against the new code instead of marking them planned, and say which
applied.

Verification:
- Compare each changed statement against the settings struct, the model constant, the tag mapping,
  package.json and vitest.config.ts, and record the comparison.
- Run npm run coverage and the Rust coverage command and confirm the described gates are the ones that
  actually run.
- Confirm no other statement in the document was changed unintentionally.

Dependencies and boundaries:
None. Do not reformat the whole document; keep the diff reviewable.

Deliverable:
The changed sentences, the statement-by-statement comparison, and the status of DOC-01 and DOC-02.
```

### P-08 - Move file reading off the real-time path, if measurement justifies it (MAINT-02)

```text
Address MAINT-02 (file reading happens on the path that prepares the next track, while it holds the
locks the interface waits for) in DJ Milongon, conditional on the measurements from INV-02.

Problem and context:
Preparing the next track opens and starts decoding that file and, when the minimum-gap mode is active,
reads the silence at the ends of two more files. That work happens while the core holds the locks every
interface action needs. On a slow disk, an external drive or a network volume the interface can stall
and next-track preparation can slip, which the operator hears as a gap where music should have been.
This has not been measured, so the first step is INV-02.

Starting evidence (verify against the current revision):
- src-tauri/src/playback/player.rs: the next-item preparation calls the file loader and the silence
  measurement.
- src-tauri/src/playback/silence.rs: reads up to ten seconds from each end of a file, with an unbounded
  process-lifetime cache keyed by path.
- src-tauri/src/commands.rs: command handlers take the session and player locks, so a long preparation
  blocks them.

Required outcome (only if INV-02 shows a meaningful cost):
The same measurements repeated after the change show the interface responsive throughout playback, with
no change in audible gap behavior. If INV-02 shows the cost is negligible, this task is deferred with
that evidence recorded and no code change is made.

Implementation instructions:
Choose the smallest change that removes file input/output from the lock-holding path: prepare the next
item on a worker, or measure silence when a file first enters the set list rather than when it is about
to play. Keep the sample-accurate deck handoff and the existing fade and gap arithmetic intact; the
audio-thread handoff in the deck is correct and should not be redesigned. Keep the no-unwrap rule and
the documented lock order. Record the decision in docs/PLAN.md with the measurements.

Verification:
- The measurements from INV-02, repeated after the change, for file open, decode start, silence
  measurement, and the response time of a simple editing action during playback.
- Both suites and both coverage gates pass.
- Manual listen-through of a set list using minimum-gap mode confirming gaps are unchanged.

Dependencies and boundaries:
Blocked until INV-02 has results. Do not add a cache-eviction policy or other complexity that the
measurements do not call for.

Deliverable:
The measurements before and after, changed files or the deferral record, and the status of MAINT-02.
```

### P-09 - Restrict each window to what it needs (SEC-01)

```text
Address SEC-01 (the two windows are not separated in what they may ask the core to do, and no content
policy is set) in DJ Milongon. Coordinate with the owner's planned milestone 7 work, which already
lists this.

Problem and context:
The application has a main window the operator works in and a display window for dancers. The display
window is granted the full command surface, including commands that save a file to any location the
operator's account can write, open any set list, and write metadata into audio files. No content policy
is configured for either window. There is no way to misuse this today: both windows load only the
application's own pages, displayed values are rendered as text, and colors and background paths are
validated. The purpose of the fix is to cap the damage of a future content-injection defect.

Starting evidence (verify against the current revision):
- src-tauri/tauri.conf.json sets the content policy to null.
- src-tauri/capabilities/display.json grants only the framework default core permissions and its own
  description states that the application's commands are not yet restricted per window, referring to
  milestone 7.
- src-tauri/src/lib.rs registers the command list once for the whole application; no per-window filter
  exists.
- Existing mitigations to preserve: the display-look validation in src-tauri/src/milonga/look.rs,
  including its test rejecting an unrelated private file path, and the runtime asset-protocol permission
  that allows exactly one operator-chosen image.

Required outcome:
1. The display window can invoke only the commands its page needs (its look, its open or close state,
   and what it must receive for display updates); it cannot invoke any milonga, editing, file, tag,
   playback, preview or device command.
2. Both windows have a content policy that prevents loading or executing script or media from outside
   the application bundle.
3. A test asserts the rejection, so the property cannot silently regress.
4. The second screen keeps working exactly as before.

Implementation instructions:
Use the framework's per-window permission mechanism rather than an application-level check inside each
command, unless the framework cannot express the needed split; if it cannot, say so and implement the
check at the command boundary with the window label as the discriminator, and record why. When setting
the content policy, keep the application's own bundled assets and the self-hosted fonts working, and
keep the single-image asset permission working as it does now. Do not add any remote origin. Do not
weaken the existing display-look validation while adding the new boundary.

Verification:
RED first: a test that asks the display window's context to invoke a milonga command, such as saving to
an arbitrary path, and asserts rejection; confirm it fails before the change. Then:
- The test passes; the existing display tests and the look-validation test still pass.
- Manual: open the second screen on a second display, set a background image, set colors, and confirm
  the display still updates during playback and that nothing regressed.
- Manual: confirm the main window's full functionality is unchanged, including save-as to a new folder
  and writing tags.
- Confirm the content policy blocks a remote script or media URL in a development build where such
  content could be injected, or state the limit if that scenario cannot be constructed.

Dependencies and boundaries:
The owner's authorization is required before changing window permissions, since the display window is
used during events. Do not change the display event protocol in this task.

Deliverable:
Changed configuration and code, RED and GREEN evidence, the manual second-screen walkthrough, the
limit of what was demonstrated for the content policy, and the status of SEC-01.
```

### P-10 - Make the music-file write crash-safe (DATA-04)

```text
Address DATA-04 (writing corrections into a music file replaces the file in place; an interrupted
write can damage it) in DJ Milongon.

Problem and context:
"Write changes back to original file" is the only code path that modifies the operator's music
files. It currently hands the original path to the audio-tag library, which rewrites the file in
place (for MP4 it truncates first), so a crash, power loss or full disk during the write can leave
a recording truncated or half-written. The set-list save already solves this exact problem with a
temporary copy that is flushed and renamed over the target; the music-file write does not get the
same treatment, even though the module's own opening comment states it "must never lose anything
it wasn't asked to change". Intended behavior to preserve: only the mapped fields are written,
everything else in the file (cover art, custom tags, other fields) is kept, the write is verified
by reading the file back, and overrides the file's tags cannot express stay in the milonga.

Starting evidence (verify against the current revision):
- src-tauri/src/tracks/write.rs: the six format arms (lines 123-170) each call save_to_path with
  the original path; lines 1-5 state the never-lose-anything rule.
- The pinned library (lofty 0.25.5, src-tauri/Cargo.toml line 24) implements save_to_path by
  opening the given path read-write and writing to it directly; its MP4 writer truncates the file
  first. Confirm in the registry source for the pinned version.
- src-tauri/src/session.rs: write_tags (lines 344-363) writes, re-reads, and keeps the overrides
  the file cannot express.
- src-tauri/src/milonga/file.rs: the atomic-save pattern to copy (lines 180-213: temporary file,
  write, sync, rename, remove the temporary file on failure) and its failure test (lines 586-597:
  a directory placed at the temporary path makes the write fail and the original survives).

Required outcome:
1. The original music file is only ever replaced by a complete new file: the result is written to a
   temporary copy in the same folder, flushed to disk, and renamed over the original.
2. If anything fails before the rename, the original file is unchanged and no temporary copy is
   left behind.
3. The write-back semantics are unchanged: the same fields are written, the re-read verification
   and the kept-override behavior still hold, and every existing write-back test passes.

Implementation instructions:
Follow the set-list save's pattern rather than inventing a new one: same-folder temporary name
(a rename is only atomic within one file system), write, sync, rename, best-effort removal of the
temporary file on failure. The tag library's save routine accepts any path, so the arm bodies can
save to the temporary path and the rename happens after all six arms succeed; keep the early
open-for-check, the missing-file and read-only refusals, and the error messages as they are. Do not
add a backup copy beside the file (that is the owner's arrangement, EXT-01), do not change what
fields are written or how, and do not touch the set-list save.

Verification:
RED first, reusing the set-list test's technique: a test that places a directory at the temporary
copy's path so the save fails, then asserts the original audio file's bytes are unchanged and no
temporary file remains. Confirm it fails before implementing (with the current in-place write the
failure mode differs: prove the test distinguishes the two by asserting on the original's bytes).
Then:
- All existing write-back tests still pass unchanged (written fields in every format, cover art,
  custom fields, removals, refusals for unmapped fields, missing and read-only files).
- npm run test:rust and npm run lint:rust still pass.

Dependencies and boundaries:
No prerequisite. EXT-01 (the owner's own backup arrangements) runs in parallel and does not remove
the need for this work. Do not change the tag-reading path, the milonga file format, or the
playback code.

Deliverable:
Changed files, RED and GREEN evidence, the manual walkthrough on a copy of a real music file, and
the status of DATA-04.
```

### P-INV01 - Establish the Rust-side verification results

```text
Investigate the verification gap left by the evaluation: the core's test suite and lints were never
executed during the Vibe Check, because the evaluation host lacked the system libraries the core needs
to compile.

Run, at the current revision, on a machine that can build the application:
- npm run test:rust and npm run lint:rust, recording the counts and any failures.
- The Rust coverage gate, recording the total and the exclusions in force.
- A dependency currency and advisory check for the Rust crates, and the same for the frontend.
Report the actual output. Do not treat a build failure as a test result. If a check cannot run, name
the missing prerequisite. Absence of a result is not evidence that the code is sound.
Report whether any failure changes the picture painted by the report, and whether any advisory requires
urgent work.
```

### P-INV02 - Measure the file work on the real-time path

```text
Investigate MAINT-02 in DJ Milongon. The condition is currently Supported: the code path is confirmed
by reading, the cost is not.

Measure, on the owner's machine, with a realistic set list and with audio output working:
- Time to open and start decoding one file, on an internal drive, an external drive, and a network
  volume.
- Time to measure silence at both ends of a file, cold and cached, on the same three volumes.
- The response time of a simple editing action (select a track, edit a field) while the next-track
  preparation is happening.
Record the method, the volumes used, and the numbers. Do not change behavior while measuring. Compare
like with like. If the numbers are small enough to be irrelevant, say so plainly and recommend deferring
IMP-08; do not implement a speculative fix because a cost is theoretically possible.
```

### P-INV03 - Establish the playback behaviors that were only reasoned about

```text
Investigate three specific questions in DJ Milongon, each currently Suspected or Unverified, on a
machine with real audio output. Do not perform destructive tests and do not test against the operator's
only copy of a set list.

1. Output device disappears mid-playback. Start playing through a device that can be unplugged or
   disabled, remove it, and record what happens: does playback continue on another device, stop, hang,
   or produce an error the operator sees? Record whether anything was written anywhere afterwards.
2. Removing the playing item mid-play. With a multi-track tanda playing, remove the tanda that is
   currently playing and listen for whether the next gap is correct. The concern is that the gap for the
   next track is measured against the removed item's old position.
3. The same audio file dropped into one set list twice with different metadata overrides. Write the
   overrides from one occurrence back to the file and observe what the other occurrence then shows.
Report the observed behavior for each, whether the concern is established or ruled out within the
examined scope, and the exact steps to reproduce. If a defect is established, propose the specific
correction and test; implement it only if the owner has authorized that change, otherwise record it as a
proposed follow-up.
```

### P-INV04 - Test the set-list reader against a hostile file

```text
Investigate the security question left open about the YAML reader in DJ Milongon. The condition is
Unverified: the application's own refusal of damaged or unknown content is tested, but the behavior of
the parser underneath has not been exercised against a deliberately crafted file.

Write a Rust test that feeds the loader a set-list file crafted to be pathological for a YAML reader -
recursive or heavily aliased structures, deeply nested collections, and an oversized document - under a
wall-clock and memory guard. Record what actually happens: a clean parse error, an accepted but rejected
document, excessive memory, or a hang. Do not run this against the operator's real files. If the result
is bad, propose the specific correction (a size or depth limit before parsing, or a parser configuration
change) as a follow-up for approval rather than implementing it unasked. Report evidence and limits,
including what the guard would not have caught.
```

### REVIEW-01 - Adversarial review of the implemented changes

```text
This is a read-only review. A separate reviewer may be used only when the platform can enforce and
audit read-only source access, disable command, test, build, network, write, and child-agent tools, and
return the review privately to the implementing LLM. Otherwise, the implementing LLM performs a fresh
review itself and records that it was not independent.

Review the complete remediation change set against the starting revision, the Vibe Check report, and
this implementation guide. Act as a skeptical reviewer rather than accepting the implementing agent's
conclusions.

Inspect code, tests, and recorded check results only. Do not run checks, execute project code or
scripts, access external services, modify files, implement fixes, or delegate further. Return findings
and verification gaps to the implementing LLM; it owns any follow-up changes and test execution.

For each affected finding, determine whether the underlying problem has actually been corrected. For
this change set, check in particular:
- REL-01: does the record survive a normal session, stay bounded, and does it capture the previously
  discarded error path rather than a different one? Is any of it on the audio path?
- REL-02: can the recovery mechanism lose or resurrect data, and does it interact correctly with the
  atomic save and the newer-schema refusal?
- DATA-04: does the music-file write-back replace the original only through a complete, flushed
  temporary copy renamed over it, does the failure test prove the original survives an interrupted
  write, and is the re-read verification and kept-override behavior unchanged?
- TEST-01 and REL-03: can the gate be bypassed by any commit path the project uses, and does the
  automated build actually run the same commands?
- TEST-02 and TEST-03: do the new tests assert real behavior, or only that functions were called? Does
  the coverage gate still exclude the bridge?
- MAINT-01: do the two rule copies still exist, and would a one-sided change actually fail?
- SEC-01: is the display window restricted by the permission layer or only by an application check that
  a different command could bypass? Does the content policy actually block remote content?
- DOC-01 and DOC-02: do the corrected statements match the code at the new revision?

Also examine alternate entry points, bypasses, failure paths, repeated or concurrent operations,
compatibility with existing set-list files, and regressions. Inspect test assertions and verify that
tests exercise the behavior they claim to cover. Check for unnecessary complexity, unrelated changes,
exposed sensitive information such as the operator's paths or device names, and outdated documentation.

Distinguish observed or strongly supported defects from possibilities that require investigation. Cite
concrete code or configuration evidence. Report remaining issues by impact and likelihood, referencing
the original finding IDs. Identify which recorded check results you inspected and what could not be
verified. Do not invent defects or claim that a check was run or passed when it was not.
```

## 4. Implementation results

Maintain this section as work progresses. It records the implementing party's evidence, not a new Vibe
Check or an independent determination that the system is suitable for release.

| Task | Related findings | Status | Verification and change references |
|---|---|---|---|
| IMP-01 | REL-01 | Verified complete | Built 2026-12-13 (version 1.1.0): `src-tauri/src/problems.rs` (problem log, `follow` for both deck-event loops, crash hook), `PlaybackView::behind` and the player bar's note, Settings → Problem log. RED: `a_recorded_problem_is_a_dated_line_naming_the_operation` and `a_failing_event_handler_is_recorded_and_reported_and_the_rest_handled` failed against an empty implementation (no file; failure not reported); GREEN after. Bounded: `a_long_session_keeps_the_log_small`. clippy (debug and release), cargo fmt, both coverage gates pass (problems.rs 99.2% lines; Rust total 98.5%). Manual (owner, 2026-12-13, `DJ_MILONGON_TEST_PROBLEM=1 npm run tauri dev`): the log held a dated `crash:` line and one `playback events: … failed on purpose` line a minute, each later one `(it also happened 597–601 more times after the previous entry)`, about 10 events a second collapsed; the banner appeared across the window, its "Where's the log?" opened Settings at the Problem log section. From that check: the note moved from the player bar (cut off at the owner's window width) to a banner saying what to do; command internal errors are recorded and shown in it too; the identifier became `com.djmilongon` (Finder took the `com.djmilongon.app` log folder for an application), settings copied over once (checked: byte-identical on the owner's Mac). Code review: repeat counts are now written when a burst stops (each minute, and on a flush) and the log restarts if it can't be rotated, with tests; the home folder is written `~`; an unreadable settings file is recorded. Final checks: Rust tests 294 passed, clippy (debug and release), formatting, Rust coverage 98.45% lines, frontend 327 tests and all four thresholds. |
| IMP-02 | REL-02 | Verified complete | Built 2026-12-13 (version 1.2.0): (1) the previous version on save, `<name>.milonga.previous` beside the file, rotated only after a successful save that changed the file (`file::save_keeping_previous`); (2) recovery copies in the app's data folder (`recovery.rs`): this run's, written a second after the last change and at exit; the last run's, offered at startup (`recovery_offer`, `recovery_restore`, `recovery_discard`; `recovery_clear` when the window closes; `offerRecovery`, `confirmClose` in the page). RED: `saving_again_keeps_the_previous_version_beside_the_file` (the earlier version wasn't there), `a_copy_written_is_read_back_with_where_it_was_saved`, the page's six offer and close tests, then from code review `saving_without_changes_keeps_the_previous_version` and `a_failed_save_keeps_the_previous_version_as_it_was`; GREEN after. The atomic-save and schema tests are unchanged and pass. Code review also: the two copies kept apart, restore resolved only once done, writes at exit and at most every 10 s, unreadable copies recorded without content. Manual (owner, 2026-12-13): quitting with unsaved changes, the next start offered them; Restore and Discard as expected; a deleted milonga not brought back. ⌘Q within a second of an edit, then a restart: offered, with the edit (owner, 2026-12-13). Two app instances sharing the folder: prevented since by Tauri's single-instance plugin (owner's call; checked on macOS from Terminal, not yet on Windows), and by a lock on the recovery folder where the plugin can't tell (`a_second_copy_of_the_app_leaves_the_first_ones_copies_alone`, RED first). |
| IMP-11 | DATA-04 | Verified complete | Built 2026-12-13 (version 1.1.1): `write.rs` writes the tags into a copy in the file's folder, flushes it, and renames it over the original (`save_via_copy`, used by every format through `save`). RED: `a_write_that_fails_partway_leaves_the_original_as_it_was` (a folder in the copy's place: the in-place write succeeded, so no error), `a_failed_save_or_replace_leaves_no_copy_and_the_original_as_it_was`, and `writing_a_file_being_played_doesnt_disturb_playback` (the in-place write changed the bytes an open file read: the owner's question, "does writing tags to a playing file risk interrupting the sound?", answered yes; now for all six formats, both WAVs included). GREEN after; all earlier write-back tests unchanged and passing. Code review added: symlinked tracks written through to the real file (`a_symlinked_track_writes_to_the_real_file_and_stays_a_link`, RED first), a leftover copy replaced, the app's own read closed before the rename (Windows), a short copy name, a clearer error, the folder synced. Rust tests 299 passed, clippy clean (and the Windows-only lines compiled by swapping them in on macOS). Manual (owner, 2026-12-13): write-back to a playing M4A and a playing MP3, no glitch. Windows: the playing-file test runs on GitHub's Windows machine (NTFS) at the next push. |
| EXT-01 | REL-02, REL-03, DATA-04 | Verified complete (owner's answers) | Owner's answers, 2026-12-13 and 2026-12-14: the music is on a single personal hard drive, not backed up (copies exist elsewhere, informally); the repository is on GitHub and on the owner's Mac, which the owner judges enough (only unpushed work and ignored files, such as screenshots and built installers, live on the Mac alone; a `git bundle` copied elsewhere would add one independent of GitHub, if ever wanted); `.milonga` files need no backup from the app: the owner would use Google Drive or similar if wanted. |
| IMP-03 | TEST-01, REL-03 | Verified complete | Built 2026-12-13: `scripts/check.mjs` (`npm run check`; decisions in `check-steps.mjs`): formatting (Prettier, rustfmt), ESLint, the type check, Clippy, both test suites with their coverage minimums, and the bindings, each step one of `package.json`'s scripts; the Git hooks run it for every commit (`pre-commit`, and `pre-merge-commit` for merges), refusing first a forgotten version bump, missing packages, and anything unstaged; GitHub's Checks run it step by step, tool versions first, now with formatting and both coverage minimums (Rust coverage on macOS, cargo-llvm-cov 0.9.2 prebuilt; Windows runs the Rust tests without it); Claude Code's hook keeps only its version-bump check and refuses `--no-verify`. Demonstrated: a commit made directly with `git` with a failing test staged was refused at the frontend tests (`main` unchanged). Hook tests in a throwaway repository (passing and failing check, `commit -a`, quick version check, amend, merge, missing packages); a test that the workflow runs every step, and that the hooks are committed executable. Bypasses left, by design: `git commit --no-verify` (GitHub's Checks then catch it), rebases and cherry-picks (Git runs no hook). The toolchain was already recorded where the tooling reads it (REL-03: `rust-toolchain.toml`, `.nvmrc`, `engines`), cargo-llvm-cov pinned to 0.9.2 too. On GitHub (owner's report, 2026-12-14): the Windows job failed from ab2b7db on, at the hook's merge test (its `git merge` used the runner's Git settings, and the runner has no Git identity; fixed in 1.2.6), then passed every step with 1.2.6; the macOS job that run waited for a machine that never came (no Apple Silicon runner free), and had passed every step on the run before. |
| INV-01 | TEST-01, REL-03 evidence gap | Verified complete | 2026-12-13, at `550b01e` plus Phase 3's working changes, macOS: `npm run test:rust` 317 passed, 0 failed; `npm run lint:rust` clean; Rust coverage 98.25% of lines (gate 95; excluding main.rs, lib.rs, commands.rs, device.rs, testing.rs, tests/). Advisories: `npm audit` 0 vulnerabilities; `cargo audit` (RustSec, 1641 advisories, 499 crates): 3 vulnerabilities, all in serde_json 1.0.154 (RUSTSEC-2026-0649, -0650: parsing deeply nested untrusted JSON can overflow the stack; -0659), fixed in 1.0.157; the app parses only its own files (settings, recovery) and its own pages' messages as JSON, so the exposure is low, but the fix is a patch update. Warnings: serde 1.0.229, serde_core, serde_derive and pin-project-lite 0.2.18 yanked; chrono, paste, zbus_names, zvariant unmaintained (paste is compile-time only, the zbus crates Linux only, chrono not in the macOS or Windows app). Currency: 46 crates and 16 npm packages have newer compatible versions (Tauri 2.13.1, serde, eslint, vite, …); none held back by a major version except TypeScript (7.0.2 available, 6.0.3 used). Follow-up done (owner's go-ahead, version 1.2.3): `cargo update -p` for just serde_json (1.0.154 → 1.0.157, the fixed version), serde, serde_core and serde_derive (1.0.229 → 1.0.230) and pin-project-lite (0.2.18 → 0.2.19); nothing else moved. Not re-audited (the owner had the advisory database removed); the advisories name 1.0.157 as fixed. |
| IMP-04 | TEST-02 | Partially complete | 2026-12-13, owner's calls: integration tests (not end-to-end: WebDriver doesn't run on macOS) cover only the key joins between the page and Rust, a happy path and at most an error case each (the testing pyramid: unit tests carry the business rules), and the Tauri wiring stays out of the 95% coverage minimum (a deliberate departure from the criterion "command and library files removed from the exclusion list"), with its logic moved into covered files. Step 1 (1.2.4): `commands.rs` split into `commands/` (wiring files excluded; `state.rs` and `error.rs` counted, with unit tests; decisions moved out of the wiring: `AppState::swap_session`, `AppState::remember`, `DisplayFeed::follow`). Step 2 (1.2.5): `tests/integration.rs`, eight tests through the real registration, permissions and events on Tauri's test runtime with fake devices (file, edit, playback, preview, display, settings, recovery; returned shapes, events, refusals), 0.03 s in all; `tests/permissions.rs` compares defined, registered, declared and page-invoked command names (RED: a misspelled `preview_plya` in the page failed it, naming it). Rust coverage 98.48%. Not demonstrated: criterion 2 ("the command and library files are removed from the Rust coverage exclusion list"), waived by the owner's decision above. The integration tests passed on GitHub's Windows machine with 1.2.6 (owner's report, 2026-12-14), calling from Windows's own page address. RED for the parity check only: the first integration test passed at once. |
| IMP-05 | TEST-03 | Verified complete | Built 2026-12-13 with IMP-03: the `bindings` step of `scripts/check.mjs`. The bindings are removed before the Rust tests regenerate them; afterwards every file in `src/ipc/bindings/` not staged as it now is fails the check, named (`bindingsProblem`, tested), so a binding whose Rust type is gone is caught too (ts-rs never deletes any). RED: a doc comment changed on `RecoveryOffer` (a type the page receives), its binding not regenerated: the check failed naming `src/ipc/bindings/RecoveryOffer.ts`; GREEN once undone; and a binding staged for no Rust type (`Stale.ts`) was flagged, to `git rm`. It passes when nothing changed. ts-rs output is the same across machines (it has run on GitHub's macOS machine since phase 2); the GitHub step stays on macOS, as before. |
| IMP-06 | MAINT-01 | Verified complete | 2026-12-14, owner's call: the first option, by ids rather than a returned position. Confirmed first: `selection.ts`'s `selectionAfter` repeated Rust's position rules for every edit that moves or removes (tanda removal with its slot merge, tanda and track moves, a track to a new tanda, track removal). Now Rust names each tanda, track and cortina slot in the view with the `ItemId` playback already followed items by (tandas got one; in memory only, so no file format change), and the page finds the selected item's id in Rust's new view after every change (edits, drops, saves, re-reads, tag writes): `selectionAfter(before, after, selection)`, with no rules; `slotAfterTandaRemoved` and `indexAfterMove` are gone. A one-sided change to a removal rule now reaches the page by construction. RED: the new selection tests and a store test (an answer from Rust moving the selected track) failed before the change. Found on the way: removing a tanda between an empty slot and a filled one kept the earlier slot, with the cortina moved into it; a cortina playing there lost its place (the player bar and display no longer knew where it was: shown by a new player test, failing under the old rule). The slot that stays is now the one whose cortina stays. Checked in the app by the owner (2026-12-14): the selection follows dragged tandas and tracks, a removed selection clears, and a playing cortina keeps its place when the tanda before it is removed. |
| IMP-07 | DOC-01, DOC-02 | Verified complete | DOC-01 already satisfied: milestone 7 built the cortina folder, default fade time and tag mapping that CLAUDE.md describes (`Preferences` in `settings.rs`, with `default_fade_ms` and `cortina_folder`, and `Settings::tag_mapping`, a `TagMapping` from `tracks/tags.rs`; `DEFAULT_FADE_MS` is now only the starting default and the fallback for a milonga file without a fade time). DOC-02: CLAUDE.md's coverage sentence points to where the minimums are set (`coverage:rust` in `package.json`: 95% of lines, its exclusions; `vitest.config.ts`: lines 90, functions 90, branches 85, statements 90), and `scripts/check.mjs` runs exactly those scripts (`check-steps.mjs`: `frontend` = `npm run coverage`, `rust` = `npm run coverage:rust`). Both run on 2026-12-14 at 551006d with this change: `npm run coverage` passed (statements 96.38, branches 89.76, functions 97.52, lines 97.43; 347 tests), `npm run coverage:rust` passed (lines 98.50%, exit 0). Statement-by-statement comparison, 2026-12-14: six statements corrected (Windows status, roadmap item 7, test file names and helpers, `panel/`, `settings/`, the audio crates), and three more from the code review (`tests/milonga_session.rs` missing from the testing rules, `session.rs` also using `recovery`, `playback/testing.rs` missing from the architecture); the rest verified as described (files and folders, module layers checked by their `use crate::` imports, lock order against `state.rs`, the three hardware traits, the display capability's five app commands, the glossary's derivation, fade, display and cortina-folder rules against the code, the commands table and version pins against `package.json`, `.npmrc`, `.nvmrc` and `rust-toolchain.toml`, the hooks, both workflows' triggers, steps and permissions, license and version). No other statement changed. |
| IMP-09 | SEC-01 | Verified complete (macOS; Windows not demonstrated) | Commands, before this work (2026-12-10): the display window may call only its 5 display commands (`capabilities/display.json`), checked by `tests/permissions.rs`, and through the real permission check by `tests/integration.rs`'s `the_display_window_may_not_save_a_milonga` (2026-12-14). Content policy, 2026-12-14, owner's go-ahead: `app.security.csp` in `tauri.conf.json`: `default-src`, `script-src`, `style-src`, `font-src` `'self'`; `img-src` also the asset protocol (`asset:`, `http://asset.localhost`); `connect-src` only IPC (`ipc:`, `http://ipc.localhost`); `object-src`, `base-uri`, `form-action`, `frame-src`, `worker-src` `'none'`. Vite inlines no assets (`assetsInlineLimit: 0`: some fonts were `data:` URLs). `tests/content_policy.rs` reads the policy Tauri compiles in and allows no other source anywhere; RED: it failed with no policy, and again with `data:` added to `font-src`. Manual, by the owner on macOS: a release build (`tauri build --no-bundle`): both windows, fonts, the display's background image, playback with the display following; a debug build (`--debug`, same policy, with the Web Inspector): a remote `fetch`, `<img>` and `<script>` each refused by the content policy. Limits: `tauri dev` applies no policy (the desktop pages come straight from Vite; found by the code review, after a first check in dev that therefore didn't count, and a `devCsp` that had no effect, removed); a Rust test can't show the policy enforced, only configured; on Windows the policy names its origins (`http://*.localhost`) but hasn't been run there yet (with the next installer). |
| INV-02 | MAINT-02 | Partially complete (the rest waived by the owner) | 2026-12-14. Method: `src-tauri/examples/measure.rs` (release build, like the installed app: `tauri dev` decodes several times slower) walks a milonga in play order as the player does in Minimum gap mode: as each item starts, it loads the next (open + decoder: every mode) and, within a tanda, measures the silence of the playing and next files not measured yet (once per file per run, so a tanda's first track measures two); it plays and writes nothing. Volume: the owner's external drive (where their music is), unplugged and plugged back in before each run (cold). Set list: the owner's 67-file test milonga (52 MP3, 11 M4A of which 8 Apple Lossless, 4 WAV cortinas). Run 1 (per file, before the Apple Lossless fix, so 9 files failed fast and counted low), ms median / 95th / slowest: load 2.5 / 9.8 / 17.7; silence, first time 45.2 / 243.9 / 565.4; cache warm 5.6 / 6.6 / 7.0. Run 2 (per transition, as the player, after the fix; 66 transitions), ms: loading the next 2.6 / 9.3 / 15.3; Minimum gap, load + silence 43.3 / 193.8 / 274.4; where two files were measured (14) 103.4 / 230.3 / 230.3; one file's silence again, cache warm, median 5.7. Reading: loading, in every mode, is negligible; in Minimum gap mode the player holds the locks typically under a quarter second as a track starts, up to about half a second seen for one file, so with two slow files at a tanda's first track the worst approaches a second. Meanwhile the controls wait, and the player bar and the dancers' display switch late (`run_event_loops` sends them after `queue_next`); the audio never waits. Not measured, owner's call: an internal drive (faster than the external one, which is already fast enough), a network volume (not used at milongas), and an edit's response time in the app (dominated by the waits above: an edit that changes what's next, or Play from a tanda's first track, does the same work under the locks). Found on the way: Apple Lossless M4A files didn't play (fixed in 1.2.10). |
| IMP-08 | MAINT-02 | Deferred, with INV-02's evidence (owner's call, 2026-12-14) | The cost is a wait of the controls, the player bar and the display as a track starts, only in Minimum gap mode, the first time each file is measured: typically under a quarter second on the owner's external drive, up to about half a second seen, approaching a second at worst at a tanda's first track; never the audio. The owner keeps Minimum gap and accepts that wait for local and external drives; instead, choosing Minimum gap now shows a warning (`GAP_NOTES` in `MilongaSettings.tsx`, the owner's wording, read out with the choice by screen readers): "**This requires reading the next track, so it might cause delays in the controls and the display if your files are not local to your computer.** This will not affect the audio playback." No change to the player. If it's ever done, the measuring program repeats the measurement. |
| INV-03 | Correctness and Reliability open questions | Verified complete (on macOS): questions 1 and 2 established and fixed, 3 ruled out | 2026-12-14, question 1 (the device disappears mid-playback), by the owner on the Mac with headphones: on "System default", unplugging moved the sound to the speakers (macOS follows the default; fine). On an explicitly chosen device, for the main output and the preview: playback stopped, the player bar stayed on "playing", the controls did nothing, and plugging back in didn't help; only choosing another device did. Cause: cpal reported "Device disconnected" to rodio's default error callback, which only printed it; the deck's stream was dead. Established, and fixed by the owner's decisions (docs/PLAN.md, 2026-12-14): paused where it was, said in the bar, recorded in the problem log; ▶ reopens only the chosen device; the app looks for it (every second for 5 minutes, every 5 seconds for 5 more, then only ▶) and reopens it, paused, when it's back; the device pickers list a device plugged in since. Checked by the owner on the Mac; unit tests (player, preview, outputs: still unplugged, back, another choice, a late report from a replaced device, the system default with no device, lost between two items, lost while fading, the look-again schedule), page tests, and an integration test (unplug → notice → ▶ refused → plug in → `output-back` → ▶ plays). Not demonstrated on Windows.  Question 2 (remove the playing tanda), 2026-12-14: the owner, on the Mac, heard the gap after the removed track, as wanted, but the next tanda started at its 2nd (or 4th) track: the cursor fell back to the removed item's old index, which after a removed tanda points into the next one. Fixed in `playback/order.rs`: the cursor remembers what followed the playing item, and a removed item is followed by the first of those still there (RED: failed before; unit tests for both of the owner's cases, a middle tanda, a single track, a cortina whose slot is emptied, everything after removed, a track removed just as it started). The original concern, the gap judged against the removed item's old position: the gap came only between tracks of the same tanda, compared by tanda numbers a removal changes (found by the code review); resolved by the owner's rule (docs/PLAN.md, 2026-12-14): a gap after every track, whatever follows, never after a cortina, so a removed track gets its gap and positions no longer matter (unit tests). Owner's calls: a middle tanda removed while playing, with both slots filled, keeps the earlier cortina (milestone 4), already played, so the next tanda follows with no cortina; reorders made after the removal don't change what follows. Question 3 (the same file twice, one copy's edits written back), 2026-12-14, by the owner on the Mac: the other copy kept its own edit, shown over the file's new tags, and it was still there after closing and reopening the milonga. Ruled out: edits belong to each copy in the milonga (the glossary's rule), and both copies read the file's tags, written or not; pinned by `tests/milonga_session.rs` `writing_one_copy_of_a_file_leaves_the_other_copys_edits` (the written copy has nothing left to write; the other shows its own singer over the file's new one, and the milonga still has it to save). |
| INV-04 | Security open question | Verified complete (with its follow-up) | 2026-12-14. `src-tauri/tests/hostile_milonga.rs` feeds the app's own loader (`milonga::file::from_text`) crafted files, never on disk, each on a thread given 10 s, measured by a counting allocator that also refuses past 1 GB (that test binary only; its two tests take turns). All refused, in the reader's own budget (serde-saphyr's defaults, which `from_str` applies), at most 52 MB beyond the text and about a second: an alias bomb of 10^9 values under an unknown field, and 10^6 as the items (node limit, 250,000; 52 MB, 260 ms); flow nesting 100,000 deep (recursion limit, 1 ms); block nesting 5,000 deep, a 12 MB file (depth limit 64, 75 ms); a valid tanda of 300,000 tracks, 4.9 MB (node limit, 1 s, 6 MB); a 70 MB title (text limit, 64 MB, 1 s); 2,000 documents (one allowed). The test asserts the refusing limit by name, under 8 s, and under 64, 96 or 256 MB each. What the guard didn't cover: `load` read the whole file into memory (`read_to_string`) before the reader's budget applies, so an enormous file cost its size in memory first; real milongas are a few KB (the owner's 67-track test milonga: 7.6 KB). Follow-up, approved by the owner with a 32 MB limit (room for more metadata later): `load` refuses a file over `MAX_FILE_BYTES` before reading it, and reads no further than just past it should it grow meanwhile ("this file is too large to be a milonga (over 32 MB)"); a test opens a file one byte over the limit and checks it's refused having used under 1 MB (RED before). From the code review: the file is read as bytes (a character cut at the limit can't pass for a damaged file), sized up front, and Save As over an existing file reads it only if it's the same size as the new text. The reader's error quotes the offending lines, truncating long ones. |
| EXT-02 | Ongoing practices | Verified complete | 2026-12-14, owner's call, at no cost: Dependabot alerts on (owner); a monthly **Dependencies** workflow (`.github/workflows/dependencies.yml`, 09:23 UTC on the 1st, first on 2027-01-01: `cargo audit` and `npm audit` fail on vulnerabilities, unsound or yanked versions, and list newer versions and unmaintained crates on the run's summary); the README says how to act on it, in a normal commit. Run locally first: no vulnerabilities, 5 unmaintained crates (through Tauri). Its first run, by hand on GitHub after the push: passed (owner's report, 2026-12-14). |

Use these task statuses consistently:

- Pending: work has not started.
- In progress: work is underway; acceptance criteria have not yet been demonstrated.
- Verified complete: all task acceptance criteria have been demonstrated.
- Already satisfied: current evidence demonstrates that the corrective outcome was present before
  implementation.
- Partially complete: some acceptance criteria are satisfied, but others remain outstanding.
- Blocked: a specific prerequisite, access, information, or required authorization is missing and
  currently prevents progress. Use Pending when work has not started but no such blocker is present.
- Deferred: work has been explicitly postponed by an authorized decision-maker.

Record the actual checks and outcomes below. Do not overwrite the original Vibe Check report or change
its severity ratings to reflect implementation progress.

**Starting revision:** `main` at `8fa2ce0` (version 1.0.1), 44 commits, clean tree, recorded 2026-12-13.
The report baseline `de79837` is 22 commits earlier. Work stays on `main` (owner's call), one commit per
task, each bumping the version.

**Final revision or change set:** `main` at `9d51c0f` (version 1.3.3), plus the final review's commit (version 1.3.4: this section, the owner's EXT-01 and EXT-02 answers, and the README's entry for an unplugged output). 20 commits after the starting revision `8fa2ce0`, each with a version bump and its Vibe Check identifiers.

**Verification results:** Baseline results from the evaluation, for comparison only, taken at the report
baseline on a Linux evaluation host: type check, frontend tests (19 files, 176 cases), frontend coverage
gate (lines 97.75, branches 89.98, functions 97.29, statements 99.14), eslint, prettier and Rust
formatting all passed; the Rust test suite, clippy and the Rust coverage gate could not run because the
host lacked the required system libraries, so their baseline is unknown rather than passing. Record the
implementer's own baseline separately.

Implementer's baseline (2026-12-13, `8fa2ce0`, macOS on Apple Silicon; Node 26.13.1, npm 11.20.0, Rust
1.100.1): type check, eslint, `cargo fmt --check` and clippy pass; frontend tests 320 passed (29 files);
frontend coverage lines 97.41, branches 89.73, functions 97.66, statements 96.37; Rust tests 274 passed, 0
failed; Rust coverage 98.44% lines (gate 95, excluding main.rs, lib.rs, commands.rs, device.rs,
testing.rs, tests/). `prettier --check .` failed on two files: this guide, and
`scripts/third-party-licenses.mjs` (edited after formatting; nothing gates formatting, see TEST-01).

Final run (2026-12-14, `9d51c0f`, the same machine and versions): type check, eslint, `prettier --check .`
(now passing, and gated), `cargo fmt --check`, clippy (all targets, and release) pass; frontend tests 354
passed (31 files; baseline 320 in 29); frontend coverage lines 97.45, branches 89.87, functions 97.55,
statements 96.40 (baseline 97.41, 89.73, 97.66, 96.37: functions down 0.11, within its gate of 90);
Rust tests 371 passed, 0 failed (baseline 274), across the unit tests and five integration test files
(integration, permissions, content policy, hostile milonga files, milonga session); Rust coverage 98.44%
lines (baseline 98.44%; gate 95, its exclusions now main.rs, lib.rs, the `commands/` wiring files,
device.rs, testing.rs, tests/). Every one of these runs on each commit (the Git hook) and on GitHub
(Checks). Nothing newly failing. No gate was loosened: the Rust exclusion list changed only by the
`commands.rs` split (the owner's call under IMP-04), with `commands/state.rs` and `commands/error.rs`
counted.

**Review results:** Not independent. REVIEW-01 allows a separate reviewer only where read-only access
can be enforced; the reviewer available could run commands, so the implementing party did the final
review itself (2026-12-14), against the checklist above, by reading code, tests and recorded results.
Each task also had its own code review by a separate reviewer before its commit (recorded in its row and
in docs/PLAN.md), not independent in that sense either. Findings, by original ID:
- REL-01: corrected. Deck events that fail are recorded (`problems::follow`), the log is bounded (1 MB
  plus one older file), and nothing on the audio path writes to it (no `record` in `playback/`; the
  device's error callback only sends a fixed event).
- REL-02: corrected. A recovery copy that can't be read (damaged, newer format, too large) is set aside,
  never deleted; the previous version beside a saved file rotates only after a successful save. Residual,
  low: set-aside copies are never removed, so they could accumulate over many crashes.
- DATA-04: corrected (IMP-11's tests, unchanged since).
- TEST-01, REL-03: corrected. Bypasses remain by design: `git commit --no-verify` (refused by Claude
  Code's hook, caught on GitHub), rebases and cherry-picks (no Git hook runs); GitHub runs the same steps.
- TEST-02, TEST-03: corrected, apart from IMP-04's criterion 2, waived by the owner: the `commands/`
  wiring stays outside the coverage minimum, covered by the integration tests at its key joins.
- MAINT-01: corrected. The page keeps no position rules; a rule changed in Rust alone reaches it by id.
- SEC-01: corrected on macOS. The display window is limited by Tauri's permission layer (the
  integration test goes through it); the content policy blocked a remote fetch, image and script in a
  built app. Not demonstrated on Windows; `tauri dev` applies no policy (documented in CLAUDE.md).
- DOC-01, DOC-02: corrected, and kept up since (CLAUDE.md follows each change).
- Exposure of the operator's details: none found in the repository (paths in tests are made up; the
  problem log names no file or device, the device's error kinds being fixed texts).
- Changes beyond the findings, each at the owner's request and recorded: Apple Lossless playback, the
  gap rule (a gap after every track), an unplugged device's handling, the 32 MB file limit, the Minimum
  gap warning, the monthly dependency check.
Not verified here: anything on Windows beyond GitHub's automated checks (see below).

**Outstanding risks and actions:**
- Windows, on the owner's PC with an installer of 1.3.x (owner): the content policy (SEC-01), an
  unplugged output (INV-03), one copy at a time (REL-02's single-instance), and milestone 7's open
  checks (docs/PLAN.md). GitHub's Windows machine runs every automated check.
- EXT-01, answered (owner): the repository is on GitHub and the owner's Mac; the music is on one drive,
  not backed up; `.milonga` files are the owner's to back up if wanted. The owner accepts these.
- EXT-02, in place (owner): a monthly look at the Dependencies workflow's summary, updating
  deliberately (its first run passed).
- IMP-08 (MAINT-02): deferred by the owner with INV-02's numbers; Minimum gap warns instead. INV-02's
  internal-drive, network-volume and in-app timings were waived.
- IMP-04 (TEST-02): criterion 2 waived by the owner (the wiring stays outside the coverage minimum).
- Accepted limits, by the owner's calls: after the playing tanda is removed, later reorders don't change
  what follows; on Windows, "System default" doesn't follow a new default device.
- Low: recovery copies set aside are never removed (REL-02 residual above).

**Release prerequisites:** For continued personal use, none. For wider use or sharing: REL-01, REL-02,
TEST-01 and TEST-02 complete, and INV-01 having produced a result. At this revision REL-01, REL-02 and
TEST-01 are corrected, INV-01 has its result, and TEST-02 is corrected apart from a criterion the owner
waived (IMP-04); the Windows checks above are still to do. Do not present implementation completion as
release authorization: that is the owner's decision.
