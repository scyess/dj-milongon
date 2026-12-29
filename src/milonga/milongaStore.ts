import { create } from "zustand";
import type { DropTarget } from "../ipc/bindings/DropTarget";
import type { Edit } from "../ipc/bindings/Edit";
import type { Undone } from "../ipc/bindings/Undone";
import type { Focus } from "../ipc/bindings/Focus";
import type { ItemId } from "../ipc/bindings/ItemId";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { Replaced } from "../ipc/bindings/Replaced";
import type { TagChange } from "../ipc/bindings/TagChange";
import type { TrackPos } from "../ipc/bindings/TrackPos";
import { writeTrackMetadata } from "../ipc/metadata";
import * as ipc from "../ipc/milonga";
import * as tandasIpc from "../ipc/tandas";
import type { TandaToSave } from "../ipc/tandas";
import { usePlayerStore } from "../player/playerStore";
import { describeDrop, describeExport, describeImport } from "./format";
import { describeRepair } from "../shared/repairNotice";
import { countOverrides, overriddenFields } from "./overrides";
import { allRows, clickRow, rowsOf, selectedIds, type ClickMode } from "./rows";
import { isFolded, openGrown, useFoldStore } from "./foldStore";
import { writePlan } from "./panel/bulk";
import {
  rowId,
  selectionAfter,
  selectionOf,
  type Row,
  type Selection,
  type SideTab,
} from "./selection";
import { fileName } from "../shared/path";
import { useNotesStore } from "../notes/notesStore";
import * as playlist from "../ipc/playlist";
import type { PlaylistFormat } from "../ipc/playlist";
import type { ImportCounts } from "../ipc/bindings/ImportCounts";

/**
 * UI state for the open milonga. A Zustand store is a module-level singleton
 * (think of a Spring singleton bean holding observable state): components read
 * slices with `useMilongaStore((s) => s.view)` and re-render when they change.
 *
 * The milonga itself lives in Rust. `view` is the latest snapshot Rust sent
 * back; every action sends a command and replaces it.
 */
