# Plan: DJ Milongón (tango DJ app) + Claude Code Agent Setup

Project: `~/projects/dj-milongon`

## Context

A new desktop app for DJing Argentine tango milongas, with a UI in the style of foobar2000 and MusicBee. It runs on macOS first and is ported to Windows later. The user is a professional developer whose recent work is in Java. They are learning Rust and TypeScript and will rely on Claude for much of the work. This plan covers:

- the architecture
- the build milestones
- the Claude Code agents to set up for a medium-sized, tested codebase

## Requirements (confirmed)

- **No separate library:** tracks are dragged from Finder (files or folders) straight into the milonga. (Changed in milestone 2; see the decision log.)
- **Milonga** (similar to a playlist): an ordered list of **tandas**, with a **cortina slot** between each pair of tandas.
  - Empty slots appear as visible placeholders. Nothing is inserted automatically.
  - You fill a slot from an optional **cortina folder** that you set in app settings.
- **Tanda metadata** is stored in the milonga file and filled in from the track tags by default. Every field can be overridden.
  - **Orchestra**
  - **Singer**: shown only if all tracks have the same singer
  - **Year range**: for example, "1939 – 1943", or a single year if they are all the same
  - **Genre**: Tango / Vals / Milonga
  - **Style**: Traditional / Nuevo / Alternative, chosen per tanda (default Traditional), not read from tags
- **Track metadata edits** are saved in the milonga by default, as overrides that apply only within that milonga. An explicit **"Write changes back to original file"** action saves edits into the audio file's tags.
- **Storage:** one portable YAML file per milonga (for example, `Saturday.milonga`), with tracks and cortinas listed in play order.
- **Playback:** the main output plays the milonga, and a **separate headphone output** is used for previewing.
  - Cortinas play their full file by default.
  - A **"Fade cortina"** button fades the current cortina early.
  - Each milonga has its own fade time, saved in its file; a new one starts with an app-wide default (owner's call, 2026-12-08: changing the default changes no milonga).
  - After a manual fade, the app plays **1 second of silence**, then starts the next tanda.
- **Display window:** a second window on another monitor or display device shows the current tanda's orchestra, singer (if it's the same for all tracks), year range, genre and style.
  - It also lists **all tracks of the tanda in order**, with the **currently playing track highlighted**.
  - If a track's orchestra differs from the tanda orchestra, that orchestra is shown **next to the track**.
- **Repository:** one git repository holding both the Rust core and the React UI, in the standard Tauri layout.

## Stack

- **Tauri 2** desktop shell, with the same codebase for macOS and Windows.
- **Rust core** (`src-tauri/`):
  - `lofty`: read and write tags (MP3, FLAC, M4A, OGG, WAV)
  - `rodio` (built on `cpal`): playback, with two output devices selected independently; volume ramps for fades
  - `symphonia`: decoding, used through rodio
  - `serde` + `serde-saphyr`: milonga files (YAML); `serde_json` for IPC
  - `walkdir`: finding audio files inside dropped folders
  - `thiserror`: error types
- **Frontend** (`src/`): React + TypeScript + Vite
  - `dnd-kit`: drag and drop for tandas and tracks
  - Zustand: UI state
- **Tests:**
  - `cargo test`: unit and integration tests, with fixture audio files under `src-tauri/tests/fixtures/`
  - Vitest + React Testing Library, with the Tauri connection to Rust mocked by `@tauri-apps/api/mocks`
  - Full end-to-end UI tests (WebDriver) aren't supported on macOS, so the logic stays in pure, testable Rust and TypeScript modules.

## Architecture

```
src-tauri/src/
  main.rs / lib.rs        Tauri setup, command registration, windows
  tracks/    scan.rs (audio files in dropped folders), tags.rs (lofty read/write + tag-field mapping)
  milonga/   model.rs (Milonga, Tanda, CortinaSlot, TrackRef, Overrides), file.rs (load/save YAML, schema version)
  metadata/  derive.rs   ← pure functions: derive tanda display info from tracks + overrides
  playback/  engine.rs (main output queue, state machine), preview.rs (headphone output), fade.rs
  display/   events.rs (emit "now-playing" payload to display window)
  commands.rs             thin Tauri command layer → calls the modules above
src/
  app/ (main window layout), milonga/ (track drop target, tanda list, cortina slots, editor panels),
  player/ (transport, fade button, device pickers), display/ (second-window page), settings/, ipc/ (typed command wrappers)
```

Key design points:

- **Overrides are layered:** the effective value is the milonga override if one is set, otherwise the file tag. This logic lives in one place, `metadata/derive.rs`, and is mirrored by TypeScript types generated from the Rust types with `ts-rs`.
- **Tanda derivation rules:**
  - Orchestra: the most common artist.
  - Singer: shown only if all tracks have the same value.
  - Years: min–max.
  - Genre: the most common value. Style isn't derived: Traditional unless set on the tanda.
