import { create } from "zustand";
import type { LibraryAdded } from "../ipc/bindings/LibraryAdded";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { LibraryUndone } from "../ipc/bindings/LibraryUndone";
import * as ipc from "../ipc/library";
import type { ClickMode } from "../shared/clickMode";
import { message } from "../shared/message";

/** How long a notice ("Added 14 tracks to the library.") stays, in ms. */
export const NOTICE_MS = 5000;

const tracks = (n: number) => `${n} ${n === 1 ? "track" : "tracks"}`;

/** The line shown when the open milonga added tracks to the library. */
export function describeAdded(added: number): string {
  return `Added ${tracks(added)} to the library.`;
}

/** What adding dropped or chosen files and folders did. */
export function describeAdd({ added, already, skipped }: LibraryAdded): string {
  const parts = [];
  if (added > 0) parts.push(describeAdded(added));
  else if (already > 0)
    parts.push(`${already === 1 ? "That track is" : "Those tracks are"} in the library already.`);
  else parts.push("No audio files to add.");
  if (added > 0 && already > 0)
    parts.push(`${already} ${already === 1 ? "was" : "were"} in it already.`);
  if (skipped > 0)
    parts.push(`${skipped} ${skipped === 1 ? "item wasn't" : "items weren't"} audio.`);
  return parts.join(" ");
}

/** What removing did: `removed` tracks, `fromMilonga` of them from the milonga too. */
export function describeRemoval(removed: number, fromMilonga: number): string {
  const milonga =
    fromMilonga === 0
      ? ""
      : fromMilonga === removed
        ? " and the milonga"
        : ` (${fromMilonga} from the milonga too)`;
  return `Removed ${tracks(removed)} from the library${milonga}.`;
}

/** What Undo or Redo did ("Undone: Remove from Library."). */
export function describeStep(done: string, { action, kept }: LibraryUndone): string {
  const them = kept === 1 ? "it" : "them";
  const stayed = kept > 0 ? ` ${tracks(kept)} stayed: the milonga has ${them}.` : "";
  return `${done}: ${action}.${stayed}`;
}

/** Told when a library change changed the open milonga too (App wires it to the milonga). */
let milongaChanged: () => void = () => {};

/** Says what to do when a change to the library changed the open milonga too. */
export function whenMilongaChanges(then: () => void) {
  milongaChanged = then;
}

/**
 * The Playlist Library, as Rust keeps it (one for the app, not any
 * milonga's): asked for at startup and again whenever it changes. The
 * selected tracks (by path) are the page's own.
 */
export type LibraryState = {
  /** In path order; null until it's arrived. */
  tracks: LibraryTrack[] | null;
  error: string | null;
  /** What went wrong with the library's file, from Rust (changes not saved, say). */
  problem: string | null;
  /** "Added 14 tracks to the library.", for a few seconds. */
  notice: string | null;
  /** The selected tracks, by path. */
  selected: string[];
  /** The track Shift-clicks (and Shift-arrows) count from. */
  anchor: string | null;
  /** The track the arrow keys move from (the last one clicked or moved to). */
  cursor: string | null;
  /** Adding or removing: its buttons wait. */
  busy: boolean;
  load: () => Promise<void>;
  /** Rust said it changed: asks for it again, and says how many the milonga added. */
  changed: (added: number) => Promise<void>;
  /** A track clicked: alone, ⌘ (added or taken out), or Shift (a range from the anchor). */
  click: (path: string, mode: ClickMode) => void;
  /** ⌘A: every track. */
  selectAll: () => void;
  /** The arrow keys: the next track up or down selected (`extend`: Shift, the range grows). */
  move: (by: 1 | -1, extend: boolean) => void;
  clearSelection: () => void;
  /** Adds files and folders (dropped, or chosen with `addFolders`). */
  add: (paths: string[]) => Promise<void>;
  /** "Add Folder…": asks which folders, then adds them. */
  addFolders: () => Promise<void>;
  /** Removes the selected tracks, asking first if the open milonga has any of them. */
  removeSelected: () => Promise<void>;
  undo: () => Promise<void>;
  redo: () => Promise<void>;
};

export const initialLibraryState = {
  tracks: null,
  error: null,
  problem: null,
  notice: null,
  selected: [],
  anchor: null,
  cursor: null,
  busy: false,
} satisfies Partial<LibraryState>;

