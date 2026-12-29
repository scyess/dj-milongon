import { mockIPC } from "@tauri-apps/api/mocks";
import { vi } from "vitest";
import type { DropResult } from "../ipc/bindings/DropResult";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { Replaced } from "../ipc/bindings/Replaced";
import type { TandaView } from "../ipc/bindings/TandaView";
import type { Track } from "../ipc/bindings/Track";
import type { TrackOverrides } from "../ipc/bindings/TrackOverrides";
import type { TrackView } from "../ipc/bindings/TrackView";
import type { FileDropHandlers, Point } from "../ipc/fileDrop";
import { LOOK } from "./display";

let lastId = 0;
/** A fresh id, as Rust gives each tanda, track and cortina slot. */
export const nextId = () => ++lastId;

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
    durationMs: 181_000,
    bitrateKbps: 320,
    bpm: null,
    tagError: null,
    sources: {
      title: { kind: "title" },
      orchestra: { kind: "artist" },
      singer: { kind: "custom", name: "SINGER" },
      album: { kind: "album" },
      year: { kind: "date" },
      genre: { kind: "genre" },
    },
    ...overrides,
  };
}

/** A track view; `fields` sets both the tags and what's shown, unless `overrides` change it. */
export function makeTrackView(
  fields: Partial<Track> = {},
  missing = false,
  overrides: TrackOverrides = {},
): TrackView {
  const tags = makeTrack(fields);
  const shown: Track = { ...tags };
  for (const [key, value] of Object.entries(overrides)) {
    if (value !== null && value !== undefined) {
      (shown as Record<string, unknown>)[key] = value === "" ? null : value;
    }
  }
  return { id: nextId(), track: shown, tags, overrides, missing };
}

/** A Pugliese/Morán tanda of the given titles, with the header Rust would derive. */
export function makeTanda(titles: string[], info: Partial<TandaView["info"]> = {}): TandaView {
  const header = {
    orchestra: "Osvaldo Pugliese",
    singer: "Alberto Morán",
    years: "1944",
    genre: "Tango",
    style: "Traditional",
    ...info,
  };
  const tracks = titles.map((title) => makeTrackView({ title }));
  return {
    id: nextId(),
    info: header,
    // A copy: tests change `info` to simulate overrides, and `derived` must not follow.
    derived: { ...header },
    overrides: {},
    // Rust leaves the default (the milonga's look) out.
    display: {},
    removalLosesCortina: false,
    // By its place, which only the view knows: makeView fills them in.
    label: "",
    placeLabel: "",
    tracks,
    // As Rust would time them with no gap.
    time: { ms: tracks.reduce((sum, t) => sum + (t.track.durationMs ?? 0), 0), unknown: 0 },
    // As Rust says with no tracks per tanda set: 3 or 4.
    incomplete: tracks.length < 3 || tracks.length > 4,
  };
}

/** A view; each cortina slot's id is its cortina's, or a fresh one if empty (as in Rust). */
export function makeView(overrides: Partial<MilongaView> = {}): MilongaView {
  // As Rust calls them: by name, or "Tanda N" by place.
  const tandas = (overrides.tandas ?? []).map((tanda, i) => ({
    ...tanda,
    label: tanda.label || tanda.name || `Tanda ${i + 1}`,
    placeLabel: tanda.placeLabel || `Tanda ${i + 1}`,
  }));
  const cortinas = overrides.cortinas ?? tandas.slice(1).map(() => null);
  return {
    name: "Untitled milonga",
    path: null,
    dirty: false,
    fadeMs: 3000,
    trackGap: { mode: "none" },
    display: LOOK,
    cortinas,
    cortinaIds: cortinas.map((cortina) => cortina?.id ?? nextId()),
    cortinaLooks: cortinas.map(() => ({})),
    canClearEmptyTandas: false,
    tandaSizes: [],
    timeCountsCortinas: false,
    time: {
      ms: tandas.reduce((sum, t) => sum + t.time.ms, 0),
      unknown: tandas.reduce((sum, t) => sum + t.time.unknown, 0),
    },
    ...overrides,
    tandas,
  };
}

/**
 * `view` with the ids of `earlier`'s items, position by position: Rust's
 * answer to a change that moves nothing (an edit of a field, a re-read).
 */
export function sameItems(earlier: MilongaView, view: MilongaView): MilongaView {
  return {
    ...view,
    tandas: view.tandas.map((tanda, t) => ({
      ...tanda,
      id: earlier.tandas[t]?.id ?? tanda.id,
      tracks: tanda.tracks.map((track, i) => ({
        ...track,
        id: earlier.tandas[t]?.tracks[i]?.id ?? track.id,
      })),
    })),
    cortinas: view.cortinas.map(
      (cortina, slot) => cortina && { ...cortina, id: earlier.cortinaIds[slot] ?? cortina.id },
    ),
    cortinaIds: view.cortinaIds.map((id, slot) => earlier.cortinaIds[slot] ?? id),
  };
}

/** Rust's answer to New or Open once the milonga has been replaced. */
export function done(view: MilongaView): Replaced {
  return { kind: "done", view };
}

export function makeDropResult(view: MilongaView, overrides: Partial<DropResult> = {}): DropResult {
  return { view, added: 1, skipped: 0, unused: 0, ...overrides };
}

type Handler = (args: Record<string, unknown>) => unknown;

/**
 * What every test's Rust answers unless it says otherwise: the milonga
 * pane telling it the selection (the library's ➡ goes by it), as each one
 * renders.
 */
const QUIET: Record<string, Handler> = { milonga_select: () => null };

/**
 * A fake Rust backend. `handlers` answers commands by name; unlisted
 * commands fail the test (but those in `QUIET`). Every call is recorded in
 * the returned array.
 *
 * Dialogs go through IPC too: `plugin:dialog|open` and `plugin:dialog|save`
 * return a path or null; `plugin:dialog|message` returns the clicked
 * button's label (for our unsaved-changes question, "Save Milonga and Close", "Discard Changes" or "Cancel").
 *
 * Events are mocked too: what the UI `listen`s to, a test can `emit`.
 */
export function fakeBackend(handlers: Record<string, Handler>) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC(
    async (cmd, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args });
      const handler = handlers[cmd] ?? QUIET[cmd];
      if (!handler) throw new Error(`unexpected command ${cmd}`);
      return handler(args);
    },
    // `listen` works, and the test can `emit` events as if from Rust.
    { shouldMockEvents: true },
  );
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