- **Tag field mapping is configurable**, because tango libraries differ in which tags hold orchestra and singer. By default, orchestra is read from Artist, singer from a custom `SINGER` / Album Artist tag, and genre from Genre.
- **Track references (kept simple):** a `TrackRef` stores the absolute file path. Tracks whose files are missing when a milonga loads are flagged in the UI and are not playable. Moving milonga files between machines is handled by a manual Repair action in milestone 7 (search a chosen folder for the missing files).
- **File format:** YAML with a `schemaVersion` field and one ordered `items` list (tandas holding their tracks, cortina slots between them). All reading and writing goes through `milonga/file.rs`.
- **Playback state machine:** `Idle → PlayingTrack → PlayingCortina → (Fading → Silence(1s)) → next Tanda`. The engine sends events, and both windows listen to them.
- **Display window:** a second Tauri window that can be fullscreened on any monitor you choose. It shows only what it receives from playback events.
  - Each event carries the tanda header (orchestra, singer, years, genre, style), the ordered track list with each track's title and its orchestra _only if different from the tanda's_, and the index of the current track.
  - The derivation for this payload lives in `metadata/derive.rs`.

## Milestones

0. ✅ **Toolchain:** Node 26 (via Homebrew) and Rust 1.100 (via rustup; PATH set in `~/.zshenv`) are installed.
   - Install Rust with `rustup` (official installer, stable toolchain).
   - Install Node LTS with `brew install node`.
   - Check that `cargo -V`, `node -v` and `npm -v` work.
1. ✅ **Scaffold** in `~/projects/dj-milongon`, which already has `README.md`, `.git`, branch `main` and a GitHub remote.
   - Done (commit `4567d4a`, merged to `main`). For now work on `main`; ask the owner before switching to feature branches.
   - Generate the Tauri 2, React and TypeScript template. Name the product "DJ Milongón", with the identifier `com.djmilongon.app`.
   - Add `.gitignore` covering `node_modules/`, `dist/`, `src-tauri/target/`, `.DS_Store`, `*.log`, `.env*` and `.claude/settings.local.json`.
   - Expand `README.md` with the project description, prerequisites, `npm run tauri dev`, the test commands and the domain glossary.
   - Add CLAUDE.md, lint and format hooks, and the agents below.
   - Confirm that `cargo test`, `npm test` and `npm run tauri dev` all run.