export const useLibraryStore = create<LibraryState>()((set, get) => {
  /** Counts loads: an answer to any but the latest is out of date. */
  let latest = 0;
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  const notify = (notice: string) => {
    clearTimeout(noticeTimer);
    set({ notice });
    noticeTimer = setTimeout(() => set({ notice: null }), NOTICE_MS);
  };

  const order = () => (get().tracks ?? []).map((track) => track.path);

  /** How many changes are on their way: busy until the last is done. */
  let running = 0;

  /** Runs `work`, the buttons waiting meanwhile; a failure is shown. */
  const busy = async (work: () => Promise<void>) => {
    running += 1;
    set({ busy: true, error: null });
    try {
      await work();
    } catch (err) {
      set({ error: message(err) });
    } finally {
      running -= 1;
      set({ busy: running > 0 });
    }
  };

  const step = async (run: () => Promise<LibraryUndone>, done: string) => {
    const result = await run();
    if (!result.action) return;
    notify(describeStep(done, result));
    await get().load();
    if (result.milongaChanged) milongaChanged();
  };

  return {
    ...initialLibraryState,

    load: async () => {
      const mine = ++latest;
      try {
        const view = await ipc.getLibrary();
        if (mine !== latest) return;
        // The selection keeps only tracks still there.
        const there = new Set(view.tracks.map((track) => track.path));
        const kept = (path: string | null) => (path !== null && there.has(path) ? path : null);
        const { selected, anchor, cursor } = get();
        set({
          tracks: view.tracks,
          problem: view.problem ?? null,
          error: null,
          selected: selected.filter((path) => there.has(path)),
          anchor: kept(anchor),
          cursor: kept(cursor),
        });
      } catch (err) {
        if (mine === latest) set({ error: message(err) });
      }
    },

    changed: async (added) => {
      if (added > 0) notify(describeAdded(added));
      await get().load();
    },

    click: (path, mode) => {
      const { selected, anchor } = get();
      if (mode === "toggle") {
        const next = selected.includes(path)
          ? selected.filter((p) => p !== path)
          : [...selected, path];
        set({ selected: next, anchor: path, cursor: path });
        return;
      }
      const paths = order();
      const [from, to] = [anchor === null ? -1 : paths.indexOf(anchor), paths.indexOf(path)];
      if (mode === "range" && from >= 0 && to >= 0) {
        const [low, high] = from <= to ? [from, to] : [to, from];
        set({ selected: paths.slice(low, high + 1), cursor: path });
        return;
      }
      set({ selected: [path], anchor: path, cursor: path });
    },

    selectAll: () => set({ selected: order() }),

    move: (by, extend) => {
      const paths = order();
      if (paths.length === 0) return;
      const { cursor } = get();
      const at = cursor === null ? -1 : paths.indexOf(cursor);
      const index = at < 0 ? (by > 0 ? 0 : paths.length - 1) : at + by;
      const next = paths[Math.min(Math.max(index, 0), paths.length - 1)];
      get().click(next, extend ? "range" : "only");
    },

    clearSelection: () => set({ selected: [], anchor: null, cursor: null }),

    add: (paths) =>
      busy(async () => {
        const added = await ipc.addToLibrary(paths);
        notify(describeAdd(added));
        await get().load();
      }),

    addFolders: async () => {
      const folders = await ipc.pickLibraryFolders();
      if (folders && folders.length > 0) await get().add(folders);
    },

    removeSelected: () => {
      const paths = get().selected;
      if (paths.length === 0) return Promise.resolve();
      if (get().busy) {
        notify("The library is busy (adding, say): remove them once it's done.");
        return Promise.resolve();
      }
      return busy(async () => {
        let removal = await ipc.removeFromLibrary(paths, false);
        if (removal.kind === "ask") {
          if (!(await ipc.confirmRemoval(paths.length, removal.inMilonga))) return;
          removal = await ipc.removeFromLibrary(paths, true);
        }
        if (removal.kind !== "done") return;
        notify(describeRemoval(removal.removed, removal.fromMilonga));
        set({ selected: [], anchor: null, cursor: null });
        await get().load();
        if (removal.fromMilonga > 0) milongaChanged();
      });
    },

    undo: () => busy(() => step(ipc.undoLibrary, "Undone")),
    redo: () => busy(() => step(ipc.redoLibrary, "Redone")),
  };
});
