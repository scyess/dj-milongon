import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import type { AudioDevicesView } from "./bindings/AudioDevicesView";
import type { OutputRole } from "./bindings/OutputRole";
import type { PlaybackView } from "./bindings/PlaybackView";
import type { PlayPos } from "./bindings/PlayPos";
import type { PreviewAction } from "./bindings/PreviewAction";
import type { PreviewStart } from "./bindings/PreviewStart";
import type { PreviewView } from "./bindings/PreviewView";
import type { Transport } from "./bindings/Transport";
import type { Volumes } from "./bindings/Volumes";

/**
 * Typed wrappers for the playback commands and events in
 * `src-tauri/src/commands/playback.rs`. Rust owns playback; the UI sends actions and
 * shows the state it's told about.
 */

export function getPlayback(): Promise<PlaybackView> {
  return invoke<PlaybackView>("playback_view");
}

/** Plays the milonga from a track or cortina, replacing whatever is playing. */
export function playFrom(at: PlayPos): Promise<PlaybackView> {
  return invoke<PlaybackView>("playback_play_from", { at });
}

/** Moves within the playing track or cortina. */
export function seek(ms: number): Promise<PlaybackView> {
  return invoke<PlaybackView>("playback_seek", { ms });
}

export function transport(action: Transport): Promise<PlaybackView> {
  return invoke<PlaybackView>("playback_transport", { action });
}

export function getPreview(): Promise<PreviewView | null> {
  return invoke<PreviewView | null>("preview_view");
}

/**
 * Plays a file on the preview (headphone) output. While the music plays on
 * the device the preview would play on, Rust says so, and the DJ is asked
 * first; `undefined` if they cancel (nothing changed).
 */
export async function previewPlay(path: string): Promise<PreviewView | null | undefined> {
  const start = (allowSameAsMain: boolean) =>
    invoke<PreviewStart>("preview_play", { path, allowSameAsMain });
  let started = await start(false);
  if (started.kind === "sameAsMain") {
    if (!(await confirmPreviewOnMain())) return undefined;
    started = await start(true);
  }
  return started.kind === "started" ? started.view : undefined;
}

/** Asks before a preview the dancers would hear (the owner's wording, 2026-12-27). */
function confirmPreviewOnMain(): Promise<boolean> {
  return ask("Preview on same channel as main?", {
    kind: "warning",
    okLabel: "Play",
    cancelLabel: "Cancel",
  });
}

export function previewControl(action: PreviewAction): Promise<PreviewView | null> {
  return invoke<PreviewView | null>("preview_control", { action });
}

/** Each output's volume (0 to 100). */
export function getVolumes(): Promise<Volumes> {
  return invoke<Volumes>("audio_volumes");
}

/** Sets an output's volume at once; Rust remembers it for the next launch. */
export function setVolume(role: OutputRole, volume: number): Promise<Volumes> {
  return invoke<Volumes>("audio_set_volume", { role, volume });
}

export function getAudioDevices(): Promise<AudioDevicesView> {
  return invoke<AudioDevicesView>("audio_devices");
}

/** Chooses an output's device; `null` means the system default. */
export function setAudioDevice(role: OutputRole, device: string | null): Promise<AudioDevicesView> {
  return invoke<AudioDevicesView>("audio_set_device", { role, device });
}

/** Rust sends the main output's state whenever it changes (about 10× a second while playing). */
export function onPlayback(handler: (view: PlaybackView) => void): Promise<UnlistenFn> {
  return listen<PlaybackView>("playback", (event) => handler(event.payload));
}

/**
 * Rust says an output's device, disconnected, is back (it reopened it, paused
 * where it was): what said it was disconnected no longer applies.
 */
export function onOutputBack(handler: (role: OutputRole) => void): Promise<UnlistenFn> {
  return listen<OutputRole>("output-back", (event) => handler(event.payload));
}

/**
 * Rust sends the devices again when an output followed the system default
 * to another device (macOS): the pickers, and the warning about a shared
 * device, follow.
 */
export function onAudioDevices(handler: (view: AudioDevicesView) => void): Promise<UnlistenFn> {
  return listen<AudioDevicesView>("audio-devices", (event) => handler(event.payload));
}

/** Rust sends the preview's state whenever it changes; null when nothing is previewing. */
export function onPreview(handler: (view: PreviewView | null) => void): Promise<UnlistenFn> {
  return listen<PreviewView | null>("preview", (event) => handler(event.payload));
}
