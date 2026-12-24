import { create } from "zustand";
import type { EqState } from "../ipc/bindings/EqState";
import type { OutputRole } from "../ipc/bindings/OutputRole";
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
}

export const initialEqualizerState = { role: "main" as OutputRole, eq: null, error: null };

export const useEqualizerStore = create<EqualizerState>()((set, get) => {
  /** The newest change not yet sent, and whether one is on its way. */
  let wanted: EqState | null = null;
  let sending = false;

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
      return send();
    },
  };
});