export type MilongaState = {
  view: MilongaView | null;
  /** True while a command is running (reading dropped files, opening, saving). */
  busy: boolean;
  /** A note about the last drop, such as skipped files. */
  notice: string | null;
  error: string | null;
  /** The track or tanda shown in the side panel. */
  selection: Selection;
  /**
   * The side panel's tab the DJ opened for the selection; `null` for the
   * selection's own (the last tab). Every selection resets it; edits don't.
   */
  tab: SideTab | null;
  /**
   * Counts the milongas loaded (on start, New, Open): it changes when
   * another milonga replaces the open one, never with an edit.
   */
  generation: number;
  /**
   * The last undo's or redo's change, to bring into view (`useReveal`);
   * `n` counts them, so the same place twice is shown twice.
   */
  reveal: { focus: Focus; n: number } | null;
  /** How many saves have gone through (the "Saved" badge shows after each). */
  saves: number;
  /** The milonga (its `generation`) the last save was in. */
  savedIn: number;

  load: () => Promise<void>;
  /** The files' tags were read again (the tag mapping changed): shows them, keeping the selection. */
  reread: () => Promise<void>;
  /** Selects something (or nothing), opening its own tab in the side panel. */
  select: (selection: Selection) => void;
  /**
   * The row later Shift-clicks count from: the last one clicked (by id, so
   * it follows the row through edits).
   */
  anchor: ItemId | null;
  /** A row (a track or a filled cortina) clicked: alone, ⌘ (added or taken out), or Shift (a range). */
  clickRow: (row: Row, mode: ClickMode) => void;
  /** ⌘A: every track and filled cortina. */
  selectAll: () => void;
  /** Opens a tab of the side panel, for as long as the selection lasts. */
  openTab: (tab: SideTab) => void;
  /**
   * Applies an edit in Rust; the selection follows the edited item. With
   * `generation`, the edit is dropped if another milonga has been loaded
   * by the time its turn comes (it was made in the one before).
   */
  edit: (edit: Edit, generation?: number) => Promise<void>;
  /**
   * Moves a track into a cortina slot (replacing the cortina there). Its
   * edits are left behind, as a cortina shows as tagged: a notice says which.
   */
  moveTrackToCortina: (from: TrackPos, slot: number) => Promise<void>;
  /**
   * Something in the list is being dragged: undo and redo wait (the drag
   * knows items by their place when it began).
   */
  dragging: boolean;
  setDragging: (dragging: boolean) => void;
  /** Takes back the milonga's last change (Edit → Undo, ⌘Z), saying which. */
  undo: () => Promise<void>;
  /** Makes the last undone change again (Edit → Redo, ⇧⌘Z), saying which. */
  redo: () => Promise<void>;
  /** Removes the selected track or tanda (asking first for a tanda with tracks), or empties the selected cortina slot. */
  removeSelected: () => Promise<void>;
  /**
   * Removes the tanda with `id`, asking first if it has tracks (its × and
   * "Remove tanda"); nothing if it's gone by the time its turn comes.
   */
  removeTanda: (id: ItemId) => Promise<void>;
  /**
   * Names the tanda with `id` (null: back to "Tanda N"), found by id when
   * its turn comes, in the milonga the rename began in (`generation`).
   */
  renameTanda: (id: ItemId, name: string | null, generation: number) => Promise<void>;
  /**
   * An empty tanda just above the tanda with `id` (the "+" above it),
   * found by id when its turn comes; nothing if it's gone by then.
   */
  insertTandaAbove: (id: ItemId) => Promise<void>;
  /**
   * "Write changes back" for the selected rows' tracks with edits (as they
   * are when its turn comes), after asking once, naming how many files;
   * says which couldn't be. The same file twice with different edits:
   * nothing written, and why.
   */
  writeTracksTags: () => Promise<void>;
  /** "Write changes back to original file" for a track, after asking. */
  writeTags: (at: TrackPos) => Promise<void>;
  /**
   * The metadata dialog's "Write changes back to original file" (asked
   * already): writes `changes` into the file at `path`, then shows the
   * milonga as it is. Why it couldn't, if it couldn't (else null).
   */
  writeMetadata: (path: string, changes: TagChange[]) => Promise<string | null>;
  /**
   * "Try to find missing files" in `folder` (chosen by the DJ): the
   * milonga's missing files, or only the row `only`'s. One step to undo;
   * a notice says how it went.
   */
  repairMissing: (folder: string, only?: ItemId) => Promise<void>;
  /** `target` is null when the drop missed every drop target. */
  drop: (paths: string[], target: DropTarget | null) => Promise<void>;
  /** A saved tanda dragged from the library: a new tanda where it was let go. */
  insertSavedTanda: (id: string, target: DropTarget | null) => Promise<void>;
  /**
   * Saves a tanda to the library (its menu's "Add New to Library…"), or
   * writes its changes back there; if another saved tanda has the name,
   * asks "Replace [name]?" first. One step to undo in the milonga (its name, orchestra and genre,
   * and its link). Whether it was saved (not when the DJ said No, or it
   * failed: the error says why).
   */
  saveToLibrary: (saving: TandaToSave) => Promise<boolean>;
  /**
   * Starts a new milonga. While one plays (not paused), asks first whether
   * to stop it; Yes stops playback and closes the display window.
   */
  newMilonga: () => Promise<void>;
  /** Opens `path`, or asks for a file if none is given; asks first while one plays, as New does. */
  open: (path?: string) => Promise<void>;
  /** Save and Save As never touch playback or the display. */
  save: () => Promise<void>;
  saveAs: () => Promise<void>;
  /**
   * File → Export Playlist…: asks where (the Save dialog), then writes the
   * milonga there as a playlist in `format`, its files named in full or
   * (`relative`) from the playlist's folder. After any edit on its way.
   */
  exportPlaylist: (format: PlaylistFormat, relative: boolean) => Promise<void>;
  /**
   * File → Import Playlist…: as Open (asking first about unsaved changes
   * and the music), a playlist read as a new, unsaved milonga, its tracks
   * grouped into tandas and cortinas; says what it made.
   */
  importPlaylist: () => Promise<void>;
  /** Asks about unsaved changes if there are any (save, discard or cancel). True if it's fine to proceed. */
  settleUnsaved: () => Promise<boolean>;
  /**
   * Before the window closes: asks about unsaved changes, as `settleUnsaved`.
   * If it's fine to close, the copy of unsaved changes goes too: they were
   * discarded on purpose, so the next start mustn't offer them back.
   */
  confirmClose: () => Promise<boolean>;
  /**
   * At startup: if an earlier run ended without saving its changes (a crash,
   * a forced quit), offers them back. Restored, they're unsaved changes to
   * their milonga; discarded, they're gone. Nothing is restored unasked.
   */
  offerRecovery: () => Promise<void>;
};

