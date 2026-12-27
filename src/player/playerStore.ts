import { listenThenAsk } from "../shared/listening";
import { create, type StateCreator } from "zustand";
import type { AudioDevicesView } from "../ipc/bindings/AudioDevicesView";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import type { PlaybackView } from "../ipc/bindings/PlaybackView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import type { PreviewView } from "../ipc/bindings/PreviewView";
import type { Transport } from "../ipc/bindings/Transport";
import type { Volumes } from "../ipc/bindings/Volumes";
import * as ipc from "../ipc/playback";

/**
 * UI state for both outputs. Rust owns playback: this store holds the latest
 * state Rust reported (by command reply or event) and sends the DJ's actions.
 */
export type PlayerState = {
  playback: PlaybackView | null;
  preview: PreviewView | null;
  devices: AudioDevicesView | null;
  /**
   * The DJ closed the warning that both outputs share a device. It stays
   * closed while that sharing goes on, until a choice of theirs brings it
   * back: a device chosen that shares, or a preview tried on the main's
   * device while the music plays. Sharing that begins anew, whatever its
   * cause (a headphone cable pulled), shows it again (the owner's,
   * 2026-12-27). Not saved: shown again at the next launch.
   */
  sharedWarningClosed: boolean;
  /** Each output's volume (0 to 100); null until Rust says. */
  volumes: Volumes | null;
  error: string | null;

  /** Fetches the current state and subscribes to updates. Returns the unsubscribe. */
  start: () => Promise<() => void>;
  /**
   * Follows only the headphones' preview (the library's own window, whose
   * 🎧 is all it plays): asks for it, and listens. Returns how to stop.
   */
  followPreview: () => () => void;
  /** Asks Rust for the state of both outputs (their devices and volumes too). */
  refresh: () => Promise<void>;
  /**
   * Asks Rust for the output devices again (one may have been plugged in),
   * leaving any message shown as it is.
   */
  refreshDevices: () => Promise<void>;
  playFrom: (at: PlayPos) => Promise<void>;
  /** Play/Pause: pauses, resumes, or (when stopped) plays from `startAt`. */
  playPause: (startAt: PlayPos) => Promise<void>;
  transport: (action: Transport) => Promise<void>;
  /** Moves within the playing track or cortina. */
  seek: (ms: number) => Promise<void>;
  /** Plays a file on the preview output. */
  previewTrack: (path: string) => Promise<void>;
  previewPlayPause: () => Promise<void>;
  previewSeek: (ms: number) => Promise<void>;
  previewStop: () => Promise<void>;
  setDevice: (role: OutputRole, device: string | null) => Promise<void>;
  closeSharedWarning: () => void;
  /**
   * Sets an output's volume: shown at once, then sent to Rust. One change
   * is on its way at a time, and only the newest for each output waits
   * behind it (dragging a slider makes many), so they arrive in order.
   */
  setVolume: (role: OutputRole, volume: number) => Promise<void>;
};

export const initialPlayerState = {
  playback: null,
  preview: null,
  devices: null,
  sharedWarningClosed: false,
  volumes: null,
  error: null,
} satisfies Partial<PlayerState>;

/**
 * The newer of the devices shown and those Rust just sent: its answers and
 * events may arrive in any order (it can answer two requests in either),
 * and each view is numbered as Rust made it.
 */
function merged(shown: AudioDevicesView | null, fresh: AudioDevicesView): AudioDevicesView {
  return shown && shown.version > fresh.version ? shown : fresh;
}

/**
 * The devices to show, and the warning's state with them: no longer shared,
 * a closed warning is forgotten, so the next sharing shows it.
 */