2. ✅ **Track import:** drag files and folders from Finder onto the window, read their tags.
   - First built as a library (SQLite index, sources, rescan, sortable/searchable grid), then replaced at the owner's request: tracks go straight into the milonga. See the decision log.
   - Tauri's native drag and drop gives absolute paths. A dropped folder adds its audio files recursively in path order; several dropped items keep their drop order, and drops are processed one at a time so a slow folder can't be overtaken.
   - Hidden files and folders are skipped, including macOS `._*` files on external drives. Formats: mp3, flac, m4a, aac, wav, ogg (no Opus: symphonia can't decode it). Dropped non-audio items are counted and reported.
   - Unparseable files are still added (title = file name) with a tag error, so the DJ sees them.
   - Tag mapping: `TagMapping` with an ordered fallback list per field (default singer = `SINGER` custom tag, then Album Artist). Hard-coded defaults until milestone 7. Year = first 4-digit run of the recording date.
   - Interim UI: dropped tracks form one flat, numbered list in the milonga pane (plain table, no sorting). Milestone 3 replaces it with tandas and cortina slots.
3. **Milonga model and file:** tandas, cortina slots and overrides; save and load; tests for derivation rules.
   - Rust owns the open milonga (`milonga/session.rs`, now `session.rs`, behind a `Mutex` in `AppState`). The UI sends actions (`milonga_drop`, `milonga_open`, `milonga_save`, `milonga_new`) and renders the `MilongaView` each one returns.
   - The file stores only track paths, the cortina slots and the DJ's overrides. Tags are re-read from the audio files on open; tanda headers are always derived, never stored. Files missing on open stay in the milonga, flagged.
   - Overrides: `None` = use the tag/derived value; `Some("")` = show nothing; a blank title override falls back to the tag. Tanda years override is free text ("1940s").
   - Derivation compares values ignoring case and surrounding spaces; ties in "most common" go to the value that appears first in the tanda.
   - Saves are atomic (temp file + rename in the same folder). Save As adds `.milonga` if missing. Files from a newer schema are refused with a clear message.
   - Drops: onto a tanda appends to it, onto a cortina slot fills it (first audio file only; the rest is reported), anywhere else starts a new tanda at the end. Dropping a single `.milonga` file opens it. Drops and file actions run one at a time, in order.
   - New / Open… / Save / Save As… (⌘N, ⌘O, ⌘S, ⇧⌘S), with an unsaved-changes question before New, Open and closing the window.
4. **Milonga editor UI:** drop tracks from Finder into a specific tanda, reorder with dnd-kit, placeholder cortina slots, metadata panels with override and "Write changes back to original file".
   - One `milonga_edit` command takes an `Edit` (move/remove track, move a track to a new tanda, move/remove tanda, clear cortina, set track/tanda overrides); Rust applies it and returns the new view. The UI only previews drags, and keeps showing a moved item where it was dropped until that view arrives (with no drop animation, which would fly back to the old place; a drop that changes nothing still animates back).
   - Drag tracks within and between tandas (dnd-kit sortable, multiple containers); drag tandas by the handle in their header. A track dropped on the new-tanda zone below the last tanda starts a new tanda there, as a Finder drop would (owner's call, 2026-12-02). Moving a tanda leaves cortina slots in place. Removing a tanda merges the two gaps around it into one slot, keeping a cortina if either had one (the earlier if both). A tanda left empty stays until removed.
   - Side panel for the selected track or tanda: each field shows what the DJ sees; typing the file's (or derived) value back drops the override; emptying a field hides the value (title excepted); ↺ resets; the original value is shown under an overridden field. Emptying a track's year hides it (and "Write changes back to original file" then removes the date tag). A tanda's style is a choice of Traditional, Nuevo or Alternative. Reordering is by dragging only (dnd-kit's keyboard support remains: Space, arrows, Space); Delete removes the selection (asking first for a tanda with tracks); Escape deselects; × empties a cortina slot.
   - "Write changes back to original file" (`tracks/write.rs`): only on the DJ's click, after a confirmation naming the file. Edits the format's native tag through lofty's split/merge, so cover art, custom tags and other fields survive (tested per format, including read-only and damaged files). Each field goes to the first tag field in the mapping. Afterwards the file is re-read and only the overrides the file now reproduces are cleared; e.g. hiding a singer whose name also comes from Album Artist keeps the override.
5. **Playback:** main output and queue, then the preview output with device pickers, then the fade button and 1 second of silence.
   - Continuous (owner's call): the tanda's tracks, then the cortina after it, then the next tanda, until Stop or the end. An empty cortina slot goes straight to the next tanda; missing or undecodable files are skipped and reported.
   - Silence between tracks of a tanda is a milonga setting (owner's call; per-tanda or per-track settings after the MVP): **No gap** (back to back, the default), **Fixed gap** (add N ms), or **Minimum gap** (at least N ms between two tracks, counting the silence already at the end of one and the start of the next; only the difference is added, nothing is trimmed). Minimum gap is built last and may become its own step. No extra silence around cortinas, except the 1 s after a manual fade.
   - Audio design: one custom rodio `Source` per output (a "deck") plays the current file and switches to the queued next one sample-accurately, inserting gap silence and running the fade ramp itself. The controller decodes ahead, and re-queues whenever the milonga is edited, so edits during playback take effect. Playing items are tracked by a runtime-only id (not saved), so moving or removing tracks doesn't lose the playing one.
   - Opening or starting a new milonga while playing first asks whether to stop it (milestone 7; before that, the current track played to its end, then stopped).
   - Preview (owner's call: both): a 🎧 button on each track row and filled cortina slot, and preview controls in the side panel; a preview strip in the player bar shows what's previewing, with seek and stop. Preview never affects the main output.
   - Player bar layout (owner's feedback): one row per output with the same columns (label, buttons, what's playing, position slider, device), so both can be followed at once. Only the main row has Fade cortina; the preview row has Stop and is always shown, with a hint when idle.
   - Devices (owner's call): main and preview output pickers in a bottom player bar, remembered between launches. The main device can't change while playing.
   - Built: `playback/deck.rs` (the audio source), `order.rs` (play order, pure), `player.rs` (main controller), `preview.rs`, `loader.rs`, `output.rs` (since split into `outputs.rs` and `device.rs`), `silence.rs`; `settings.rs` keeps the device choices in the app's config folder. Rust emits `playback` and `preview` events (about 10 a second while playing); the bottom player bar shows them. Outputs open on first use, preferring 44.1 kHz.
   - Starting playback: Play (from the selected track or tanda, else the start), "▶ Play from here" / "▶ Play this tanda" in the side panel. A cortina slot is selected like a track (owner's call): its panel shows title and artist read-only, with Play from here, Preview, and Empty this slot (also Delete); the slot itself keeps only 🎧 and ×. No double-click-to-play on rows at first (a stray double-click would cut the music); milestone 7 added it, as a setting the DJ can turn off.
   - Milonga settings (side panel with nothing selected): gap between tracks, and the cortina fade time (3 s until milestone 7 added a default in Settings, used for new milongas). File schema 4 adds `trackGap`.
   - Minimum gap measures each file's silence once (first and last 10 s; RMS below −50 dBFS in 20 ms windows) and adds only what's missing. Surface noise louder than that counts as sound, so such tracks get the whole gap: a safe default to tune with real collections.
6. ✅ **Display window:** pick a monitor, show live tanda info.
   - What it shows (owner's call, 2026-12-04): during a tanda, its header, its tracks with the playing one highlighted (played ones dimmed; a track's orchestra only if it differs from the tanda's), and one line each for the previous and next tandas. During a cortina, its title and artist, and the tandas around it (see "Cortina screen" below). Each header field shows only when the tanda has it (years included). Empty tandas are skipped when looking for the previous or next one. Stopped: a blank screen.
   - Between two items (a gap, the second of silence after a fade) it keeps showing what was playing; pausing keeps it too. It also holds, even through milonga edits, while a track no longer in the milonga plays on (removed, or another milonga opened), since its old index may now be another tanda's.
   - Layout (owner's mockup, 2026-12-05): the tracks numbered in two columns read top to bottom, the playing track's number replaced by ▶ so titles stay aligned, a track's own orchestra under its title. The header's details read years · style · genre. The previous tanda sits top left, the next bottom right, each labeled in the highlight color.
   - Cortina screen (owner's mockup, 2026-12-05, "milestone 6.5"): laid out like the tanda screen, with the previous tanda top left and the next bottom right, each on one line. Between them, a "Cortina" heading in the main text color, then the cortina's title in the highlight color (exactly as tagged: the app adds nothing) and its artist in the quieter shade.
   - No style ("milestone 6.6", owner's request, 2026-12-05): the tanda's Style list has a None choice. It's saved as an empty style override (no file format change), and the style and its separator then don't show anywhere.
   - Out of full screen (Esc), the display shows a Full screen button and the pointer. The button makes it full screen on the monitor it's on now and remembers that monitor. The page re-checks full screen after each resize and again a second later: on Esc, macOS resizes the window during its animation, before the window reports that it left full screen.
   - Look (owner's requests, 2026-12-05): a Display section at the bottom of the side panel opens the display (its heading has the Open/Close display button, with "Display on" under it) and sets the look: a background image (file dialog, shown in a 16:9 preview with its file name), the background color, the font (default Lobster), and the main text and highlight colors. The image is fitted to the screen without cropping; the background color fills the rest (and the whole screen without an image). An Image Fade slider (0–100%, shown when there's an image; owner's request, 2026-12-05) fades the image into the background color so it doesn't wash out the text: darker on a dark color, paler on a light one. It's `imageFade` in the file (format 6; older files have no fade). The preview shows the fade too. Removing the image resets the fade. A fade that isn't a whole number from 0 to 100 in a hand-edited file loads as the default look rather than refusing the file. Details and played tracks use quieter shades of the text color: darker for a light color, lighter for a dark one. The look is saved in the milonga (file format 5, `display`; see `milonga/look.rs`), changed with the `setDisplayLook` edit. Rules: a newly chosen image must exist (one already missing, as in a milonga from another machine, doesn't block other changes); a hand-edited look that fails its checks loads as the default; a look change made in one milonga is dropped if another milonga has been opened before it's applied (the store's `generation`). A look kept in `settings.json` by the first version of this (one commit) is ignored. The fonts ship with the app (`@fontsource`, so they work offline): Lobster, Great Vibes, Playfair Display, Cormorant Garamond, Cinzel, Josefin Sans and the system font. The background image loads through Tauri's asset protocol, opened for that one file only. Rust checks every look (colors `#rrggbb`, a font, the background an existing image file by absolute path) and falls back to the defaults for a hand-edited one that fails. The panel sends one change at a time, the newest first, so dragging a color picker can't save an older color last.
   - Opening: a "Display on" list and an Open/Close display button (first in the main window's header, moved to the Display section on 2026-12-05). The list has the connected monitors (refreshed when it's opened) and "In a window". It offers the monitor used last if it's connected, else one the main window isn't on. The display doesn't take the keyboard focus. Closing the main window closes the display too.
   - Built: `display.rs` (pure: `display_view` and `DisplayFeed`, which skips rebuilding the view on position ticks), commands `display_view`, `display_setup`, `display_open`, `display_close`, `display_fullscreen`, `display_is_fullscreen`, `display_look`, the `display` and `display-look` events (sent only to the display window) and `display-open`. The page is a second Vite entry (`display.html` → `src/display/`), with text sized from the window. Its capability (`capabilities/display.json`) allows only core permissions. Monitors are named uniquely (a number after a shared name) and told apart from the main window's by position.
7. **Settings and polish:** cortina folder, default fade time, tag mapping. Then the Windows build.
   - Order of what's left (owner's call, 2026-12-08): first the settings (cortina folder, default fade time, tag mapping), then restricting commands per window, then Repair missing files, then the Windows build (the "On Windows" items below).
   - ✅ Default fade time (2026-12-08; reworked at the owner's request the same day): every milonga has its own fade time, saved in its file. "Default cortina fade (seconds)" in the Settings window (0.5 to 30 s, 3 s to start; `defaultFadeMs` in the DJ's preferences) only decides the fade time of a new milonga, or of one opened from a file without its own (filled in on opening, written with the next save, not an unsaved change). Changing the default changes no milonga, not even the open one. The milonga's panel shows its own value, with no "default" or reset. Rust keeps fade times within 0.5 to 30 s (one helper, `clamp_fade_ms`), including from hand-edited milonga and settings files; a milonga file with both `fadeMs` and `cortinaFadeMs` is refused. File format 8 renames the milonga's `fadeMs` to `cortinaFadeMs` (owner's request: more explicit) and always writes it; older files' `fadeMs` is still read.
   - ✅ Cortina folder (2026-12-08): "Cortina folder" in the Settings window (Choose folder…, Remove cortina folder; `cortinaFolder` in the DJ's preferences, shown by name and full path). Rust shows the folder dialog (`cortina_folder_choose`) and saves the choice: the page's own folder dialog would also open the asset protocol to every file under the folder, and the windows may load only files Rust allows one by one. A selected cortina slot's side panel lists the folder's audio files and its subfolders' (title, artist, time, in path order, hidden files skipped), each with 🎧 to preview and "Use" to put it in the slot (the same as dropping that file on the slot: `milonga_drop`); the file already in the slot is marked "Selected" (owner's wording). The list is read once per folder and kept (`cortinaFolderStore`), since reading a big folder's tags is slow; "↻ Refresh" reads it again for files added in Finder. The UI names the folder to list (`cortina_folder`, `tracks::read_cortina_folder`), and only the answer for the folder chosen last is shown (a first version listed the previous folder right after another was chosen). Without a folder, the panel says where to set one; a folder that isn't there, can't be read (macOS privacy, permissions) or holds no audio files is said so. Slots are still never filled automatically, and dragging from Finder still works.
   - Restrict app commands per window (an `AppManifest` in `build.rs`), so the display window can call only the display commands it needs.
   - Repair missing files (owner's request, 2026-12-05): when an opened milonga has missing tracks or cortinas (some or all), a big green "Repair" button appears at the top, between the milonga's name and the New button. It asks for a folder, then searches it and its subfolders for each missing file by file name. When several files share the name, it picks the one whose folders best match the missing path, counting matching folder names from the file upwards: for `/files/songs/Tango.mp3`, `/randomdir/songs/Tango.mp3` beats `/myfiles/Tango.mp3`. This replaces the earlier deferral of re-linking (see the decision log).
   - ✅ Volume sliders for the main output and the preview, in the player bars at the bottom (owner's request, 2026-12-05).
     - Built: a slider (0–100%, with a 🔇/🔉/🔊 icon) in each row of the player bar, between the position and the device. 100% plays the files as recorded; there's no boost. The gain is the volume squared, so the slider feels even (50% is about −12 dB). The deck applies it to every sample and glides to a new volume (silent to full in 30 ms), so dragging never clicks; a new deck (another device) gets the volume when it's connected. Volumes belong to the app, like the devices: remembered in `settings.json` (`volumes`; full when missing), which is now saved atomically (a temporary file, then renamed), since a drag saves often. Commands `audio_volumes` and `audio_set_volume`; the store sends one change at a time, then only the newest per output, so a drag's changes arrive in order.
   - ✅ Rename the milonga: its name was the file name, or "Untitled milonga" before it's saved (owner's request, 2026-12-05).
     - Built: clicking the name above the list turns it into a text field; Enter or clicking away renames, Escape cancels, and an empty name goes back to the file's. The name is saved in the file as `title` (format 7; older files have none), and the file keeps its own name: renaming never moves or renames files. Save As suggests the name as the file name, with the characters macOS or Windows refuse turned into "-" (and no trailing dots or spaces). A hand-edited `title` is trimmed on load, and a blank one means none. A rename belongs to the milonga it started in: the field closes if another milonga opens. ⌘S, ⌘N and ⌘O first finish any field being typed in (the name, or a side-panel field), so Save keeps what was typed and New and Open ask about it.
   - ✅ Double-click a track to play (owner's request, 2026-12-05; clarified 2026-12-08): double-clicking a track selects it (the side panel shows it) and plays the milonga from its start, exactly like its "Play from here" button, whether or not something is playing (the playing track starts over too). A missing track can't be played, and a double-click on the row's 🎧 button only previews. While the setting is on, the double-click doesn't also select the word under the pointer (its second press is cancelled; dragging across text still selects). (A first version that left the playing track alone was rolled back.)
     - It's a setting, on by default: "Double-click a track to start playing", in a Settings window opened from the app's menu (DJ Milongón → Settings…, ⌘,). It's the first of the DJ's preferences (`Preferences` in `settings.rs`): they belong to the app, in `settings.json`, never in a milonga. A settings file from before has it on. Commands `preferences` and `preferences_set`; the menu item brings the main window forward and sends it `open-settings`. The Settings window is modal: what's behind it is `inert`, and the window-wide keys (⌘N/⌘O/⌘S, Delete, Escape) leave the milonga alone while it's open. Preference changes go to Rust one at a time, and only the latest answer is shown.
   - ✅ Bug (owner's report, 2026-12-05): pressing New or opening another milonga (Open, or dropping a `.milonga` file) while a track plays replaced the milonga, but the track kept playing to its end. Now it asks first:
     - New: "The current milonga is playing. Stop and create a new one?"; Open: the same question, ending "Stop and open another one?". Buttons: Yes and Cancel.
     - Yes stops playback, closes the display window if it's open, then creates or opens the milonga. Cancel changes nothing.
     - Save and Save As never affect playback or the display.
     - Built: it asks only while the milonga plays, not while it's paused (owner's call, 2026-12-06: Pause is the DJ's only way to stop, so asking then would be heavy-handed), and before the unsaved-changes question. A paused track is cleared from the player without asking (the display stays open), so nothing of the old milonga is left to resume. `milonga_new` and `milonga_open` take `stop` (the DJ said Yes) and return `Replaced`. Rust has the last word on whether the music plays, since the player bar can be a moment behind (just after Resume): without `stop` it refuses while playing, changing nothing, and the UI asks then. With `stop`, Rust stops playback and closes the display (best effort) only once the new milonga is in place, so a cancelled Open dialog or a file that fails to open stops nothing. `Player::replaced` holds the rule: refuse while playing without `stop`, otherwise stop whatever plays or is paused. (The old "let the playing item finish" path is gone.)
   - ✅ Running times (owner's request, 2026-12-05), each with no heading:
     - Each tanda's header shows the tanda's total time at the far right, lined up with the tracks' Time column: its tracks plus the gaps between them (the milonga's "Between tracks of a tanda" setting).
     - The milonga's total time goes in the summary with the counts of tandas and tracks (owner's call, 2026-12-05), e.g. "14 tandas, 132 tracks, 1:23:13 (without cortinas)": all the tanda tracks plus the gaps between the tracks of each tanda, never the cortinas.
     - Gaps count as the gap setting's time between each pair of tracks in a tanda. "Minimum gap" counts the same as "Fixed gap" (owner's call), ignoring the silence already in the files.
     - Built: Rust derives them (`RunningTime`, `tanda_time` and `milonga_time` in `metadata/derive.rs`) as `time` in each `TandaView` and in `MilongaView`. A track of unknown length (missing or unreadable file) adds nothing but is counted, and the time then shows a "+" (hanging past the digits, so they stay aligned) with a tooltip, also read by screen readers ("Not counting 1 track of unknown length"). Gaps count only between tracks that play: a missing file is skipped, gap and all, while an unreadable one may still play, so its gaps stay. The header rounds the exact total once, so it can differ by a second from adding up the rounded track times. An empty tanda shows no time, and an empty milonga's summary shows only its counts. Times from an hour on read h:mm:ss.
   - On Windows, give Settings a way in: the Settings… menu item is macOS-only (an app-wide menu on Windows would also put a menu bar on the display window), so add e.g. a button in the main window's header, or a menu on the main window only.
   - On Windows, check that drop targets highlight under the cursor. Tauri passes the platform's drag position through unconverted: Windows reports physical pixels (divided by the scale factor), macOS points (see the decision log). See `toCssPixels` in `src/ipc/fileDrop.ts`.

## Claude Code agents (`<project>/.claude/agents/`)

Kept deliberately small. Most coding happens in the main session, so you see and learn from it.

1. **`test-runner`** (Bash, Read, Grep; Sonnet): runs `cargo test` and `npm test` or a subset of them, and reports only the failures and their likely cause.
2. **`test-writer`** (Read, Write, Edit, Bash): writes Rust and Vitest tests in the project's conventions, using the fixture audio files. It focuses on derivation rules, override layering, milonga file round-trips and the playback state machine.
3. **`code-reviewer`** (read-only): reviews diffs for correctness and **idiomatic Rust and TypeScript**. It explains issues in terms a Java developer will recognize, such as ownership versus GC references, `Result` versus exceptions, and traits versus interfaces, so reviews also teach the languages.

Also set up:

- **CLAUDE.md:** commands, architecture summary, the domain glossary (milonga, tanda, cortina, orchestra, style), and conventions.
- **Hooks:** run `cargo fmt` and `prettier` after edits, and `cargo clippy` and `eslint` before commit.
- Use the built-in `/code-review` for larger changes.

## Open details (sensible defaults, can be changed during the build)

- **Audio formats:** MP3, FLAC, M4A/AAC, WAV and OGG.

## Verification

- `cargo test`: derivation rules, for example that a single shared singer is shown, mixed singers are hidden, and the year range is "1939 – 1943"; override precedence; milonga file round-trip (including YAML strings like `no` and `1939`, and loading v1 files); tracks whose orchestra differs from the tanda's are flagged in the display payload; missing-file detection; the fade-then-silence state transitions; tag writes on fixture copies.
- `npm test`: track drop, tanda editor, cortina placeholder rendering, and override editing, with the Tauri connection to Rust mocked.
- `npm run coverage` and `npm run coverage:rust`: every test, failing below the minimum coverage (also run by the pre-commit hook).
- Manual check with `npm run tauri dev`:
  - Build a milonga of 3 tandas with cortinas.
  - Play it on the speakers while previewing on headphones.
  - Fade a cortina and hear 1 second of silence.
  - Confirm the display window on a second monitor shows the correct tanda info, the ordered track list with the current track highlighted, and a different orchestra next to any track that has one.
  - Save, reopen and confirm everything persists.

## Decision log

- **Stack:** Tauri 2 (Rust core with a React + TypeScript UI). Chosen over Electron, Avalonia and PySide6 because:
  - It gives reliable control of two audio devices (main plus headphone preview).
  - It has strong tag libraries (lofty).
  - Apps are small, and one codebase targets Mac and Windows.
- **Milonga file format:** first pretty-printed JSON (schema 1, milestone 3); changed to YAML in schema 2 at the owner's request (2026-12-01), so files are pleasant to read.
  - Crate: `serde-saphyr` (YAML 1.2 parser, actively maintained). `serde_yaml` is archived and its forks (`serde_norway`, `serde_yaml_ng`) haven't changed since 2024; `serde_yml` is still 0.0.x.
  - YAML's implicit-typing trap (`no` becoming `false`, `1939` a number) is handled: YAML 1.2 doesn't treat `no`/`yes` as booleans, the app reads into typed structs, and the writer quotes ambiguous strings. A round-trip test covers the tricky cases.
  - Schema 1 JSON files still load: JSON is valid YAML, so the same parser reads them and `file.rs` converts them.
- **Milonga file layout (schema 2):** one ordered `items` list (`type: tanda` with its tracks, `type: cortina` with an optional path) instead of separate `tandas` and `cortinas` lists. The file reads in play order and can hold other item kinds or layouts later without another format change. For now the app still enforces the classic layout (exactly one cortina slot between tandas) in `Milonga::check`.
- **One repository** for frontend and backend. Tauri builds them into one app, and the IPC contract (types generated by `ts-rs`) must change on both sides in the same commit.
- **Track references:** absolute paths only. Re-linking across machines was judged possibly fragile and deferred (the owner's call). On 2026-12-05 the owner asked for it in milestone 7, as a manual Repair action (search a chosen folder by file name, best folder match wins).
- **Cortinas:** never auto-inserted. They play in full by default; a manual fade runs over the configurable fade time and is followed by 1s of silence.
- **Custom tags need native lofty tags (milestone 2):** lofty 0.25's generic `Tag` drops keys it doesn't know (such as `SINGER`), so `tracks/tags.rs` reads each file with its concrete type and looks custom fields up in the native tag: ID3v2 `TXXX`, Vorbis comments, or MP4 `----:com.apple.iTunes:` freeform atoms.
- **No library; drag from Finder (milestone 2, owner's call, 2026-11-30):** a separate library pane with Add folder / Add files buttons and a sources list was extra steps. Tracks are dragged from Finder straight into the milonga. The SQLite index, sources, rescan, the library grid and search, `rusqlite`, TanStack Table/Virtual and the dialog plugin were removed; tag reading and folder scanning were kept. Trade-off: there's no searching the whole collection by orchestra, singer or year; the DJ finds tracks through their Finder folder layout. Tags are read on every drop (fast enough for folders of hundreds of tracks); add a cache only if large drops prove slow.
- **Milonga file = references + overrides only (milestone 3):** "Tanda metadata is stored in the milonga file" is read as: the DJ's overrides are stored; derived values are recomputed from the tags on every open, so they can't go stale. Trade-off: a track whose file is missing shows only its file name until it's found again.
- **Finder drop positions on macOS (milestone 3):** Tauri labels the drag position "physical" but passes wry's value through unconverted. On macOS that is in points (not pixels) and measured from the top of the native webview. On macOS 27 the webview covers the title bar while WebKit lays the page out below it, so drops landed ~30 pt low. The fix measures the inset at the start of each drag as the webview's height (`getCurrentWebview().size()` / scale) minus the page height (`window.innerHeight`); it is 0 when the page fills the webview, so nothing is hard-coded per machine or OS version. Only tanda, cortina-slot and new-tanda zones are drop targets; a drop anywhere else adds nothing and says where to drop.
- **Track objects in the file (later, owner's note 2026-12-01):** a cortina item stores its `path` directly. A future schema may wrap paths in a track object (as tanda tracks already are) to hold more per-occurrence data, such as temporary metadata. Do it in a later milestone with a schema bump.
- **Moving a tanda and its cortina (milestone 4, owner's call):** cortina slots belong to the gaps between tandas, so reordering tandas leaves the cortina sequence in place.
- **Style is per tanda, not per track (milestone 4, owner's call, 2026-12-01):** style tags are unreliable (one test file had the singer in Grouping), and style describes a tanda. Tracks have no style; a tanda's style defaults to Traditional and is chosen from Traditional / Nuevo / Alternative. The tag mapping no longer has a style field. File schema 3 drops track `style` overrides (ignored when loading schema 2) and allows `year: ''` to hide a wrong year.
- **No move buttons (milestone 4, owner's call):** reordering is by dragging; the panel keeps only "Remove from milonga" / "Remove tanda".
- **Editing in a side panel (milestone 4, owner's call):** chosen over inline cell editing and a properties dialog, because it shows the file's value next to the override and leaves the milonga visible.
- **ts-rs bindings are committed (milestone 2):** they're written to `src/ipc/bindings/` by `cargo test` (configured in `.cargo/config.toml`), excluded from prettier, and committed so the frontend builds without running cargo first.
- **Playback design (milestone 5):** one custom rodio `Source` per output (the deck) instead of rodio's `Player` queue. The deck switches to the queued file sample-accurately (gapless), inserts gap silence, and runs the fade per sample; the controller can replace the queued file at any time, so edits during playback change what's next. rodio's queue can't remove a queued source without clearing everything. Playing items are followed by a runtime-only id on each track and cortina slot (not saved, not part of equality).
- **No Stop button (milestone 5, owner's call):** the transport is Play/Pause only, so a mis-click never loses the place. The main output's device can change while paused (the paused track is reloaded on the new device at the same position, still paused), not while music plays. The position bar spans the player bar and is a slider: drag it to move within the playing track or cortina.
- **rodio quirks (milestone 5):** with gapless trimming, an MP3's first decoded span can be empty, which rodio's format converter treats as the end of the file (the whole file played as nothing); `loader.rs` wraps decoders so they report no spans. symphonia doesn't trim AAC encoder padding, so M4A tracks keep ~50 ms of extra silence. rodio resamples by linear interpolation, hence opening devices at 44.1 kHz when they support it.
- **Code-quality review (between milestones 5 and 6, 2026-12-02):** coverage measured, SOLID and dependencies reviewed. Changes:
  - **Coverage gate:** `npm run coverage` (Vitest, 90% lines) and `npm run coverage:rust` (cargo-llvm-cov, 95% lines) run in the pre-commit hook with every test. Not 100%: what's left is mostly I/O error branches that can't be caused on purpose. Excluded from the Rust gate: `main.rs`, `lib.rs` and `commands.rs` (Tauri wiring), `playback/device.rs` (sound hardware), and test helpers.
  - **No module cycles:** `session.rs` moved out of `milonga/` (it uses metadata, tracks and the model), and the default fade time moved from `playback` into the milonga model. Layers, bottom up: `tracks`, `milonga` → `metadata` → `playback`, `session` → `commands`. In the UI, `player/` no longer imports `milonga/`: `App` passes the view and the start position to the player bar; `formatDuration` moved to `src/shared/`.
  - **Testable outputs:** device handling moved out of `commands.rs` into `playback/outputs.rs`, which opens devices through an `OutputOpener` trait (`device.rs` is the real one; tests use a fake). Settings got a `SettingsStore`, with its own lock (last in the lock order).
  - **Less duplication:** both controllers own a `DeckDriver` (`playback/control.rs`) for their deck link, item numbers and file loading. Silence measuring is its own trait (`SilenceMeter`) with a cache, instead of a second method on `Loader`.
  - **Smaller files:** the side panel is split into one file per panel (`src/milonga/panel/`).
  - **Dependencies:** removed the unused opener plugin (Rust, npm and its permission). The duplicate crate versions all come from Tauri and symphonia; Cargo links them side by side, so they cost size, not conflicts. The pre-1.0 crates (rodio, lofty, serde-saphyr) are each used in only a few files, which limits the work an upgrade can cause.
- **Display window (milestone 6, owner's call, 2026-12-04):** besides the current tanda, the display shows the previous and next tandas, and during a cortina its title and artist with the next tanda. Fields show only when the tanda has them. The display is computed in Rust (`display.rs`) and sent only when it changes, not with every position tick.
- **Display look (milestone 6, 2026-12-05):** the owner asked for a background image, a font choice (default Lobster) and main text and highlight colors, then for a background color around an image fitted without cropping. First kept app-wide; the owner then asked for it to be saved in the milonga (file format 5). A per-tanda image, such as the orchestra's photo, could be added later. Fonts are a bundled list rather than any installed font, so the display looks the same on any machine and nothing needs the internet.
- **Git:** work on `main` during the early phase. Ask the owner before introducing feature branches.
- **Fade time belongs to each milonga (2026-12-08, owner's call):** first built as an app-wide default that a milonga could override (a milonga without its own fade time followed the default, even as it changed). Reversed the same day: every milonga has its own fade time, saved in its file (`cortinaFadeMs`, format 8). The app's default only seeds a new milonga, or one opened from a file without a fade time; changing it changes no milonga.
