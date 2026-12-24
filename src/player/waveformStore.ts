import { useEffect } from "react";
import { create } from "zustand";
import type { Waveform } from "../ipc/bindings/Waveform";
import type { WaveformLookup } from "../ipc/bindings/WaveformLookup";
import * as ipc from "../ipc/waveform";
import { listening } from "../shared/listening";

/**
 * The waveforms the player bar has asked Rust for, by path: ready, being
 * measured (Rust says when it's ready), or unavailable.
 */
export type WaveformsState = {
  known: Record<string, WaveformLookup>;
  /**
   * Hears the waveforms Rust measured (the first `want` starts listening
   * too, if this hasn't yet). Returns how to stop.
   */
  follow: () => () => void;
  /**
   * Asks for a file's waveform, unless it's ready or being measured: once
   * listening, so Rust's news of it can't come unheard.
   */
  want: (path: string) => void;
  /** Stops listening and forgets every waveform (for the tests). */
  reset: () => void;
};

export const initialWaveformsState = {
  known: {} as Record<string, WaveformLookup>,
};

export const useWaveformsStore = create<WaveformsState>()((set, get) => {
  const keep = (path: string, lookup: WaveformLookup) =>
    set((state) => ({ known: { ...state.known, [path]: lookup } }));
  /** Listening to Rust's `waveform`: settles once listening (or failed to). */
  let heard: Promise<unknown> | null = null;
  let stopHearing = () => {};
  const hear = () => {
    if (!heard) {
      const started = ipc.onWaveform(({ path, lookup }) => keep(path, lookup));
      heard = started.catch(() => {});
      stopHearing = listening(started);
    }
    return heard;
  };
  const stop = () => {
    stopHearing();
    stopHearing = () => {};
    heard = null;
  };
  return {
    ...initialWaveformsState,

    follow: () => {
      void hear();
      return stop;
    },

    reset: () => {
      stop();
      set(initialWaveformsState);
    },

    want: (path) => {
      const now = get().known[path]?.kind;
      // Unavailable is asked again: the file may be there now (a drive
      // plugged in); Rust keeps a file it couldn't decode, so it's cheap.
      if (now === "ready" || now === "pending") return;
      keep(path, { kind: "pending" });
      // Listening first (as `listenThenAsk`): a waveform measured just
      // after the answer "pending" is told at once.
      void hear()
        .then(() => ipc.getWaveform(path))
        .then(
          (lookup) => {
            // Told meanwhile (the event came first): that's newer.
            if (get().known[path]?.kind === "pending") keep(path, lookup);
          },
          () => keep(path, { kind: "unavailable" }),
        );
    },
  };
});

/** The waveform of the file at `path`, once Rust has it (asked for here). */
export function useWaveform(path: string | null): Waveform | null {
  useEffect(() => {
    if (path) useWaveformsStore.getState().want(path);
  }, [path]);
  const lookup = useWaveformsStore((s) => (path ? s.known[path] : undefined));
  return lookup?.kind === "ready" ? lookup.waveform : null;
}