function showing(devices: AudioDevicesView): Partial<PlayerState> {
  return devices.shared ? { devices } : { devices, sharedWarningClosed: false };
}

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** The store's state and actions, given Zustand's `set` and `get`. */
const initPlayerStore: StateCreator<PlayerState> = (set, get) => {
  /** Runs a command and keeps its result; a failure shows its message. */
  async function run<T>(command: () => Promise<T>, keep: (result: T) => Partial<PlayerState>) {
    try {
      set({ ...keep(await command()), error: null });
    } catch (err) {
      set({ error: message(err) });
    }
  }

  /**
   * Asks Rust for the devices (`command`) and shows them, if newer than
   * those shown (`merged`), with `also`; a failure shows its message.
   */
  async function takeDevices(
    command: () => Promise<AudioDevicesView>,
    also: Partial<PlayerState> = {},
  ) {
    try {
      const fresh = await command();
      set(({ devices }) => ({ ...showing(merged(devices, fresh)), ...also, error: null }));
    } catch (err) {
      set({ error: message(err) });
    }
  }

  /**
   * Starts the preview (`command`: 🎧, or ▶ resuming) and shows it. If the
   * DJ cancels the question (the music on the same device), all stays as
   * it was, any message shown too.
   */
  async function previewing(command: () => Promise<ipc.PreviewAnswer>) {
    try {
      const answer = await command();
      if (answer.kind === "started") set({ preview: answer.view, error: null });
    } catch (err) {
      set({ error: message(err) });
    }
  }

  /** Volumes not yet sent, the newest per output. */
  const wantedVolumes = new Map<OutputRole, number>();
  let sendingVolume = false;

  /** Sends the waiting volumes, one at a time. */
  async function sendVolumes(): Promise<void> {
    if (sendingVolume) return;
    const next = wantedVolumes.entries().next();
    if (next.done) return;
    const [role, volume] = next.value;
    wantedVolumes.delete(role);
    sendingVolume = true;
    try {
      const kept = await ipc.setVolume(role, volume);
      // Newer changes are still to come: keep showing those.
      if (wantedVolumes.size === 0) set({ volumes: kept, error: null });
    } catch (err) {
      set({ error: message(err) });
      // Show what Rust has now (keeping the error message).
      try {
        set({ volumes: await ipc.getVolumes() });
      } catch {
        // The error above already says something is wrong.
      }
    } finally {
      sendingVolume = false;
    }
    return sendVolumes();
  }

  return {
    ...initialPlayerState,

    start: async () => {
      const started = await Promise.allSettled([
        ipc.onPlayback((playback) => set({ playback })),
        ipc.onPreview((preview) => set({ preview })),
        // An error from pressing ▶ while it was unplugged no longer applies,
        // and the device lists show it again.
        ipc.onOutputBack(() => {
          set({ error: null });
          void get().refreshDevices();
        }),
        ipc.onAudioDevices((fresh) => set(({ devices }) => showing(merged(devices, fresh)))),
        // Asked first (the music on the same device), in either window: the
        // warning again.
        ipc.onPreviewAsked((fresh) =>
          set(({ devices }) => ({
            ...showing(merged(devices, fresh)),
            sharedWarningClosed: false,
          })),
        ),
      ]);
      const unlisten = started.flatMap((s) => (s.status === "fulfilled" ? [s.value] : []));
      const failed = started.find((s) => s.status === "rejected");
      if (failed) {
        // Those that did start are stopped: nothing could stop them later.
        unlisten.forEach((fn) => fn());
        throw failed.reason;
      }
      await get().refresh();
      return () => unlisten.forEach((fn) => fn());
    },

    followPreview: () => {
      const started = ipc.onPreview((preview) => set({ preview }));
      const ask = () =>
        void ipc.getPreview().then(
          (preview) => set({ preview }),
          (err: unknown) => set({ error: message(err) }),
        );
      return listenThenAsk(started, ask);
    },

    refresh: async () => {
      await Promise.all([
        run(ipc.getPlayback, (playback) => ({ playback })),
        run(ipc.getPreview, (preview) => ({ preview })),
        takeDevices(ipc.getAudioDevices),
        run(ipc.getVolumes, (volumes) => ({ volumes })),
      ]);
    },

    refreshDevices: async () => {
      try {
        const fresh = await ipc.getAudioDevices();
        set(({ devices }) => showing(merged(devices, fresh)));
      } catch {
        // The list stays as it was: the next look tries again.
      }
    },

    playFrom: (at) =>
      run(
        () => ipc.playFrom(at),
        (playback) => ({ playback }),
      ),

    playPause: async (startAt) => {
      const state = get().playback?.state ?? "stopped";
      if (state === "playing") return get().transport("pause");
      if (state === "paused") return get().transport("resume");
      return get().playFrom(startAt);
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

    previewTrack: (path) => previewing(() => ipc.previewPlay(path)),

    previewPlayPause: async () => {
      const preview = get().preview;
      if (!preview) return;
      if (preview.paused) return previewing(ipc.previewResume);
      await run(
        () => ipc.previewControl({ kind: "pause" }),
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

    setVolume: (role, volume) => {
      const volumes = get().volumes;
      if (volumes) set({ volumes: { ...volumes, [role]: volume } });
      wantedVolumes.set(role, volume);
      return sendVolumes();
    },

    setDevice: (role, device) =>
      takeDevices(
        () => ipc.setAudioDevice(role, device),
        // The DJ's choice: if it shares a device, the warning again; if not,
        // a closed one is forgotten anyway (see `showing`).
        { sharedWarningClosed: false },
      ),

    closeSharedWarning: () => set({ sharedWarningClosed: true }),
  };
};

function createPlayerStore() {
  return create<PlayerState>()(initPlayerStore);
}

type PlayerStore = ReturnType<typeof createPlayerStore>;

/**
 * Brings a store kept from before a hot reload up to date: the actions as
 * now written (bound to that store), any field added since, then a fresh
 * look at Rust's state for those fields. Its subscription to Rust's events
 * stays as it was. Development only: a built app has no hot reloads. (The
 * new actions get their own volume queue, so a reload in the middle of a
 * volume drag could send two changes at once; harmless while developing.)
 */
export function updateKeptStore(kept: PlayerStore) {
  const now = initPlayerStore(kept.setState, kept.getState, kept);
  const current = kept.getState();
  kept.setState(
    Object.fromEntries(
      Object.entries(now).filter(
        ([key, value]) => typeof value === "function" || !(key in current),
      ),
    ),
  );
  void kept.getState().refresh();
}

/**
 * The store outlives hot reloads in development (`import.meta.hot` is Vite's
 * hot-reload API; it's undefined in a built app). Re-creating it would drop
 * the device list and the subscription to Rust's playback events, while the
 * player bar, still mounted, wouldn't ask again. So the kept store is
 * updated instead (see `updateKeptStore`): changed actions and new fields take effect
 * without reloading the window. (A changed `start` still needs a reload,
 * since it already ran: right-click → Reload, in a development build. The
 * app has no ⌘R.)
 */
const kept: PlayerStore | undefined = import.meta.hot?.data.playerStore;
if (kept) updateKeptStore(kept);
export const usePlayerStore: PlayerStore = kept ?? createPlayerStore();
if (import.meta.hot) import.meta.hot.data.playerStore = usePlayerStore;
