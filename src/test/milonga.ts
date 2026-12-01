import { mockIPC } from "@tauri-apps/api/mocks";
import { vi } from "vitest";
import type { DropResult } from "../ipc/bindings/DropResult";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TandaView } from "../ipc/bindings/TandaView";
import type { Track } from "../ipc/bindings/Track";
import type { TrackView } from "../ipc/bindings/TrackView";
import type { FileDropHandlers, Point } from "../ipc/fileDrop";

/** A track with every field set; override what the test cares about. */
export function makeTrack(overrides: Partial<Track> = {}): Track {
  const title = overrides.title ?? "Recuerdo";
  return {
    path: `/music/${title}.mp3`,
    title,
    orchestra: "Osvaldo Pugliese",
    singer: "Alberto Morán",
    album: "Ausencia",
    year: 1944,
    genre: "Tango",
    style: "Traditional",
    durationMs: 181_000,
    tagError: null,
    ...overrides,
  };
}

export function makeTrackView(overrides: Partial<Track> = {}, missing = false): TrackView {
  return { track: makeTrack(overrides), missing };
}

/** A Pugliese/Morán tanda of the given titles, with the header Rust would derive. */
export function makeTanda(titles: string[], info: Partial<TandaView["info"]> = {}): TandaView {
  return {
    info: {
      orchestra: "Osvaldo Pugliese",
      singer: "Alberto Morán",
      years: "1944",
      genre: "Tango",
      style: "Traditional",
      ...info,
    },
    tracks: titles.map((title) => makeTrackView({ title })),
  };
}

export function makeView(overrides: Partial<MilongaView> = {}): MilongaView {
  const tandas = overrides.tandas ?? [];
  return {
    name: "Untitled milonga",
    path: null,
    dirty: false,
    tandas,
    cortinas: tandas.slice(1).map(() => null),
    ...overrides,
  };
}

export function makeDropResult(view: MilongaView, overrides: Partial<DropResult> = {}): DropResult {
  return { view, added: 1, skipped: 0, unused: 0, ...overrides };
}

type Handler = (args: Record<string, unknown>) => unknown;

/**
 * A fake Rust backend. `handlers` answers commands by name; unlisted
 * commands fail the test. Every call is recorded in the returned array.
 *
 * Dialogs go through IPC too: `plugin:dialog|open` and `plugin:dialog|save`
 * return a path or null; `plugin:dialog|message` returns the clicked
 * button's label ("Discard" or "Cancel" for our unsaved-changes question).
 */
export function fakeBackend(handlers: Record<string, Handler>) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    const handler = handlers[cmd];
    if (!handler) throw new Error(`unexpected command ${cmd}`);
    return handler(args);
  });
  return calls;
}

/**
 * Stands in for Tauri's native drag and drop, which needs a real window.
 * Use with `vi.mock("../ipc/fileDrop", ...)`: the component registers its
 * handlers, and the test calls `drop(...)` to simulate Finder.
 */
export function createFakeDrop() {
  let handlers: FileDropHandlers | null = null;
  const at: Point = { x: 10, y: 10 };
  return {
    onFileDrop: vi.fn(async (h: FileDropHandlers) => {
      handlers = h;
      return () => {
        handlers = null;
      };
    }),
    over: () => handlers?.onOver(at),
    leave: () => handlers?.onLeave(),
    drop: (paths: string[]) => handlers?.onDrop(paths, at),
  };
}

/** Makes the next drops land on `element` (or on nothing, with null). */
export function aimAt(element: Element | null) {
  vi.spyOn(document, "elementFromPoint").mockReturnValue(element);
}
