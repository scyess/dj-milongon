# DJ Milongón

DJ Milongón is a desktop app for DJing Argentine tango milongas. You organize tracks into tandas and cortinas, play them with headphone preview, and show the current tanda on a second display. It runs on macOS, and on Windows (its final checks on a PC are still to do). On Linux it builds and its tests run (for development, CI and agents); it isn't released for Linux yet, so keep a Linux installer possible (Tauri's `.deb`, `.rpm`, `.AppImage`).

The owner is an experienced Java developer who is learning Rust and TypeScript. When introducing a new Rust or TypeScript concept, briefly relate it to Java.

## Stack

- **Tauri 2**, with the dialog and single-instance plugins
- **Rust core** in `src-tauri/`: lofty (tags), rodio (audio, with cpal and symphonia under it), serde-saphyr (milonga files, YAML), serde_json (IPC), walkdir, thiserror
- **React + TypeScript UI** in `src/`, built with Vite: dnd-kit, Zustand
- Rust types shared with the UI are exported to TypeScript with `ts-rs`. Don't hand-write duplicates. Bindings land in `src/ipc/bindings/` when `npm run test:rust` runs; commit them with the Rust change.

## Commands (run from the repo root)

| Task              | Command                                                                                                                                                                                                           |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Check setup       | `npm run check-setup` (prerequisites, with how to fix each)                                                                                                                                                       |
| Run app (dev)     | `npm run tauri dev`                                                                                                                                                                                               |
| Frontend tests    | `npm test` (Vitest), `npm run test:watch`                                                                                                                                                                         |
| Rust tests        | `npm run test:rust` (= `cargo test --manifest-path src-tauri/Cargo.toml`)                                                                                                                                         |
| Coverage          | `npm run coverage` (Vitest), `npm run coverage:rust` (cargo-llvm-cov)                                                                                                                                             |
| Lint              | `npm run lint` (eslint), `npm run lint:rust` (clippy `-D warnings`)                                                                                                                                               |
| Format            | `npm run format` (prettier), `cargo fmt --manifest-path src-tauri/Cargo.toml`                                                                                                                                     |
| Typecheck         | `npx tsc --noEmit`                                                                                                                                                                                                |
| Release build     | `npm run tauri build`                                                                                                                                                                                             |
| Measure file work | `cargo run --release --manifest-path src-tauri/Cargo.toml --example measure -- <a .milonga file>` (`src-tauri/examples/measure.rs`: the file work as each track starts, as the player does it; Vibe Check INV-02) |

If `cargo` is not found, run `. "$HOME/.cargo/env"`. The Rust version is pinned in `rust-toolchain.toml` (rustup installs it), Node's in `.nvmrc` and `engines` (npm refuses an older one: `.npmrc`). Rust coverage needs `rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --version 0.9.2 --locked`, run in the project folder (the component belongs to the pinned toolchain). Changing the pinned Rust makes rustup install it at the next cargo run: stop `npm run tauri dev` first, or two installs can collide.

## Domain glossary

