import { FLAT } from "../equalizer/levels";
import type { AudioDevicesView } from "../ipc/bindings/AudioDevicesView";
import type { NowPlaying } from "../ipc/bindings/NowPlaying";
import type { PlaybackView } from "../ipc/bindings/PlaybackView";
import type { PlayPos } from "../ipc/bindings/PlayPos";
import type { PreviewStart } from "../ipc/bindings/PreviewStart";
import type { PreviewView } from "../ipc/bindings/PreviewView";

/** The main output's state; stopped unless overridden. */
export function makePlayback(overrides: Partial<PlaybackView> = {}): PlaybackView {
  return {
    state: "stopped",
    fading: false,
    fadeMs: 3000,
    current: null,
    next: null,
    notice: null,
    behind: false,
    ...overrides,
  };
}

export function nowPlaying(at: PlayPos, positionMs = 0): NowPlaying {
  return {
    at,
    cortina: at.kind === "cortina",
    path: "/music/x.mp3",
    positionMs,
    durationMs: 180_000,
  };
}

/** `preview_play`'s answer when the preview started (`null`: a file that won't play). */
export function started(view: PreviewView | null): PreviewStart {
  return { kind: "started", view };
}

export const DEVICES: AudioDevicesView = {
  version: 1,
  devices: [
    { id: "coreaudio:speakers", name: "MacBook Speakers" },
    { id: "coreaudio:usb", name: "USB Headphones" },
  ],
  main: null,
  preview: null,
  mainOn: null,
  previewOn: null,
  defaultName: null,
  shared: null,
  sameAsMain: [],
};

/** Answers the commands the player bar sends on start: stopped, no preview. */
/** A waveform, as Rust measures one: rising, 1000 columns. */
export const WAVEFORM = {
  peaks: Array.from({ length: 1000 }, (_, i) => Math.floor(i / 4)),
  levels: Array.from({ length: 1000 }, (_, i) => Math.floor(i / 8)),
};

export function playerHandlers() {
  return {
    playback_view: () => makePlayback(),
    preview_view: () => null,
    audio_devices: () => DEVICES,
    audio_volumes: () => ({ main: 100, preview: 100 }),
    equalizer_view: () => ({ on: false, levels: FLAT }),
    // Measured already: every track's the same shape.
    waveform: () => ({ kind: "ready", waveform: WAVEFORM }),
  };
}
