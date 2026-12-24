import { useEffect, useState } from "react";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import * as ipc from "../ipc/equalizer";
import { listening } from "../shared/listening";

/**
 * How long the clip light stays lit after the last report: long enough
 * that a single peak is seen. Rust says it up to four times a second
 * while the sound clips, so it stays lit throughout.
 */
export const CLIP_HOLD_MS = 1500;

/** Whether an output's sound is clipping now (or was a moment ago). */
export function useClipping(role: OutputRole): boolean {
  const [lit, setLit] = useState(false);
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = listening(
      ipc.onClipping((clipped) => {
        if (clipped !== role) return;
        setLit(true);
        clearTimeout(timer);
        timer = setTimeout(() => setLit(false), CLIP_HOLD_MS);
      }),
    );
    return () => {
      stop();
      clearTimeout(timer);
      // Another output's now (or none): not lit by this one's.
      setLit(false);
    };
  }, [role]);
  return lit;
}
