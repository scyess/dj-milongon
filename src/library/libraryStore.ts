import { create } from "zustand";
import type { TagChange } from "../ipc/bindings/TagChange";
import { copyText } from "../ipc/clipboard";
import { writeTrackCell, writeTrackMetadata } from "../ipc/metadata";
import type { TrackColumn } from "../ipc/bindings/TrackColumn";
import { fileName } from "../shared/path";
import type { ImportProgress } from "../ipc/bindings/ImportProgress";
import type { LibraryTrack } from "../ipc/bindings/LibraryTrack";
import type { LibraryUndone } from "../ipc/bindings/LibraryUndone";
import * as ipc from "../ipc/library";
import { showChoiceMenu } from "../ipc/contextMenu";
import type { DropResult } from "../ipc/bindings/DropResult";
import type { DropTarget } from "../ipc/bindings/DropTarget";
import type { ClickMode } from "../shared/clickMode";
import { message } from "../shared/message";
import { WINDOWS } from "../shared/platform";
import { describeRepair } from "../shared/repairNotice";
import { usePreferencesStore } from "../settings/preferencesStore";
import { applyFilter, filtering, NO_FILTER, sameFilter, type LibraryFilter } from "./filter";
import { useNotesStore } from "../notes/notesStore";
import { sameSort } from "../shared/sort";
import { sortTracks, type LibrarySort } from "./sort";

/** How long a notice ("Added 14 tracks to the library.") stays, in ms. */
export const NOTICE_MS = 5000;

const tracks = (n: number) => `${n.toLocaleString()} ${n === 1 ? "track" : "tracks"}`;

/** The line shown when the open milonga added tracks to the library. */
export function describeAdded(added: number): string {
  return `Added ${tracks(added)} to the library.`;
}