- **Milonga:** a saved event playlist, stored as one YAML file (`*.milonga`) with a `schemaVersion`. It's an ordered list of items in play order: tandas, with a **cortina slot** between each pair of tandas (the only layout allowed for now). It's named after its file unless the DJ renames it (the name is saved in the file; the file keeps its own name).
- **Tanda:** a group of about 3–4 tracks played together. The DJ can name it (saved in the milonga; not on the dancers' display); unnamed, it's "Tanda N" by its place. It has metadata that is stored in the milonga file and derived from the track tags by default, with every field overridable:
  - **Orchestra:** the most common orchestra among the tracks.
  - **Singer:** shown **only if all tracks have the same singer**.
  - **Years:** a range from the earliest to the latest track (`1939 – 1943`), or a single year if all the same.
  - **Genre:** Tango, Vals or Milonga (most common value).
  - **Style:** Traditional, Nuevo or Alternative. Set on the tanda (default Traditional, or None for no style at all); **not** read from tags, and tracks have no style.
- **Cortina:** a short non-tango interlude between tandas. It is **not part of a tanda** and lives in the milonga's cortina slots. A track can be dragged into a slot (replacing its cortina; its overrides are left behind, with a notice), and a cortina into a tanda (leaving its slot empty).
  - Slots are **never auto-filled**. Empty slots appear as placeholders.
  - An optional cortina folder is set in app settings; a selected cortina slot's panel lists its audio files (and its subfolders') to preview and pick from.
  - A cortina plays its **full file** by default. The DJ can press **Fade cortina**, which fades it over the fade time and then plays **1 second of silence** before the next tanda.
  - The milonga's gap setting (No gap, Fixed, Minimum) adds silence after every track of a tanda, whatever follows (the next track, a cortina, the next tanda); never after a cortina (owner's rule, 2026-12-14).
  - Each milonga has its own fade time, saved in its file. A new milonga (or one opened from a file without one) starts with the app's default fade time (Settings; 3 s to start); changing that default changes no milonga.
