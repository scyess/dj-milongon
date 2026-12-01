import { create } from "zustand";
import type { DropTarget } from "../ipc/bindings/DropTarget";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import * as ipc from "../ipc/milonga";
import { describeDrop } from "./format";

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

  load: () => Promise<void>;
  /** `target` is null when the drop missed every drop target. */
  drop: (paths: string[], target: DropTarget | null) => Promise<void>;
  newMilonga: () => Promise<void>;
  /** Opens `path`, or asks for a file if none is given. */
  open: (path?: string) => Promise<void>;
  save: () => Promise<void>;
  saveAs: () => Promise<void>;
  /** Asks about unsaved changes if there are any. True if it's fine to proceed. */
  confirmDiscard: () => Promise<boolean>;
};

export const initialMilongaState = {
  view: null,
  busy: false,
  notice: null,
  error: null,
} satisfies Partial<MilongaState>;

/** Tauri rejects `invoke` with the Rust error's message string. */
function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export const MISSED_DROP =
  "Nothing was added: drop onto a tanda, a cortina slot, or the space below the last tanda.";

const isMilongaFile = (path: string) => path.toLowerCase().endsWith(".milonga");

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

  async function confirmDiscard(): Promise<boolean> {
    const view = get().view;
    return !view?.dirty || ipc.confirmDiscard(view.name);
  }

  async function saveAs() {
    const path = await ipc.pickSavePath(get().view?.name ?? "Untitled milonga");
    if (path) set({ view: await ipc.saveMilonga(path) });
  }

  async function open(path?: string) {
    if (!(await confirmDiscard())) return;
    const chosen = path ?? (await ipc.pickMilongaToOpen());
    if (chosen) set({ view: await ipc.openMilonga(chosen), notice: null });
  }

  return {
    ...initialMilongaState,

    load: () =>
      enqueue(async () => {
        set({ view: await ipc.getMilonga() });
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
      return enqueue(async () => {
        const result = await ipc.dropOnMilonga(paths, target);
        set({ view: result.view, notice: describeDrop(result) });
      });
    },

    newMilonga: () =>
      enqueue(async () => {
        if (await confirmDiscard()) set({ view: await ipc.newMilonga(), notice: null });
      }),

    open: (path) => enqueue(() => open(path)),

    save: () =>
      enqueue(async () => {
        if (get().view?.path) set({ view: await ipc.saveMilonga(null) });
        else await saveAs();
      }),

    saveAs: () => enqueue(saveAs),

    confirmDiscard,
  };
});