/** What adding dropped or chosen files and folders did (cancelled: how far it got). */
export function describeAdd({
  added,
  already,
  skipped,
  cancelled = false,
  total = 0,
}: Pick<ImportProgress, "added" | "already" | "skipped"> &
  Partial<Pick<ImportProgress, "cancelled" | "total">>): string {
  const parts = [];
  if (cancelled) {
    parts.push(`Cancelled, after adding ${tracks(added)} (of ${total.toLocaleString()} found).`);
  } else if (added > 0) parts.push(describeAdded(added));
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
export function describeRemoval(removed: number, fromMilonga: number, kept = 0): string {
  const milonga =
    fromMilonga === 0
      ? ""
      : fromMilonga === removed
        ? " and the milonga"
        : ` (${fromMilonga} from the milonga too)`;
  const stayed = kept === 0 ? "" : ` ${kept} kept: the milonga has ${kept === 1 ? "it" : "them"}.`;
  return `Removed ${tracks(removed)} from the library${milonga}.${stayed}`;
}

/** What Undo or Redo did ("Undone: Remove from Library."). */
export function describeStep(done: string, { action, kept }: LibraryUndone): string {
  const them = kept === 1 ? "it" : "them";
  const stayed = kept > 0 ? ` ${tracks(kept)} stayed: the milonga has ${them}.` : "";
  return `${done}: ${action}.${stayed}`;
}

/** Music is being added (its store says): Remove waits for it (one add is one step to undo). */
let adding: () => boolean = () => false;

/** Says how to know whether music is being added (`importStore.ts` tells it). */
export function whenAdding(isAdding: () => boolean) {
  adding = isAdding;
}

/** Told when a library change changed the open milonga too (App wires it to the milonga). */
let milongaChanged: () => void = () => {};

/** Says what to do when a change to the library changed the open milonga too. */
export function whenMilongaChanges(then: () => void) {
  milongaChanged = then;
}

/** A change to the library (its saved tandas' too) changed the open milonga: it's shown anew. */
export function tellMilongaChanged() {
  milongaChanged();
}

/**
 * The Playlist Library, as Rust keeps it (one for the app, not any
 * milonga's): asked for at startup and again whenever it changes. The
 * selected tracks (by path) are the page's own.
 */
export type LibraryState = {
  /** In path order; null until it's arrived. */
  tracks: LibraryTrack[] | null;
  /** What the filter asks for (the Tracks tab's bar). */
  filter: LibraryFilter;
  /** The tracks the filter shows, in the DJ's sort: what's listed, selected and removed. */
  visible: LibraryTrack[];
  /**
   * The missing tracks among those the filter shows, hidden ("Hide
   * missing") or not: what its button hides or shows again. Counted as the
   * list is made, not at each change to the store.
   */
  missingShown: number;
  error: string | null;
  /** What went wrong with the library's file, from Rust (changes not saved, say). */
  problem: string | null;
  /** "Added 14 tracks to the library.", for a few seconds. */
  notice: string | null;
  /** A rating changed while sorted by rating: re-sorted by `resortNow`. */
  resortWaiting: boolean;
  /**
   * The pointer or the keyboard left the list: a rating's change waiting
   * re-sorts it now, or a change from the background waiting is shown.
   */
  resortNow: () => void;
  /**
   * Changes some of the filter; the selection keeps only tracks still
   * shown. Rust keeps it, the same in the other window showing the library.
   */
  setFilter: (change: Partial<LibraryFilter>) => void;
  clearFilter: () => void;
  /** Asks Rust for the filter (a window opening takes the other's). */
  loadFilter: () => Promise<void>;
  /** The filter as the other window showing the library changed it. */
  adoptFilter: (filter: LibraryFilter) => void;
  /** The files the open milonga refers to: their tracks are marked. */
  inMilonga: ReadonlySet<string>;
  /** The open milonga's files now (from Rust, after each of its changes). */
  takeMilongaFiles: (paths: string[]) => void;
  /** Asks Rust for the open milonga's files. */
  loadMilongaFiles: () => Promise<void>;
  /** The selected tracks, by path (only ones shown). */
  selected: string[];
  /**
   * A track "Show in Library" asked for, selected, until the list has
   * brought it into view and taken the keyboard (it may not be shown yet:
   * the library opening, "Hide missing" being turned off).
   */
  revealing: string | null;
  /**
   * "Show in Library" (the milonga's right-click menu): the track at `path`
   * selected, alone, and brought into view, the keyboard in the list;
   * the filter cleared, or the missing tracks shown, if they hid it (the
   * owner's, 2026-12-28), the notice saying so. Asked before its tracks
   * are here, once they are; one the list hasn't (gone meanwhile): the
   * notice says so.
   */
  reveal: (path: string) => void;
  /** The track Shift-clicks (and Shift-arrows) count from. */
  anchor: string | null;
  /** The track the arrow keys move from (the last one clicked or moved to). */
  cursor: string | null;
  /** Adding or removing: its buttons wait. */
  busy: boolean;
  load: () => Promise<void>;
  /** Rust said it changed: asks for it again, and says how many the milonga added. */
  changed: (added: number, background?: boolean) => Promise<void>;
  /**
   * The pointer is over the list: a change made by work in the background
   * (adding music, looking at its files) waits until it leaves, so the
   * rows hold still under it.
   */
  inUse: boolean;
  /** Such a change waits (`inUse`): its new rows, sort and filter shown by `resortNow`. */
  reloadWaiting: boolean;
  setInUse: (inUse: boolean) => void;
  /** A track clicked: alone, ⌘ (added or taken out), or Shift (a range from the anchor). */
  click: (path: string, mode: ClickMode) => void;
  /** ⌘A: every track. */
  selectAll: () => void;
  /** The arrow keys: the next track up or down selected (`extend`: Shift, the range grows). */
  move: (by: 1 | -1, extend: boolean) => void;
  clearSelection: () => void;
  /**
   * Adds files and folders (dropped, or chosen): a folder's tracks, and its
   * subfolders' too unless `subfolders` is false. In the background,
   * behind an add going on (`importStore.ts` follows it).
   */
  add: (paths: string[], subfolders?: boolean) => Promise<void>;
  /** An add is over: the notice says what it did (and if the filter may hide some). */
  sayAdded: (progress: ImportProgress) => void;
  /**
   * The metadata dialog's "Write changes back to original file" (asked
   * already), from the library: writes `changes` into the file at `path`;
   * Rust tells the library, and the milonga if it has the file. Why it
   * couldn't, if it couldn't (else null).
   */
  writeMetadata: (path: string, changes: TagChange[]) => Promise<string | null>;
  /**
   * A cell edited (its double-click), asked already: `value` (blank:
   * removed) written as the tag behind `column` in the file at `path`.
   * Whether it was; refused, the library's error says why.
   */
  writeCell: (path: string, column: TrackColumn, value: string) => Promise<boolean>;
  /**
   * ➡ or ⌘↵ (milestone 21, item 6): the tracks at `paths` (not a missing
   * one's) into the open milonga, where its selection says; with nothing
   * selected there, a list of its tandas and "New Tanda" opens (at `at`, in
   * the window) to choose from. The notice says what went in.
   */
  send: (paths: string[], at?: { x: number; y: number }) => Promise<void>;
  /**
   * "Copy File Path": the files at `paths` on the system's clipboard, one
   * per line (`windows`: its line ends), whether the File column shows or
   * not (the owner's, 2026-12-28); said in the notice.
   */
  copyPaths: (paths: string[], windows?: boolean) => Promise<void>;
  /** "Add Music" (the Mac): folders and tracks chosen together, then added. */
  addMusic: () => Promise<void>;
  /** "Add Folder" (elsewhere): folders chosen, then added. */
  addFolders: () => Promise<void>;
  /** "Add Tracks" (elsewhere): audio files chosen, then added. */
  addTracks: () => Promise<void>;
  /** Removes the selected tracks, asking first if the open milonga has any of them. */
  removeSelected: () => Promise<void>;
  /**
   * "Try to find missing files" in `folder`: every missing track's, or only
   * the track at `only`'s. Those found take the missing ones' place; the
   * milonga's rows with them are repaired too. A failure is thrown (its
   * button shows it).
   */
  repair: (folder: string, only?: string) => Promise<void>;
  undo: () => Promise<void>;
  redo: () => Promise<void>;
};

export const initialLibraryState = {
  tracks: null,
  resortWaiting: false,
  inUse: false,
  reloadWaiting: false,
  filter: NO_FILTER,
  inMilonga: new Set<string>(),
  visible: [],
  missingShown: 0,
  error: null,
  problem: null,
  notice: null,
  selected: [],
  revealing: null,
  anchor: null,
  cursor: null,
  busy: false,
} satisfies Partial<LibraryState>;

export const useLibraryStore = create<LibraryState>()((set, get) => {
  /** Counts loads: an answer to any but the latest is out of date. */
  let latest = 0;
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  /** ➡ is sending tracks into the milonga (Rust hasn't answered yet). */
  let sending = false;

  const notify = (notice: string) => {
    clearTimeout(noticeTimer);
    set({ notice });
    noticeTimer = setTimeout(() => set({ notice: null }), NOTICE_MS);
  };

  const order = () => get().visible.map((track) => track.path);

  /**
   * `tracks` sorted as the DJ chose: kept until they, the sort, or (sorted
   * by rating) the ratings change (20,000 take a moment).
   */
  let sorted: {
    tracks: LibraryTrack[];
    sort: LibrarySort | null;
    /** The ratings' count, sorted by rating (a comment's change doesn't re-sort). */
    ratings: number | null;
    result: LibraryTrack[];
  } | null = null;
  const sortedNow = (tracks: LibraryTrack[]) => {
    const sort = usePreferencesStore.getState().preferences.librarySort ?? null;
    const notes = useNotesStore.getState();
    const ratings = sort?.by === "rating" ? notes.ratings : null;
    if (sorted?.tracks !== tracks || !sameSort(sorted.sort, sort) || sorted.ratings !== ratings) {
      sorted = { tracks, sort, ratings, result: sortTracks(tracks, sort, notes.notes) };
    }
    return sorted.result;
  };

  /** The filter's changes on their way to Rust, one after the other (so it keeps the last). */
  let sharing: Promise<void> = Promise.resolve();

  /** Shows what `filter` shows, and has Rust keep it if it's new. */
  const filterBy = (filter: LibraryFilter) => {
    const changed = !sameFilter(filter, get().filter);
    set(show(get().tracks ?? [], filter));
    if (!changed) return;
    sharing = sharing
      .then(() => ipc.setLibraryFilter(filter))
      .catch((err: unknown) => set({ error: message(err) }));
  };

  /**
   * What `filter` shows of `tracks`, in the DJ's sort: the selection keeps
   * only tracks shown (the same list if none went, so the list isn't made
   * again for nothing).
   */
  const show = (tracks: LibraryTrack[], filter: LibraryFilter) => {
    const shown = applyFilter(sortedNow(tracks), filter);
    // "Hide missing" (a preference, as the columns are).
    const hide = usePreferencesStore.getState().preferences.libraryHideMissing;
    const missingShown = shown.reduce((n, track) => n + (track.missing ? 1 : 0), 0);
    const visible = hide && missingShown > 0 ? shown.filter((track) => !track.missing) : shown;
    const there = new Set(visible.map((track) => track.path));
    const kept = (path: string | null) => (path !== null && there.has(path) ? path : null);
    const { selected, anchor, cursor } = get();
    const still = selected.filter((path) => there.has(path));
    return {
      filter,
      visible,
      missingShown,
      selected: still.length === selected.length ? selected : still,
      anchor: kept(anchor),
      cursor: kept(cursor),
    };
  };

  /**
   * The library as Rust has it now, the rows shown updated where they are
   * (same order, same rows): the rest waits for the pointer to leave the
   * list (`reloadWaiting`, `resortNow`).
   */
  const loadInPlace = async () => {
    const mine = ++latest;
    try {
      const view = await ipc.getLibrary();
      if (mine !== latest) return;
      const now = new Map(view.tracks.map((track) => [track.path, track]));
      const visible = get().visible.flatMap((track) => now.get(track.path) ?? []);
      set({
        tracks: view.tracks,
        visible,
        problem: view.problem ?? null,
        error: null,
        reloadWaiting: true,
      });
    } catch (err) {
      if (mine === latest) set({ error: message(err) });
    }
  };

  /** Counts the milonga's files taken: an answer asked for before the latest is out of date. */
  let filesSeen = 0;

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

  /**
   * Choosing what to add, in a dialog (not busy meanwhile: the library
   * stays as it is until the DJ answers): one that couldn't open says why.
   */
  const choosing = async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (err) {
      set({ error: message(err) });
    }
  };

  /**
   * Folders or tracks the DJ chose to add: asked first, if a folder has
   * subfolders, whether to add their tracks too (the owner's, 2026-12-26).
   */
  const addChosen = async (paths: string[]) => {
    const nested = await ipc.nestedFolders(paths);
    let subfolders = true;
    if (nested.length > 0) {
      const answer = await ipc.askSubfolders(nested);
      if (answer === null) return;
      subfolders = answer;
    }
    await get().add(paths, subfolders);
  };

  const step = async (run: () => Promise<LibraryUndone>, done: string) => {
    const result = await run();
    if (!result.action) return;
    notify(describeStep(done, result));
    // A comment's edit undone or redone: the comments as they are now.
    await Promise.all([get().load(), useNotesStore.getState().load()]);
    if (result.milongaChanged) milongaChanged();
  };

  return {
    ...initialLibraryState,

    load: async () => {
      const mine = ++latest;
      try {
        const view = await ipc.getLibrary();
        if (mine !== latest) return;
        const first = get().tracks === null;
        set({
          tracks: view.tracks,
          ...show(view.tracks, get().filter),
          problem: view.problem ?? null,
          error: null,
          reloadWaiting: false,
        });
        // "Show in Library" asked for before its tracks were here.
        const waiting = get().revealing;
        if (first && waiting !== null) get().reveal(waiting);
      } catch (err) {
        if (mine === latest) set({ error: message(err) });
      }
    },

    changed: async (added, background = false) => {
      if (added > 0) notify(describeAdded(added));
      // The pointer over the list: work in the background updates the rows
      // shown where they are (a file found missing, tags read again); new
      // rows, the sort and the filter wait for it to leave (`resortNow`).
      if (background && get().inUse) {
        await loadInPlace();
        return;
      }
      await get().load();
    },

    setInUse: (inUse) => set({ inUse }),

    resortNow: () => {
      if (get().reloadWaiting && !get().inUse) {
        set({ reloadWaiting: false, ...show(get().tracks ?? [], get().filter) });
        return;
      }
      if (!get().resortWaiting) return;
      set({ resortWaiting: false, ...show(get().tracks ?? [], get().filter) });
    },

    setFilter: (change) => filterBy({ ...get().filter, ...change }),

    clearFilter: () => filterBy(NO_FILTER),

    loadFilter: async () => {
      try {
        get().adoptFilter(await ipc.getLibraryFilter());
      } catch (err) {
        set({ error: message(err) });
      }
    },

    adoptFilter: (filter) => set(show(get().tracks ?? [], filter)),

    takeMilongaFiles: (paths) => {
      filesSeen += 1;
      const before = get().inMilonga;
      // Sent after every change to the milonga: the list is drawn again
      // only when the files changed.
      if (paths.length === before.size && paths.every((path) => before.has(path))) return;
      set({ inMilonga: new Set(paths) });
    },

    loadMilongaFiles: async () => {
      const seen = filesSeen;
      try {
        const paths = await ipc.getMilongaFiles();
        // An event came first with newer ones (the answer and the event
        // travel apart): it stands.
        if (seen === filesSeen) get().takeMilongaFiles(paths);
      } catch (err) {
        set({ error: message(err) });
      }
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

    reveal: (path) => {
      const { tracks, filter, clearFilter, click } = get();
      const track = tracks?.find((t) => t.path === path);
      const name = `“${fileName(path)}”`;
      // Its tracks not here yet: shown once they are (`load`).
      if (tracks === null) {
        set({ revealing: path });
        return;
      }
      // Not in its list (removed since the menu opened): nothing to show.
      if (!track) {
        set({ revealing: null });
        notify(`${name} isn't in the library.`);
        return;
      }
      const said: string[] = [];
      if (applyFilter([track], filter).length === 0) {
        clearFilter();
        said.push("the filter was cleared");
      }
      const { preferences, change } = usePreferencesStore.getState();
      if (track.missing && preferences.libraryHideMissing) {
        void change({ libraryHideMissing: false });
        said.push("missing tracks are shown again");
      }
      click(path, "only");
      set({ revealing: path });
      if (said.length > 0) {
        const what = said.join(", and ");
        notify(`To show ${name}, ${what}.`);
      }
    },

    move: (by, extend) => {
      const paths = order();
      if (paths.length === 0) return;
      const { cursor } = get();
      const at = cursor === null ? -1 : paths.indexOf(cursor);
      const index = at < 0 ? (by > 0 ? 0 : paths.length - 1) : at + by;
      const next = paths[Math.min(Math.max(index, 0), paths.length - 1)];
      get().click(next, extend ? "range" : "only");
    },

    clearSelection: () => set({ selected: [], anchor: null, cursor: null, revealing: null }),

    add: async (paths, subfolders = true) => {
      try {
        // Rust says how it goes from here (`onAdding`).
        await ipc.addToLibrary(paths, subfolders);
      } catch (err) {
        set({ error: message(err) });
      }
    },

    sayAdded: (progress) => {
      // Added, but perhaps not shown: the DJ is told why.
      const hidden =
        progress.added > 0 && filtering(get().filter) ? " The filter may hide some." : "";
      notify(describeAdd(progress) + hidden);
    },

    writeMetadata: async (path, changes) => {
      try {
        await writeTrackMetadata(path, changes);
      } catch (err) {
        return message(err);
      }
      notify(`Written to the tags of “${fileName(path)}”.`);
      // The milonga in this window (the main one's) shows it too; from the
      // library's own window, Rust tells the main one.
      milongaChanged();
      return null;
    },

    writeCell: async (path, column, value) => {
      try {
        await writeTrackCell(path, column, value);
      } catch (err) {
        set({ error: `Couldn't write the tag of “${fileName(path)}”: ${message(err)}` });
        return false;
      }
      set({ error: null });
      notify(`Written to the tags of “${fileName(path)}”.`);
      // As a metadata write: the milonga in this window shows it too.
      milongaChanged();
      return true;
    },

    send: async (paths, at) => {
      // One at a time: a double-click on ➡ (as on the other cells) sends once.
      if (sending) return;
      const byPath = new Map((get().tracks ?? []).map((track) => [track.path, track]));
      const tracks = paths.filter((path) => byPath.get(path)?.missing === false);
      if (tracks.length === 0) return;
      const done = ({ added, unused }: DropResult) => {
        if (added === 0) {
          notify("Nothing was added to the milonga: its files couldn't be read.");
          return;
        }
        const title = byPath.get(tracks[0])?.title ?? fileName(tracks[0]);
        const what = added === 1 ? `“${title}”` : `${added} tracks`;
        const left =
          unused === 0
            ? ""
            : ` ${unused === 1 ? "1 wasn't" : `${unused} weren't`} used: a cortina slot takes one.`;
        notify(`Added ${what} to the milonga.${left}`);
        // The milonga in this window shows it (from the library's own, Rust tells the main one).
        milongaChanged();
      };
      const failed = (err: unknown) =>
        set({ error: `Couldn't add to the milonga: ${message(err)}` });
      /** Sends them (`target`: the DJ's choice), and says what became of them. */
      const sendTo = async (target: DropTarget | null) => {
        sending = true;
        try {
          return await ipc.sendToMilonga(tracks, target);
        } finally {
          sending = false;
        }
      };
      try {
        const sent = await sendTo(null);
        if (sent.kind === "added") return done(sent.result);
        // Nothing selected to go by: the DJ chooses a tanda, or a new one.
        const { tandas } = sent;
        const choices = tandas.map(({ label, info }) => (info ? `${label} · ${info}` : label));
        await showChoiceMenu(
          [...choices, null, "New Tanda"],
          (index) => {
            const target: DropTarget =
              index < tandas.length ? { kind: "tanda", index } : { kind: "newTanda" };
            sendTo(target).then((chosen) => chosen.kind === "added" && done(chosen.result), failed);
          },
          at,
        );
      } catch (err) {
        failed(err);
      }
    },

    copyPaths: async (paths, windows = WINDOWS) => {
      if (paths.length === 0) return;
      try {
        // Windows' lines end with CR LF (its older text fields want them).
        await copyText(paths.join(windows ? "\r\n" : "\n"));
      } catch (err) {
        set({ error: `Couldn't copy the path: ${message(err)}` });
        return;
      }
      notify(
        paths.length === 1
          ? `Copied the path of “${fileName(paths[0])}”.`
          : `Copied the paths of ${paths.length} tracks.`,
      );
    },

    addMusic: () =>
      choosing(async () => {
        const paths = await ipc.chooseMusic();
        if (paths && paths.length > 0) await addChosen(paths);
      }),

    addFolders: () =>
      choosing(async () => {
        const folders = await ipc.pickLibraryFolders();
        if (folders && folders.length > 0) await addChosen(folders);
      }),

    addTracks: () =>
      choosing(async () => {
        const tracks = await ipc.pickLibraryTracks();
        if (tracks && tracks.length > 0) await get().add(tracks);
      }),

    removeSelected: () => {
      const paths = get().selected;
      if (paths.length === 0) return Promise.resolve();
      if (get().busy || adding()) {
        notify("The library is busy (adding music, say): remove them once it's done.");
        return Promise.resolve();
      }
      return busy(async () => {
        let removal = await ipc.removeFromLibrary(paths, "ask");
        if (removal.kind === "ask") {
          const choice = await ipc.confirmRemoval(paths.length, removal.inMilonga);
          if (choice === "cancel") return;
          // Rust decides which the milonga has, as it is by then.
          removal = await ipc.removeFromLibrary(paths, choice);
        }
        if (removal.kind !== "done") return;
        notify(describeRemoval(removal.removed, removal.fromMilonga, removal.kept));
        set({ selected: [], anchor: null, cursor: null });
        await get().load();
        if (removal.fromMilonga > 0) milongaChanged();
      });
    },

    repair: async (folder, only) => {
      const result = await ipc.repairLibrary(folder, only ?? null);
      await get().load();
      notify(describeRepair(result));
      // The other window hears of it from Rust, as do the comments and the
      // saved tandas that followed the files found.
      if (result.milongaChanged) milongaChanged();
    },

    undo: () => busy(() => step(ipc.undoLibrary, "Undone")),
    redo: () => busy(() => step(ipc.redoLibrary, "Redone")),
  };
});

// The DJ sorted it another way (a header clicked, or the preferences
// arriving at startup), or hid or showed the missing tracks: shown so.
usePreferencesStore.subscribe((now, before) => {
  const sort = now.preferences.librarySort ?? null;
  if (
    sameSort(sort, before.preferences.librarySort ?? null) &&
    now.preferences.libraryHideMissing === before.preferences.libraryHideMissing
  ) {
    return;
  }
  const { tracks, filter, setFilter } = useLibraryStore.getState();
  if (tracks !== null) setFilter(filter);
});

// Sorted by rating, and a rating changed: shown in the new order once the
// pointer leaves the list (or the keyboard does), not under it (the next
// click would rate whichever track moved there).
useNotesStore.subscribe((now, before) => {
  if (now.ratings === before.ratings) return;
  if (usePreferencesStore.getState().preferences.librarySort?.by !== "rating") return;
  useLibraryStore.setState({ resortWaiting: true });
});
