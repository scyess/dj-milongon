import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { EqState } from "./bindings/EqState";
import type { EqualizerChanged } from "./bindings/EqualizerChanged";
import type { OutputRole } from "./bindings/OutputRole";
import type { Preset } from "./bindings/Preset";
import type { PresetSaved } from "./bindings/PresetSaved";

/**
 * Typed wrappers for each output's equalizer (`src-tauri/src/commands/equalizer.rs`):
 * Rust keeps it and plays through it; the page shows and sets it.
 */

/** An output's equalizer: whether it's on, and its levels. */
export function getEqualizer(role: OutputRole): Promise<EqState> {
  return invoke<EqState>("equalizer_view", { role });
}

/** Sets an output's equalizer; Rust keeps its levels in range, and for the next launch. */
export function setEqualizer(role: OutputRole, eq: EqState): Promise<EqState> {
  return invoke<EqState>("equalizer_set", { role, eq });
}

/** The preview's settings on the main's equalizer (not whether it's on): the main's, now. */
export function copyToMain(): Promise<EqState> {
  return invoke<EqState>("equalizer_use_on_main");
}

/** The presets in their folder (Documents/DJ Milongón/Equalizer, or Settings'), by name: read afresh. */
export function getPresets(): Promise<Preset[]> {
  return invoke<Preset[]>("equalizer_presets");
}

/**
 * Save Preset: an output's pre-amp and bands as a .sde file, through the
 * system's Save dialog. Its name and the presets afterwards, or null if
 * called off.
 */
export function savePreset(role: OutputRole): Promise<PresetSaved | null> {
  return invoke<PresetSaved | null>("equalizer_preset_save", { role });
}

/** Opens an output's equalizer window (or brings it forward). */
export function openEqualizer(role: OutputRole): Promise<void> {
  return invoke("equalizer_window_open", { role });
}

/** An output's equalizer changed in another window. */
export function onEqualizer(handler: (changed: EqualizerChanged) => void): Promise<UnlistenFn> {
  return listen<EqualizerChanged>("equalizer", (event) => handler(event.payload));
}

/** An output's sound is clipping (said up to four times a second while it goes on). */
export function onClipping(handler: (role: OutputRole) => void): Promise<UnlistenFn> {
  return listen<OutputRole>("clipping", (event) => handler(event.payload));
}

/** The output an equalizer window is for, by its label (Rust names it). */
export function roleOfWindow(label: string): OutputRole {
  return label === "equalizer-preview" ? "preview" : "main";
}
