import { vi } from "vitest";
import type { DroppedTracks } from "../ipc/bindings/DroppedTracks";
import type { Track } from "../ipc/bindings/Track";
import type { FileDropHandlers } from "../ipc/tracks";

/** A track with every field set; override what the test cares about. */
export function makeTrack(overrides: Partial<Track> = {}): Track {
  const title = overrides.title ?? "Recuerdo";
  return {
    path: `/music/${title}.mp3`,
    title,
    orchestra: "Osvaldo Pugliese",
    singer: null,
    album: "Ausencia",
    year: 1944,
    genre: "Tango",
    style: "Traditional",
    durationMs: 181_000,
    tagError: null,
    ...overrides,
  };
}

export function makeDropped(tracks: Track[], skipped = 0): DroppedTracks {
  return { tracks, skipped };
}

/**
 * Stands in for Tauri's native drag and drop, which needs a real window.
 * Use with `vi.mock("../ipc/tracks", ...)`: the component registers its
 * handlers, and the test calls `fakeDrop.drop([...])` to simulate Finder.
 */
export function createFakeDrop() {
  let handlers: FileDropHandlers | null = null;
  const fake = {
    onFileDrop: vi.fn(async (h: FileDropHandlers) => {
      handlers = h;
      return () => {
        handlers = null;
      };
    }),
    enter: () => handlers?.onEnter(),
    leave: () => handlers?.onLeave(),
    drop: (paths: string[]) => handlers?.onDrop(paths),
  };
  return fake;
}