export const initialMilongaState = {
  view: null,
  busy: false,
  notice: null,
  error: null,
  selection: null,
  tab: null,
  anchor: null,
  generation: 0,
  reveal: null,
  dragging: false,
  saves: 0,
  savedIn: 0,
} satisfies Partial<MilongaState>;

/** Tauri rejects `invoke` with the Rust error's message string. */
function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export const MISSED_DROP =
  "Nothing was added: drop onto a tanda, a cortina slot, the line above a tanda, or the space below the last tanda.";

const isMilongaFile = (path: string) => path.toLowerCase().endsWith(".milonga");
/** A saved tanda dragged from the library's own window (Rust makes it a new tanda). */
const isSavedTandaFile = (path: string) => path.toLowerCase().endsWith(".savedtanda");

export const useMilongaStore = create<MilongaState>()((set, get) => {
  // Actions run one at a time, in the order they were requested. Without this,
  // a big folder dropped first could finish after a file dropped second, and
  // the tracks would land in the wrong order.
  let queue: Promise<void> = Promise.resolve();
  let pending = 0;

  function enqueue(action: () => Promise<void>): Promise<void> {
    pending += 1;
    set({ busy: true, error: null });
    queue = queue.then(async () => {
      try {
        await action();
      } catch (err) {
        set({ error: message(err) });
      } finally {
        pending -= 1;
        if (pending === 0) set({ busy: false });
      }
    });
    return queue;
  }

  /**
   * Removes the tanda with `id`, asking first if it has tracks or if a
   * cortina would go with it (owner's rule, 2026-12-16). Found by id when
   * its turn comes (a second click on its × can wait behind the first):
   * gone by then, nothing happens.
   */
  async function removeTanda(id: ItemId) {
    const tandas = get().view?.tandas ?? [];
    const index = tandas.findIndex((tanda) => tanda.id === id);
    if (index === -1) return;
    const tanda = tandas[index];
    const label = tanda.label;
    const ask = tanda.tracks.length > 0 || tanda.removalLosesCortina;
    if (ask && !(await ipc.confirmRemoveTanda(label, tanda.removalLosesCortina))) return;
    await applyEdit({ kind: "removeTanda", index });
  }

  /**
   * Before the open milonga is closed: with unsaved changes, asks (Close
   * Milonga): save them first (as Save does, choosing a file if it has
   * none), discard them, or cancel. True if it's fine to go on: nothing
   * unsaved, discarded, or saved (not if saving was cancelled or failed).
   */
  async function settleUnsaved(): Promise<boolean> {
    const view = get().view;
    if (!view?.dirty) return true;
    const choice = await ipc.confirmClose(view.name);
    switch (choice) {
      case "cancel":
        return false;
      case "discard":
        return true;
      case "save":
        if (view.path) saved(await ipc.saveMilonga(null));
        else await saveAs();
        return !get().view?.dirty;
    }
  }

  /**
   * Like `enqueue`, for an action with an answer: it runs in turn, after
   * what's queued (an edit typed just before, a drop still being read), and
   * its error is the caller's.
   */
  function inTurn<T>(action: () => Promise<T>): Promise<T> {
    const result = queue.then(action);
    queue = result.then(
      () => {},
      () => {},
    );
    return result;
  }

  /** The window's close request being answered (a second one shares it). */
  let closing: Promise<boolean> | null = null;

  /**
   * Before another milonga replaces the open one: asks whether to stop the
   * one playing, then about unsaved changes. Null if the DJ cancelled;
   * otherwise whether to stop playback. Paused doesn't count as playing:
   * Pause is how the DJ stops (there is no Stop button). Rust clears a
   * paused track anyway, without closing the display.
   */
  async function readyToReplace(then: "new" | "open"): Promise<{ stop: boolean } | null> {
    const playing = usePlayerStore.getState().playback?.state === "playing";
    if (playing && !(await ipc.confirmStopPlaying(then))) return null;
    if (!(await settleUnsaved())) return null;
    return { stop: playing };
  }

  /**
   * Runs New or Open in Rust. Rust has the last word on whether the music
   * plays (the player bar can be a moment behind, e.g. just after Resume):
   * if it refuses, asks now, and on Yes runs it again, stopping.
   */
  async function replaceWith(
    then: "new" | "open",
    stop: boolean,
    run: (stop: boolean) => Promise<Replaced>,
  ): Promise<boolean> {
    let result = await run(stop);
    if (result.kind === "playing") {
      if (!(await ipc.confirmStopPlaying(then))) return false;
      result = await run(true);
    }
    if (result.kind !== "done") return false;
    replace(result.view);
    return true;
  }

  /** Another milonga replaces the open one. */
  function replace(view: MilongaView) {
    set({ view, notice: null, selection: null, tab: null, generation: get().generation + 1 });
  }

  /**
   * Shows the milonga as Rust now has it (after an edit, a drop, a save),
   * with the selection still on the same item wherever it went.
   */
  function show(view: MilongaView, more: Partial<MilongaState> = {}) {
    const { view: before, selection } = get();
    set({ view, selection: selectionAfter(before, view, selection), ...more });
  }

  /** "Write changes back to original file" for the track at `at`, after asking. */
  async function writeTagsAt(at: TrackPos) {
    const track = get().view?.tandas[at.tanda]?.tracks[at.index];
    if (!track) return;
    const changes = countOverrides(track.overrides);
    const name = fileName(track.track.path);
    if (changes === 0 || !(await ipc.confirmWriteTags(name, changes))) return;
    const view = await ipc.writeTags(at);
    const kept = countOverrides(view.tandas[at.tanda]?.tracks[at.index]?.overrides ?? {});
    show(view, {
      notice:
        kept === 0
          ? `Written to the tags of “${name}”.`
          : `Written to “${name}”. ${kept === 1 ? "1 edit" : `${kept} edits`} the file's tags can't show stayed in the milonga.`,
    });
  }

  async function applyEdit(edit: Edit) {
    show(await ipc.editMilonga(edit));
  }

  /**
   * Undo or redo: the milonga as it is then, a notice naming the change,
   * and the change brought on screen (the owner's request, 2026-12-16): a
   * track, tanda or slot selected (its own tab), or the Milonga tab; an
   * addition undone only scrolled to.
   */
  async function historyStep(step: () => Promise<Undone>, done: string) {
    const { view, action, focus } = await step();
    if (!action) return;
    show(view, { notice: `${done}: ${action}` });
    if (!focus) return;
    // Several rows selected, the change among them (edited together, say):
    // they stay selected, whatever the change was.
    const current = get().selection;
    const among =
      focus.kind === "item" &&
      current?.kind === "rows" &&
      selectedIds(view, current).includes(focus.id);
    if (among) {
      set({ tab: null });
    } else if (focus.kind === "item") {
      const selection = selectionOf(view, focus.id);
      // As a click would: its own tab, and Shift-clicks count from it.
      if (selection) get().select(selection);
    } else if (focus.kind === "milonga") {
      set({ tab: "milonga" });
    }
    set({ reveal: { focus, n: (get().reveal?.n ?? 0) + 1 } });
  }

  async function saveAs() {
    const path = await ipc.pickSavePath(get().view?.name ?? "Untitled milonga");
    if (path) saved(await ipc.saveMilonga(path));
  }

  /** A save went through: its view, and a count the "Saved" badge follows. */
  function saved(view: MilongaView) {
    show(view, { saves: get().saves + 1, savedIn: get().generation });
  }

  async function importPlaylist() {
    const ready = await readyToReplace("open");
    if (!ready) return;
    const chosen = await playlist.pickPlaylistToImport();
    if (!chosen) return;
    // Each try's counts (a second if the music had to stop first).
    const tries: ImportCounts[] = [];
    const replaced = await replaceWith("open", ready.stop, async (stop) => {
      const imported = await playlist.importPlaylist(chosen, stop);
      tries.push(imported.counts);
      return imported.replaced;
    });
    const counts = tries[tries.length - 1];
    if (replaced && counts) set({ notice: describeImport(counts) });
  }

  async function open(path?: string) {
    const ready = await readyToReplace("open");
    if (!ready) return;
    // Cancelling the file dialog still stops nothing: Rust stops playback
    // only once the chosen file has opened.
    const chosen = path ?? (await ipc.pickMilongaToOpen());
    if (chosen) await replaceWith("open", ready.stop, (stop) => ipc.openMilonga(chosen, stop));
  }

  return {
    ...initialMilongaState,

    load: () =>
      enqueue(async () => {
        replace(await ipc.getMilonga());
      }),

    reread: () =>
      enqueue(async () => {
        const before = get().view;
        const view = await ipc.getMilonga();
        // Tracks into a folded tanda from the library: it opens to show them.
        openGrown(before, view);
        show(view);
      }),

    drop: (paths, target) => {
      // Dropping a single .milonga file opens it.
      if (paths.length === 1 && isMilongaFile(paths[0])) {
        return enqueue(() => open(paths[0]));
      }
      if (target === null) {
        set({ notice: MISSED_DROP });
        return Promise.resolve();
      }
      // Into a folded tanda: it opens once tracks went in, to show them.
      const into =
        target.kind === "tanda" && !(paths.length === 1 && isSavedTandaFile(paths[0]))
          ? get().view?.tandas[target.index]?.id
          : undefined;
      return enqueue(async () => {
        const result = await ipc.dropOnMilonga(paths, target);
        if (into !== undefined && result.added > 0) useFoldStore.getState().open(into);
        show(result.view, { notice: describeDrop(result) });
      });
    },

    insertSavedTanda: (id, target) => {
      if (target === null) {
        set({ notice: MISSED_DROP });
        return Promise.resolve();
      }
      return enqueue(async () => {
        const view = await tandasIpc.insertSavedTanda(id, target);
        show(view, { notice: null });
      });
    },

    saveToLibrary: async (saving) => {
      let saved = false;
      await enqueue(async () => {
        let result = await tandasIpc.tandaToLibrary(saving, false);
        if (result.kind === "ask") {
          if (!(await tandasIpc.askReplaceSavedTanda(result.name))) return;
          result = await tandasIpc.tandaToLibrary(saving, true);
        }
        if (result.kind === "done") {
          saved = true;
          show(result.view, { notice: `Saved “${saving.name.trim()}” to the library.` });
        }
      });
      return saved;
    },

    newMilonga: () =>
      enqueue(async () => {
        const ready = await readyToReplace("new");
        if (ready) await replaceWith("new", ready.stop, ipc.newMilonga);
      }),

    open: (path) => enqueue(() => open(path)),

    importPlaylist: () => enqueue(importPlaylist),

    save: () =>
      enqueue(async () => {
        if (get().view?.path) saved(await ipc.saveMilonga(null));
        else await saveAs();
      }),

    saveAs: () => enqueue(saveAs),

    exportPlaylist: (format, relative) =>
      enqueue(async () => {
        const path = await playlist.pickExportPath(get().view?.name ?? "Untitled milonga", format);
        if (!path) return;
        set({ notice: describeExport(await playlist.exportPlaylist(path, format, relative)) });
      }),

    select: (selection) => {
      const { view } = get();
      const row = selection?.kind === "track" || selection?.kind === "cortina" ? selection : null;
      set({ selection, tab: null, anchor: view && row ? rowId(view, row) : null });
    },

    clickRow: (row, mode) => {
      const { view, selection, anchor } = get();
      if (!view) return;
      const folded = (tanda: number) => isFolded(view, tanda);
      set({ ...clickRow(view, selection, anchor, row, mode, folded), tab: null });
    },

    selectAll: () => {
      const { view } = get();
      if (view) set({ selection: allRows(view, (tanda) => isFolded(view, tanda)), tab: null });
    },

    openTab: (tab) => set({ tab }),

    confirmClose: () => {
      // Asked again (⌘Q twice) while the question is up: the same answer.
      closing ??= (async () => {
        try {
          // In turn: after an edit just typed, or a drop still being read,
          // so the question (and a save) sees the milonga as it is.
          set({ busy: true, error: null });
          if (!(await inTurn(settleUnsaved))) return false;
        } catch (err) {
          // Saving failed: say why, and stay open.
          set({ error: message(err) });
          return false;
        } finally {
          set({ busy: pending > 0 });
          closing = null;
        }
        // If this fails, the next start offers the discarded changes back:
        // better than closing with them lost for sure, or not closing.
        await ipc.clearRecovery().catch(() => {});
        return true;
      })();
      return closing;
    },

    offerRecovery: () =>
      enqueue(async () => {
        const offer = await ipc.getRecoveryOffer();
        if (!offer) return;
        if (await ipc.confirmRestore(offer.name)) {
          await replaceWith("open", false, ipc.restoreRecovery);
        } else {
          await ipc.discardRecovery();
        }
      }),

    edit: (edit, generation) =>
      enqueue(async () => {
        if (generation === undefined || generation === get().generation) await applyEdit(edit);
      }),

    setDragging: (dragging) => set({ dragging }),

    undo: () =>
      get().dragging ? Promise.resolve() : enqueue(() => historyStep(ipc.undoMilonga, "Undone")),

    redo: () =>
      get().dragging ? Promise.resolve() : enqueue(() => historyStep(ipc.redoMilonga, "Redone")),

    moveTrackToCortina: (from, slot) =>
      enqueue(async () => {
        const track = get().view?.tandas[from.tanda]?.tracks[from.index];
        await applyEdit({ kind: "moveTrackToCortina", from, slot });
        const left = track ? overriddenFields(track.overrides) : [];
        if (track && left.length > 0) {
          set({
            notice: `“${track.tags.title}” is now cortina ${slot + 1}. Its changes to ${left.join(", ")} were left behind: a cortina shows as tagged.`,
          });
        }
      }),

    removeSelected: () =>
      enqueue(async () => {
        const { selection } = get();
        if (selection?.kind === "track") {
          await applyEdit({ kind: "removeTrack", at: selection.at });
        } else if (selection?.kind === "tanda") {
          const tanda = get().view?.tandas[selection.index];
          if (tanda) await removeTanda(tanda.id);
        } else if (selection?.kind === "cortina") {
          // Empties the slot; the slot itself stays between its tandas.
          await applyEdit({ kind: "clearCortina", slot: selection.slot });
        } else if (selection?.kind === "rows") {
          // All at once, one step to undo; no question first (the owner's
          // call: undo is there). Their tandas stay, even emptied.
          const { view } = get();
          const ids = view ? selectedIds(view, selection) : [];
          // The selection follows: the rows gone, the slots emptied, leave it.
          if (ids.length > 0) await applyEdit({ kind: "removeItems", ids });
        }
      }),

    removeTanda: (id) => enqueue(() => removeTanda(id)),

    renameTanda: (id, name, generation) =>
      enqueue(async () => {
        if (generation !== get().generation) return;
        const index = get().view?.tandas.findIndex((tanda) => tanda.id === id) ?? -1;
        if (index !== -1) await applyEdit({ kind: "setTandaName", index, name });
      }),

    insertTandaAbove: (id) =>
      enqueue(async () => {
        const index = get().view?.tandas.findIndex((tanda) => tanda.id === id) ?? -1;
        if (index !== -1) await applyEdit({ kind: "insertTanda", index });
      }),

    writeTags: (at) => enqueue(() => writeTagsAt(at)),

    writeMetadata: (path, changes) => {
      let failure: string | null = null;
      return enqueue(async () => {
        try {
          const view = await writeTrackMetadata(path, changes);
          show(view, { notice: `Written to the tags of “${fileName(path)}”.` });
        } catch (err) {
          failure = message(err);
        }
      }).then(() => failure);
    },

    repairMissing: (folder, only) =>
      enqueue(async () => {
        const result = await ipc.repairMilonga(folder, only ?? null);
        show(result.view, { notice: describeRepair(result) });
        // The files found took their comments and ratings with them.
        if (result.found > 0) void useNotesStore.getState().load();
      }),

    writeTracksTags: () =>
      enqueue(async () => {
        // The selection as it is now, its turn come: an edit or a drop
        // queued before it may have moved its tracks.
        const { view, selection } = get();
        if (!view) return;
        const plan = writePlan(view, rowsOf(selection));
        if (plan.conflict) {
          set({
            error: `“${plan.conflict}” is selected more than once, with different edits: write them one at a time.`,
          });
          return;
        }
        if (plan.writes.length === 0) return;
        if (plan.writes.length === 1) return writeTagsAt(plan.writes[0].at);
        const changes = plan.writes.reduce(
          (sum, { track }) => sum + countOverrides(track.overrides),
          0,
        );
        if (!(await ipc.confirmWriteTagsOf(plan.writes.length, changes))) return;
        // One file at a time (each safely, in Rust); the others go on if one fails.
        const failed: string[] = [];
        let latest: MilongaView | null = null;
        for (const { at, track } of plan.writes) {
          try {
            latest = await ipc.writeTags(at);
          } catch (err) {
            failed.push(`“${fileName(track.track.path)}” (${message(err)})`);
          }
        }
        const written = plan.writes.length - failed.length;
        if (!latest) {
          set({ error: `Nothing was written. ${failed.join(", ")}.` });
          return;
        }
        const after = latest;
        // Edits the tags can't show stay in the milonga, as for one track.
        const kept = plan.writes.reduce(
          (sum, { at }) =>
            sum + countOverrides(after.tandas[at.tanda]?.tracks[at.index]?.overrides ?? {}),
          0,
        );
        const parts = [
          failed.length === 0
            ? `Written to the tags of ${written} files.`
            : `Written to ${written} of ${plan.writes.length} files. Not written: ${failed.join(", ")}.`,
          kept > 0 &&
            `${kept === 1 ? "1 edit" : `${kept} edits`} the files' tags can't show stayed in the milonga.`,
          plan.missing > 0 &&
            `${plan.missing === 1 ? "1 missing file was" : `${plan.missing} missing files were`} skipped.`,
        ];
        show(after, { notice: parts.filter(Boolean).join(" ") });
      }),

    settleUnsaved,
  };
});
