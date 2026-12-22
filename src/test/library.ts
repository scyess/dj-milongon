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
    missing: false,
    ...overrides,
  };
}

/** Answers the library's commands, for a library of `tracks` (none by default). */
export function libraryHandlers(tracks: LibraryTrack[] = []) {
  return {
    library_view: () => ({ tracks }),
  };
}
