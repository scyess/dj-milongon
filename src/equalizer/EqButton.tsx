import { useEffect, useState } from "react";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import * as ipc from "../ipc/equalizer";
import { listenThenAsk } from "../shared/listening";
import "./eqButton.css";
import { useClipping } from "./useClipping";

const NAMES: Record<OutputRole, string> = { main: "Main", preview: "Preview" };

/**
 * "EQ", left of an output's volume slider: opens its equalizer window (or
 * brings it forward). In the accent color while the equalizer is on; red
 * while the output's sound clips (so it's seen with the window closed).
 */
export function EqButton({ role }: { role: OutputRole }) {
  const [on, setOn] = useState(false);
  useEffect(
    () =>
      listenThenAsk(
        ipc.onEqualizer((changed) => {
          if (changed.role === role) setOn(changed.state.on);
        }),
        () =>
          void ipc.getEqualizer(role).then(
            (eq) => setOn(eq.on),
            (err: unknown) => console.error("The equalizer couldn't be read:", err),
          ),
      ),
    [role],
  );
  const clipping = useClipping(role);
  const name = `${NAMES[role]} equalizer`;
  const state = `${on ? "on" : "off"}${clipping ? ", clipping" : ""}`;
  return (
    <button
      type="button"
      className={`eq-button${on ? " on" : ""}${clipping ? " clipping" : ""}`}
      aria-label={`${name}, ${state}`}
      title={`${name} (${state})`}
      onClick={() =>
        void ipc
          .openEqualizer(role)
          .catch((err: unknown) => console.error("The equalizer couldn't open:", err))
      }
    >
      <span className="eq-button-text">EQ</span>
    </button>
  );
}