- **Track overrides:** metadata edits are saved in the milonga by default. They are written to the audio file's tags **only** through an explicit "Write changes back to original file" action. Never write tags as a side effect.
- **Display window:** a second window, usually fullscreen on another monitor, for the dancers.
  - During a tanda: the tanda header, the tracks numbered in two columns with the playing one highlighted (its number becomes ▶), and the previous and next tandas' headers. A track's orchestra appears under it only if it differs from the tanda's.
  - During a cortina: a "Cortina" heading, the cortina's title (highlighted, exactly as tagged) and artist, and the previous and next tandas' headers, placed as during a tanda.
  - Every header field (orchestra, singer, years, style, genre, in that order) shows only when the tanda has it.
  - Its look (background color, an image fitted inside it and how far it fades into that color, font, main text and highlight colors) is saved in the milonga file, set in the side panel's Display section (which also opens the display, as does the 🖥️ by the milonga's name). A tanda or cortina slot can have its own look, used while it plays (its tab's Display section: "Use Milonga Display" unchecked); between items the display keeps the last item's look, and when stopped shows the milonga's. The fonts are bundled, so they work offline.
- **Preview:** a second audio output (headphones), independent of the main output.
- **Playlist Library** (milestone 11, in progress): one for the app, not anyone's or any milonga's; on the milonga's left (it folds away to a strip, and is resized by its border), or popped out into a window of its own (⧉; closing it puts it back), whose tracks and saved tandas are dragged into the milonga by the system's drag (a saved tanda as a small `.savedtanda` file naming it, written in the app's data folder, `dragged tandas/`, emptied at each start), and whose Undo is always the library's. Its Tracks tab lists every track the DJ may choose from, with each track's tags kept in `library.json` (the app's data folder) and read again only once its file changed (looked at again at each start, and after the tag mapping changes). Every file of the open milonga that exists is in it: opening a milonga, dropping tracks into it, undo and redo add those it lacks ("Added N tracks to the library.", for a few seconds); tags read with another tag mapping than the library's are read again at its next look. A track the open milonga has is marked by an accent bar down its row's left edge (tooltip "In the open milonga"; Rust sends both windows the milonga's files, `milonga-files`, after each change; `library_milonga_files` asks). Each track has 🎧 (the headphones; Space for the keyboard's row) and is dragged into a tanda, a cortina slot or a new tanda as a file from Finder (the selected ones together, never a missing one). A tanda's and the library's tracks can also show their album, bit rate (read from the file with the tags, never in a milonga), file path, rating (★, five stars: a click sets, the same star again clears) and comments (📄: a box to read and edit them, faint with none, its tooltip their first 30 characters); these start hidden, and "Columns ▾" above the tandas (and in the library) shows and hides columns. Comments and ratings are the app's, by path, in `notes.json` beside the library's file (a track removed from the library keeps them); a comment's change is a step of the library's undo, a rating's isn't; "Repair" copies them to a moved file's new path, keeping them at the old one. Its missing tracks are repaired as the milonga's are: "Repair library" (left of "Columns ▾", off while none is missing; "Hide missing" beside it leaves missing tracks out of the list, a preference, then reads "Show missing"), or a missing row's "Repair" (that track only); a file found takes the missing entry's place (the owner's, 2026-12-22: keeping both was confusing), a step of the library's undo, and the open milonga's rows with it follow (a step of the milonga's, undone with the library's while it's the milonga's last). Every repair, the milonga's or the library's, also replaces the library's missing entry (the milonga's: as part of its own step) and points the saved tandas' tracks at the files found (not undone). The tandas' columns stay app preferences, the same in every milonga (owner's call, 2026-12-22). Its columns are its own (which show, their order and widths, and its sort by a header clicked: kept with the app's preferences, not in a milonga): "Columns ▾" shows and hides them, a header dragged moves one, its edge resizes it. A filter above its list picks orchestras, singers and genres from its own values (any picked in a list, every list) and a year or range; it's the same in both windows (Rust keeps it with the library for the run, not saved). Files and folders dropped on it, or chosen with "Add Folder…", are added; its tracks are selected as a tanda's rows (click, ⌘, Shift, the arrow keys, ⌘A) and removed with Delete or Backspace (no button: the owner's call, 2026-12-22, since on a long list the selection may be out of sight; a × per row may come later), asking first if the open milonga has any ("Removing this track will remove it from the milonga. Proceed?"; then every row with their files leaves it too). It has its own undo (adding, removing), used by ⌘Z and the Edit menu while the keyboard is in its open panel's Tracks tab (not the folded strip, nor the Tandas tab, where they're the milonga's; the page tells Rust, numbering its messages so a late one is ignored); undoing a removal that took rows out of the milonga puts them back too, while that's the milonga's last change, and no undo or redo ever takes out a track the milonga has. Tracks are also still dragged from Finder (files or folders) straight onto the milonga. Its Tandas tab lists the tandas saved from a milonga ("💾→📚" on a tanda's tab, after a dialog for its name, orchestra and genre; "Replace [name]?" for a name already saved), by name, orchestra, genre and time (without gaps), each opened to show its tracks (each with 🎧, off for a missing file); × removes one (asking first); dragged into the milonga, one is always a new tanda. They're kept in `saved.tandas` beside the library's file, in the milonga file's format (the same `Tanda`, the same `schemaVersion`). A milonga's tanda saved, or put in from the tab, is linked to its saved copy by a hidden id (`libraryId`, never its name); changed since (name, tracks and their order, their edits, overrides, look), its 💾→📚 (on its tab and its card, left of its time) shows ● and writes the changes back ("Replace [name] in the library with this tanda?"); a saved copy removed unlinks it (its id stays in the milonga, ignored).
- **Playlists** (milestone 12, in progress): File → Export Playlist… writes the open milonga as an M3U or M3U8 playlist (both UTF-8), its tracks and cortinas in play order (empty slots left out), each with its length and "Orchestra - Title" as the milonga shows them, after a small dialog asking the format and whether paths are full or relative to the playlist (the owner's choice: asked each time; the last choice offered again for the run). Import is next.
- **Track references:** absolute file paths. Missing files are flagged and can't be played. "Repair milonga" (tooltip "Try to find missing files"), or a missing row's "Repair" after its MISSING tag (only that row), looks for them by name in a folder the DJ chooses and its subfolders, preferring the file whose folders best match the old path (`tracks/find.rs`).

## Architecture

```
src-tauri/src/
  lib.rs                Tauri setup: plugins, windows, registering the commands
  commands/             the commands the page calls: thin Tauri wiring (mod, milonga, library, library_window, tandas, playback, playlist, settings, display, menu: left out of
                        the coverage minimum; integration tests cover the key joins) around state.rs (AppState: the locks and the rules that
                        don't need Tauri; library_state.rs: the library's, with the open milonga; tandas_state.rs: the saved tandas; repair_state.rs: "Try to find missing files", the milonga's and the library's, and a file found followed everywhere) and error.rs (CommandError), which have
                        unit tests and count toward coverage
  tracks/               scan.rs (audio files in dropped folders), tags.rs (lofty + configurable tag-field mapping),
                        find.rs (finding missing files in a chosen folder, by name and best-matching folders),
                        write.rs ("Write changes back to original file": the ONLY code that modifies audio files; always through a copy
                        in the file's folder that replaces it in one step, so a crash never leaves it half-written and playback reading it is undisturbed)
  milonga/              model.rs (model/layout.rs: where tandas go, with the cortina slots between them; model/tracks.rs: removing and
                        moving tracks), look.rs (the
                        display's look), file.rs (only place that reads/writes .milonga files).
                        Plain data: depends on nothing else
  metadata/derive.rs    PURE functions: tanda/display derivation + override layering
  library/              the Playlist Library: mod.rs (its tracks by path, each with its tags and its file's stamp, `tracks::Stamp`, taken
                        before the tags are read; taking the open milonga's files, a missing one found there again), check.rs (looking at
                        its files again, the slow part without a lock; a newer check stops an older one), file.rs (only place that reads
                        or writes library.json: flushed to the disk, then renamed into place; one damaged is set aside, one partly read
                        is copied aside, one from a newer app or unreadable for now is left alone and not saved), history.rs (its own undo: what each step added or removed, and the milonga's step it took rows out with; a comment's change), notes.rs (comments and ratings, by path, and their file), saved.rs (the saved tandas and `saved.tandas`, through milonga/file.rs's shared code), store.rs (LibraryStore:
                        its lock, its folder's lock against a second copy of the app, and the thread that writes it a moment after each
                        change and as the app exits)
  playlist.rs           M3U and M3U8 playlists, the only code that writes them (and reads them, next): pure but for asking which
                        drive a folder is on and writing the file
  files.rs              writing the app's own files safely (a milonga, a playlist): a temporary copy, flushed, renamed into place
  session.rs            the open milonga + MilongaView (uses milonga, metadata, tracks, recovery); session/: export.rs (its files in play order, as a playlist lists them), edit.rs (the edits,
                        applying them, undo and redo), history.rs (the copies of the milonga undo keeps, in memory), focus.rs (where
                        each change shows, for the page to take the DJ there), repair.rs ("Try to find missing files": which are
                        missing, and putting those found in place), saved.rs (its tandas linked to the library's saved tandas and whether
                        changed; saving one, putting one in)
  playback/             deck.rs (the rodio Source each output plays: gapless switching, gaps, fade; audio thread),
                        control.rs (DeckDriver and errors shared by both controllers),
                        player.rs (main output controller: play order, queueing, transport), preview.rs,
                        order.rs (pure play-order rules), loader.rs, silence.rs,
                        outputs.rs (device choice, opening, switching; via the OutputOpener trait; a device lost while open, e.g.
                        unplugged: its output reopens only on that device, never the system default, and `look_again_after` is when
                        the app looks for it: commands/ runs a thread per lost device),
                        device.rs (the real devices: the only code that touches sound hardware; turns the device's errors into deck
                        events, `DeviceLost` and `OutputTrouble`), testing.rs (fakes for the tests)
  settings/             app settings file (mod.rs: the file and its store, audio devices and volumes, display monitor, tag
                        mapping, the recent milongas (recent.rs: Open Recent's rules); preferences.rs: the DJ's preferences, from the Settings window and from dragging, each kept within limits)
  display.rs            PURE: what the display window shows (DisplayFeed follows playback and the look), monitor names and choice
  monitor_names.rs      the monitors' names as the system shows them (AppKit on macOS, the display configuration on Windows; out of the
                        coverage minimum, like device.rs): the only code that asks; matching them to Tauri's monitors is in display.rs
  recovery.rs           copies of unsaved changes (recovery/ in the app's data folder): this run's, written a moment after each
                        change and at exit, removed once nothing's unsaved; the last run's, offered at startup until restored or discarded
  problems.rs           the problem log (problems.log in the system's log folder): dated lines naming the operation and reason
                        (never a file's path or a device's name), written by a background thread, rotated at 1 MB, repeats counted;
                        crashes; `follow` runs the deck-event loops, recording what they can't handle
src/
  ipc/                  typed wrappers over invoke(); components never call invoke() directly
  shared/               helpers used by several features (useDragResize.ts and resize.ts: what every resize handle shares, the
                        dragging, clamping and arrow keys; PanelDivider.tsx and panelWidth.ts: the border of a panel beside the milonga, the
                        side panel's and the library's; pageDrag.ts: library tracks dragged within the page, heard as Finder drops, or a saved tanda; ownArea.ts: marks an area (the library) that takes its own drops and keys, which
                        the milonga then leaves alone; clickMode.ts: plain, ⌘ or Shift clicks on rows; the track columns a tanda and the library share: trackColumns.ts (names, the usual order), columnWidths.ts and ColumnResizer.tsx (widths, the divider), columnSet.ts (a table's preference keys and live widths, `ColumnSet`: the tandas' is milonga/tandaColumns.ts, the library's library/columns.ts), TrackColumnHeader.tsx and columnHeader.css (a header: moved, resized, sorted; the newer columns' widths), ColumnPicker.tsx and ResetColumns.tsx ("Columns ▾"), usePopup.ts and popup.css; sort.ts and SortMark.tsx: sorting a list by a column (the cortina list's, the library's); arrays.ts: moving an item onto another (columns, tags); usePopup.ts: a popup's closing (Escape, Tab out, a press elsewhere); trackCells.css: the title cell and MISSING tag every track table shares; useSize.ts: an element's size; modal.ts and ModalDialog.tsx: the modal windows, Settings, About and the display's dialog (`useModal`: open, close, the focus given back); ProblemBanner.tsx: the warning when something went wrong inside the app; textField.ts: ⌘Z in a text field is its typing's; platform.ts: ⌘ on a Mac, Ctrl elsewhere; tabKeys.ts: a tab list's arrows, Home and End; repair.tsx, repair.css and repairNotice.ts: the Repair buttons, their spinner and notice, the milonga's and the library's (one repair at a time in a window); listening.ts: listening to Rust, stoppable even before it's ready)
  notes/                comments and ratings on tracks, the app's (notesStore.ts; CommentButton.tsx, RatingStars.tsx; ExtraCell.tsx:
                        the newer columns' cells, a tanda's and the library's)
  library/              the library panel (filter.ts and FilterBar.tsx, FilterPicker.tsx: the Tracks tab's filter, in the page; sort.ts:
                        its sort; columns.ts: its own columns' set; focus.ts: whether the keyboard is in it, for ⌘Z; SavedTandas.tsx and savedTandasStore.ts: the Tandas tab (and which tab shows); main.tsx, LibraryApp.tsx and ownWindow.ts: its own window (library.html) and the system drag out of it, libraryWindowStore.ts: the main window's side of it, useOtherWindow.ts: what each window hears of the other's changes; useRowDrag.ts: dragging a row (tracks, or a saved tanda) into the milonga; WithLibrary.tsx: the main window's panes, the library beside the milonga; LibraryPanel.tsx:
                        folding, the Tracks tab; LibraryTracks.tsx: its list, making only the rows in view; libraryStore.ts;
                        LibraryDivider.tsx and libraryWidth.ts: its border and the window's columns)
  about/                the About window (About DJ Milongón in the menu): the version, copyright and the GPL in full
  milonga/ (SidePanel.tsx: the side panel's tabs, "Milonga" always, with the milonga's settings and the Display section, then the
                        selection's, listed by `sideTabs` in selection.ts, the open one kept in the store; SideDivider.tsx and sideWidth.ts: the border that resizes it; » folds it away to a strip, as « does the library (`shared/FoldStrip.tsx`, `useFold.ts`); ExportPlaylist.tsx: File → Export Playlist…'s dialog; panel/: one file per tab's view (SaveToLibrary.tsx: 💾→📚 and its dialog, on the Tanda tab and the tanda's card)
                        and their parts, with the fields and editing hook they share; reveal.ts and useReveal.ts: an undone or redone
                        change brought into view; rows.ts and clickMode.ts: selecting several rows) player/
  settings/             the Settings window (Settings… in the app menu; in the File menu on Windows) and the preferences and tag mapping stores; useAppearance applies the light or dark choice to the main window's page
  display/              the display window's page (display.html → main.tsx), and the main window's Display section
                        (opening the window, and the look; App passes it to the side panel) and the 🖥️ by the milonga's name
                        (App passes it to the pane), sharing the window's state (useDisplayWindow.ts: one store)
```

Rules:

- Domain logic lives in pure Rust modules with unit tests. The UI renders and sends user actions to Rust; it doesn't reimplement derivation rules. Nor does it work out where an edit moved things: each tanda, track and cortina slot has an id while the app runs (`ItemId`, in the view, never saved), and the side panel's selection follows its item by id (`selectionAfter`), as playback does.
- The playback engine owns audio state and **sends events** (`playback`, `preview`, and `output-back` when a lost device is back) to the main window, as the library sends `library` when it changes (and `saved-tandas` when its saved tandas do): these, and `preview`, go to the library's own window too, when open (`emit_pages`), as does `milonga-files` (the open milonga's files, after each change, which the library marks), and `notes`, `preferences` and `library-filter` go to the other of the two when one changes them (`emit_others`); the main window also gets `library-window` (the library's own window opened or closed) and `milonga-changed` (a change made there changed the milonga). The display window gets only `display`, which Rust sends when what it shows changes, and `display-look`. It loads the background image through the asset protocol, which Rust opens for the milonga's images only, file by file (the main window's previews use it too).
- The audio thread never waits on a lock: controllers talk to decks only through channels. Locks in `AppState` are taken in one order: session, library, player, preview, outputs, settings, display. Never hold one while waiting on the main thread (building a menu, a window call that answers from it): the main thread's handlers take them too (the menu's takes settings). The Edit menu's own small lock (`UndoMenu`, in menu.rs) and the silence cache's (`SilenceCache`, playback/silence.rs: the files measured ahead for "Minimum gap") are outside that order: each is never held while taking another, reading a file or waiting on anything.
- No dependency cycles between modules. Rust layers, bottom up: `files` → `tracks`, `milonga`, `problems`, `playlist` → `metadata`, `recovery`, `library` → `playback`, `session` → `display`, `settings` → `monitor_names` → `commands` (the library and the open milonga meet only there). In the UI, `milonga/` may use `player/` and `display/`'s `LookEditor` (the look controls, for a tanda's or cortina's own look), never the reverse; `milonga/` and `library/` may use `notes/` (which uses neither); `library/` may use `player/` (🎧) but not `milonga/`, nor `milonga/` it (a library track dragged into the milonga goes through `shared/pageDrag.ts`, which the milonga hears as a drop from Finder); `App` wires them together.
- Each window may call only the app commands its capability allows (`src-tauri/capabilities/`; the display window gets just the five it uses, the library's own window those its panel uses). A new command goes in a file of `commands/`, in `generate_handler!` (`lib.rs`, by its full path: `commands::<file>::<name>`), in `COMMANDS` (`command_names.rs`, read by `build.rs`), and in the capability of each window that calls it (`allow-<command>`, dashes for underscores); otherwise Tauri refuses it. `tests/permissions.rs` checks they agree. When removing or renaming one, also delete `src-tauri/permissions/autogenerated/` (the build never removes old files there, so a stale one can hide a mistake until a fresh clone).
- Every window has a content policy (`app.security.csp` in `tauri.conf.json`): the pages may load and run only the app's own files, images also through the asset protocol (the background image), and connect only to Rust (IPC). No inline scripts or styles (React's style props are fine), no `data:` (Vite inlines no assets: `assetsInlineLimit: 0`), nothing from outside. It applies only to built apps: `tauri dev` loads the pages straight from Vite, without it. So check a change that loads something new on `npm run tauri build -- --debug` (it keeps the Web Inspector). `tests/content_policy.rs` keeps it from loosening.
- A failure the DJ isn't shown at once (a best-effort step, a deck event that couldn't be handled) is recorded with `state.problems().record(operation, reason)`, not printed or dropped: `problems.log` is what's left to look at after an event. Never record a track's path or a device's name.
- Code that touches hardware or the OS sits behind a trait (`Loader`, `SilenceMeter`, `OutputOpener`) so the logic around it is tested with fakes.
- Any change to the milonga file format bumps `schemaVersion` and keeps old files loadable (convert them in `milonga/file.rs`).
- No `unwrap()` or `expect()` outside tests and `main`/`run`. Return `Result` with `thiserror` error types.

## Conventions

- Rust files: about 500 lines of code at most, not counting their tests (owner's rule of thumb, 2026-12-13: a guideline, not a hard rule; Rust keeps unit tests in the same file, and a module groups what Java would spread over several classes). Wiring that only connects Tauri to the modules stays out of the coverage minimum, but logic doesn't hide in it: anything with a decision goes where unit tests reach it.
- Tests:
  - Rust unit tests go in `#[cfg(test)] mod tests` in the module itself; integration tests go in `src-tauri/tests/`.
  - The testing pyramid (owner's rule, 2026-12-13): unit tests carry the business rules, with the high coverage minimum. Integration tests (`src-tauri/tests/integration.rs`) cover only the key joins between the page and Rust, a happy path and at most an error case each: they run the real app on Tauri's test runtime (`tauri::test`: no window, no webview, the real configuration and permissions), with fake devices (`playback::testing`, public through the `test-support` feature, which only the tests turn on) and temporary folders (`dj_milongon_lib::app(…, Some(Folders))`), calling commands as the page does and listening for its events. Add one only for a new join, not for another case of a rule. `tests/milonga_session.rs` tests the open milonga (`Session`) with real audio files in a temporary folder (drop, save, reopen, write tags), without Tauri. `tests/permissions.rs` checks the page calls exactly the commands Rust declares.
  - Audio fixtures go in `src-tauri/tests/fixtures/`, generated by `make-fixtures.sh` (ffmpeg). Copy them to a temp dir before writing tags.
  - Frontend tests are `*.test.ts(x)` files next to the source, using RTL role/label queries and `mockIPC` (the shared fakes and builders are in `src/test/`); the scripts' tests are `scripts/*.test.mjs`.
- Formatting runs automatically through a Claude Code hook (`.claude/hooks/`). Every commit, from any tool, passes `npm run check` (`scripts/check.mjs`) first, through the repository's Git pre-commit hook (`.githooks/`): formatting, eslint, the type check, clippy, both test suites with their coverage minimums, and the bindings being staged. The minimums are set where they're enforced: `coverage:rust` in `package.json` (95% of lines, with the files it leaves out) and `vitest.config.ts` (lines, functions, branches, statements). Claude Code's own hook only checks the version bump first, and refuses `--no-verify`. Everything must be staged before committing (the hook refuses otherwise). Run `git commit` with a long timeout: the checks take a minute or more after a big rebuild.
- GitHub Actions' "Checks" workflow (`.github/workflows/build.yml`) follows the README's steps on fresh macOS, Windows and Linux (Ubuntu) machines on every push to `main` and pull request (or by hand, from the Actions tab): on Linux the libraries first (`LINUX_PACKAGES` in `scripts/setup-checks.mjs`, the README's `apt` line: a test keeps them alike), then `npm run check-setup`, then the same checks as the pre-commit hook, one step each (`node scripts/check.mjs <step>`; the Rust coverage minimum and the bindings on macOS, the Rust tests without coverage on Windows and Linux), and a release build. Line endings are LF everywhere (`.gitattributes`).
- Every commit bumps the version (owner's rule, 2026-12-11): the owner says which ("code review & commit, minor"); run `npm run bump -- <major|minor|patch>` before committing, and put `Version: <major|minor|patch>` on a line by itself in the message (after the summary line; one such line only). The commit-msg hook (`.githooks/`, `scripts/commit-version.mjs`) refuses anything else, and GitHub checks every commit since the rule began, again. If the owner didn't say, ask. To change the last commit's bump: `npm run bump -- <keyword> --amend`, then amend. Undo with a revert that's bumped like any commit (`git revert --no-commit`, `npm run bump`, commit); rebases and cherry-picks skip the hook (see the README).
- The "Dependencies" workflow (`.github/workflows/dependencies.yml`, Vibe Check EXT-02) runs on the 1st of each month and by hand, read-only: `cargo audit` and `npm audit` fail it on a known vulnerability (or an unsound or yanked crate), and GitHub emails the owner; its summary lists newer versions and unmaintained crates. Updates are made deliberately, in a normal bumped commit, regenerating `licenses/third-party.txt` (README, "Keeping dependencies up to date"). Dependabot alerts are on; its pull requests stay off.
- Installers are built only when the owner asks: the "Build installers" workflow (`.github/workflows/build-installers.yml`, started by hand or `npm run build-installers-on-github`) builds the Apple Silicon `.dmg` and the Windows setup `.exe` for the current version and puts them on a GitHub Release page named after it (tag `v<version>`). Only its publishing job may write to the repository. The Mac app is ad-hoc signed (`signingIdentity: "-"`): no paid certificate.
- `npm run build-installer` builds this machine's installer locally (Apple Silicon `.dmg`, or Windows setup `.exe`) into `installers/<version>/` (ignored by Git), only from committed code (`--force` to test), checking the Mac app's signature; `--publish` also puts it on the version's download page, with the workflow's rules.
- The app's version is in `package.json` only: `tauri.conf.json` reads it from there (`"version": "../package.json"`), the app shows it (`app_version`), and Cargo.toml has none.
- License: GPL-3.0-or-later (owner's call, 2026-12-11), copyright Andrew Thalheimer. `LICENSE` is the GPL's official text, shown in full by the About window (imported with `?raw`), and named in `package.json`, `Cargo.toml` and `tauri.conf.json`. The bundled fonts' notices and license (OFL 1.1) are in `licenses/fonts.txt`, also shown in About; regenerate it with `npm run font-licenses` after adding or updating a font (a test fails otherwise). Likewise the libraries' notices and licenses, `licenses/third-party.txt` (`npm run third-party-licenses`, after adding or updating any Rust or npm dependency); its test also fails on a library whose license isn't GPL-compatible.
- Git: in this early phase, work on `main`. Ask the owner before switching to feature branches, as development matures. Commit or push only when asked.

## Agents (`.claude/agents/`)

- `test-runner`: runs the test suites and reports only failures.
- `test-writer`: writes tests that follow these conventions.
- `code-reviewer`: a read-only review, with explanations aimed at a Java developer.

## Roadmap

0. Toolchain ✅
1. Scaffold ✅
2. Track import: drag from Finder, read tags ✅
3. Milonga model and file ✅
4. Milonga editor UI ✅
5. Playback and preview, cortina fade ✅
6. Display window ✅
7. Settings and polish ✅; the Windows build and installers: built, with final checks on a PC to do (`docs/PLAN.md`)

Phase 2 (`docs/DJ Milongón Phase 2.md`), one milestone per section:

8. Bug fixes and missed requirements ✅ (one postponed)
9. Small utility changes ✅
10. Small new features ✅ (one shelved)
11. Playlist Library (in progress)
12. Import and export
13. Sound visualization and modulation

The full plan, with requirements, per-milestone details, verification steps and a decision log, is in `docs/PLAN.md`. Read it before starting a milestone, and update it when decisions change.
