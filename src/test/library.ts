import { emit } from "@tauri-apps/api/event";
import type { ImportProgress } from "../ipc/bindings/ImportProgress";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";

/** A library track with every field set; override what the test cares about. */
export function makeLibraryTrack(overrides: Partial<LibraryTrack> = {}): LibraryTrack {
  const title = overrides.title ?? "Recuerdo";
  return {
    path: `/music/${title}.mp3`,
    title,
    orchestra: "Osvaldo Pugliese",
    singer: "Alberto Morán",
    album: "Ausencia",
    year: 1944,
    genre: "Tango",
    durationMs: 181_000,
    bitrateKbps: 320,
    bpm: null,
    missing: false,
    ...overrides,
  };
}

/** Numbers the fake adds' progress, each newer than the last (the page keeps the newest). */
let addSeq = 1_000;

/**
 * `library_add` as Rust answers it: at once, the add going on in the
 * background, its end heard (`library-import`) with these counts.
 */
export function addsInBackground(counts: Partial<ImportProgress>) {
  return () => {
    addSeq += 1;
    void emit("library-import", {
      seq: addSeq,
      looking: false,
      total: 0,
      done: 0,
      added: 0,
      already: 0,
      skipped: 0,
      finished: true,
      cancelled: false,
      ...counts,
    } satisfies ImportProgress);
    return null;
  };
}

/** Answers the library's commands, for a library of `tracks` (none by default): nothing changes. */
export function libraryHandlers(tracks: LibraryTrack[] = []) {
  const nothing = { action: null, kept: 0, milongaChanged: false, notesChanged: false };
  return {
    library_view: () => ({ tracks }),
    library_add: () => null,
    library_add_progress: () => null,
    library_check_progress: () => null,
    library_check_first: () => null,
    library_choose_music: () => null,
    library_nested_folders: () => [],
    library_remove: () => ({ kind: "done", removed: 0, fromMilonga: 0 }),
    library_undo: () => nothing,
    library_redo: () => nothing,
    library_focus: () => null,
    library_notes: () => ({}),
    library_set_comment: () => null,
    library_set_rating: () => null,
    saved_tandas: () => [],
    library_filter: () => ({ orchestra: [], singer: [], genre: [], years: "" }),
    library_filter_set: () => null,
    library_window_is_open: () => false,
    library_milonga_files: () => [],
    library_find_bpm_progress: () => null,
  };
}
