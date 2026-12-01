import { create } from "zustand";
import type { AudioDevicesView } from "../ipc/bindings/AudioDevicesView";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import type { PlaybackView } from "../ipc/bindings/PlaybackView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import type { PreviewView } from "../ipc/bindings/PreviewView";
import type { Transport } from "../ipc/bindings/Transport";
import * as ipc from "../ipc/playback";
import { useMilongaStore } from "../milonga/milongaStore";

/**
 * UI state for both outputs. Rust owns playback: this store holds the latest
 * state Rust reported (by command reply or event) and sends the DJ's actions.
 */
export type PlayerState = {
  playback: PlaybackView | null;
  preview: PreviewView | null;
  devices: AudioDevicesView | null;
  error: string | null;

  /** Fetches the current state and subscribes to updates. Returns the unsubscribe. */
  start: () => Promise<() => void>;
  playFrom: (at: PlayPos) => Promise<void>;
  /** Play/Pause: pauses, resumes, or (when stopped) plays from the selection or the start. */
  playPause: () => Promise<void>;
  transport: (action: Transport) => Promise<void>;
  /** Moves within the playing track or cortina. */
  seek: (ms: number) => Promise<void>;
  /** Plays a file on the preview output. */
  previewTrack: (path: string) => Promise<void>;
  previewPlayPause: () => Promise<void>;
  previewSeek: (ms: number) => Promise<void>;
  previewStop: () => Promise<void>;
  setDevice: (role: OutputRole, device: string | null) => Promise<void>;
};

export const initialPlayerState = {
  playback: null,
  preview: null,
  devices: null,
  error: null,
} satisfies Partial<PlayerState>;

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** Where Play starts when stopped: the selected track, the selected tanda's first track, or the top. */
function startingPoint(): PlayPos {
  const { selection } = useMilongaStore.getState();
  if (selection?.kind === "track") return { kind: "track", ...selection.at };
  if (selection?.kind === "tanda") return { kind: "track", tanda: selection.index, index: 0 };
  return { kind: "track", tanda: 0, index: 0 };
}

function createPlayerStore() {
  return create<PlayerState>()((set, get) => {
    /** Runs a command and keeps its result; a failure shows its message. */
    async function run<T>(command: () => Promise<T>, keep: (result: T) => Partial<PlayerState>) {
      try {
        set({ ...keep(await command()), error: null });
      } catch (err) {
        set({ error: message(err) });
      }
    }

    return {
      ...initialPlayerState,

      start: async () => {
        const unlisten = await Promise.all([
          ipc.onPlayback((playback) => set({ playback })),
          ipc.onPreview((preview) => set({ preview })),
        ]);
        await Promise.all([
          run(ipc.getPlayback, (playback) => ({ playback })),
          run(ipc.getPreview, (preview) => ({ preview })),
          run(ipc.getAudioDevices, (devices) => ({ devices })),
        ]);
        return () => unlisten.forEach((fn) => fn());
      },

      playFrom: (at) =>
        run(
          () => ipc.playFrom(at),
          (playback) => ({ playback }),
        ),

      playPause: async () => {
        const state = get().playback?.state ?? "stopped";
        if (state === "playing") return get().transport("pause");
        if (state === "paused") return get().transport("resume");
        return get().playFrom(startingPoint());
      },

      seek: (ms) =>
        run(
          () => ipc.seek(ms),
          (playback) => ({ playback }),
        ),

      transport: (action) =>
        run(
          () => ipc.transport(action),
          (playback) => ({ playback }),
        ),

      previewTrack: (path) =>
        run(
          () => ipc.previewPlay(path),
          (preview) => ({ preview }),
        ),

      previewPlayPause: async () => {
        const preview = get().preview;
        if (!preview) return;
        const action = preview.paused ? { kind: "resume" as const } : { kind: "pause" as const };
        await run(
          () => ipc.previewControl(action),
          (next) => ({ preview: next }),
        );
      },

      previewSeek: (ms) =>
        run(
          () => ipc.previewControl({ kind: "seek", ms }),
          (preview) => ({ preview }),
        ),

      previewStop: () =>
        run(
          () => ipc.previewControl({ kind: "stop" }),
          (preview) => ({ preview }),
        ),

      setDevice: (role, device) =>
        run(
          () => ipc.setAudioDevice(role, device),
          (devices) => ({ devices }),
        ),
    };
  });
}

/**
 * The store outlives hot reloads in development (`import.meta.hot` is Vite's
 * hot-reload API; it's undefined in a built app). Re-creating it would drop
 * the device list and the subscription to Rust's playback events, while the
 * player bar, still mounted, wouldn't ask again. The catch: edits to the
 * actions above take effect after a full reload (⌘R).
 */
export const usePlayerStore: ReturnType<typeof createPlayerStore> =
  import.meta.hot?.data.playerStore ?? createPlayerStore();
if (import.meta.hot) import.meta.hot.data.playerStore = usePlayerStore;
