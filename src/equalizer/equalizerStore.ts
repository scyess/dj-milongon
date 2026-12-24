import { create } from "zustand";
import type { EqState } from "../ipc/bindings/EqState";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import type { Preset } from "../ipc/bindings/Preset";
import * as ipc from "../ipc/equalizer";
import { listenThenAsk } from "../shared/listening";
import { message } from "../shared/message";

/**
 * An equalizer window's state: its output's equalizer, as Rust last said
 * or as the DJ is setting it. A slider dragged sends many changes; only
 * the newest waiting one is sent, one at a time, so Rust (and the disk,
 * where it keeps the levels) never falls behind the hand.
 */
export interface EqualizerState {
  role: OutputRole;
  /** Null until Rust has said. */
  eq: EqState | null;
  error: string | null;
  /** Follows the output's equalizer (changed in another window too). Returns how to stop. */
  follow: (role: OutputRole) => () => void;
  /** The DJ changed it (from what's shown now): shown at once, sent to Rust. */
  change: (update: (eq: EqState) => EqState) => Promise<void>;
  /** "Use settings on Main" (the preview's window): the main's now, or null if refused. */
  copyToMain: () => Promise<EqState | null>;
  /** The presets in their folder, by name, as last read (none if it couldn't be). */
  presets: Preset[];
  /** Why the presets couldn't be read or saved, if they couldn't. */
  presetsError: string | null;
  /** Save Preset is on its way (its dialog open). */
  saving: boolean;
  /** The preset the DJ chose or saved last: shown over another just like it. */
  chosePreset: string | null;
  /** A preset chosen: its pre-amp and bands (balance, mono and On/Off stay). */
  choosePreset: (preset: Preset) => Promise<void>;
  /**
   * Reads the presets again (a file may have been put in the folder, or
   * another folder chosen). Only the newest read's answer is shown.
   */
  loadPresets: () => Promise<void>;
  /** Save Preset: this output's levels, as a file the DJ names. */
  savePreset: () => Promise<void>;
}

export const initialEqualizerState = {
  role: "main" as OutputRole,
  eq: null,
  error: null,
  presets: [] as Preset[],
  presetsError: null,
  saving: false,
  chosePreset: null,
};

export const useEqualizerStore = create<EqualizerState>()((set, get) => {
  /** The newest change not yet sent, and whether one is on its way. */
  let wanted: EqState | null = null;
  let sending = false;
  /** Settles once every change so far has been sent (and answered). */
  let draining: Promise<void> = Promise.resolve();
  /** Counts the presets' reads: an answer to any but the newest is out of date. */
  let presetsRead = 0;

  async function send(): Promise<void> {
    if (sending || !wanted) return;
    const eq = wanted;
    wanted = null;
    sending = true;
    try {
      const kept = await ipc.setEqualizer(get().role, eq);
      // A newer change is still to come: keep showing that.
      if (!wanted) set({ eq: kept, error: null });
    } catch (err) {
      set({ error: message(err) });
      // Show what Rust has, not what it refused (unless newer is coming).
      try {
        const eq = await ipc.getEqualizer(get().role);
        if (!wanted) set({ eq });
      } catch {
        // The error above already says something is wrong.
      }
    } finally {
      sending = false;
    }
    return send();
  }

  return {
    ...initialEqualizerState,

    follow: (role) => {
      set({ role });
      const ask = () =>
        void ipc.getEqualizer(role).then(
          (eq) => set({ eq }),
          (err: unknown) => set({ error: message(err) }),
        );
      return listenThenAsk(
        ipc.onEqualizer((changed) => {
          // Not while the DJ's own changes are on their way: theirs win.
          if (changed.role === role && !sending && !wanted) set({ eq: changed.state });
        }),
        ask,
      );
    },

    change: (update) => {
      const now = get().eq;
      // Not before Rust has said what it is.
      if (!now) return Promise.resolve();
      const eq = update(now);
      set({ eq });
      wanted = eq;
      // One on its way already: it sends this one after (same promise).
      if (!sending) draining = send();
      return draining;
    },

    loadPresets: async () => {
      const mine = ++presetsRead;
      try {
        const presets = await ipc.getPresets();
        if (mine === presetsRead) set({ presets, presetsError: null });
      } catch (err) {
        // None to choose from: not the last folder's.
        if (mine === presetsRead) set({ presets: [], presetsError: message(err) });
      }
    },

    choosePreset: (preset) => {
      set({ chosePreset: preset.name });
      return get().change((now) => ({
        ...now,
        levels: { ...now.levels, preamp: preset.levels.preamp, bands: preset.levels.bands },
      }));
    },

    savePreset: async () => {
      if (get().saving) return;
      set({ saving: true });
      try {
        // Rust saves what it has: the DJ's last change first.
        await draining;
        const saved = await ipc.savePreset(get().role);
        if (saved) {
          // Newer than any read on its way.
          presetsRead += 1;
          set({ presets: saved.presets, chosePreset: saved.name, presetsError: null });
        }
      } catch (err) {
        set({ presetsError: message(err) });
      } finally {
        set({ saving: false });
      }
    },

    copyToMain: async () => {
      // Rust copies what it has: the DJ's last change first.
      await draining;
      try {
        const main = await ipc.copyToMain();
        set({ error: null });
        return main;
      } catch (err) {
        set({ error: message(err) });
        return null;
      }
    },
  };
});
