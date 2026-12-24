import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { WaveformLookup } from "./bindings/WaveformLookup";
import type { WaveformReady } from "./bindings/WaveformReady";

/**
 * Typed wrappers for `src-tauri/src/commands/waveform.rs`: each track's
 * waveform, for the player bar.
 */

/**
 * The waveform of a file of the open milonga or the library: ready, being
 * measured (`onWaveform` says when it's ready), or unavailable.
 */
export function getWaveform(path: string): Promise<WaveformLookup> {
  return invoke<WaveformLookup>("waveform", { path });
}

/** A waveform asked for is ready (or found unmeasurable). */
export function onWaveform(handler: (ready: WaveformReady) => void): Promise<UnlistenFn> {
  return listen<WaveformReady>("waveform", (event) => handler(event.payload));
}
