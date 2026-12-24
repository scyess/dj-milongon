import { useEffect, useState } from "react";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import * as ipc from "../ipc/equalizer";
import { listenThenAsk } from "../shared/listening";
import "./eqButton.css";

const NAMES: Record<OutputRole, string> = { main: "Main", preview: "Preview" };

/**
 * "EQ", left of an output's volume slider: opens its equalizer window (or
 * brings it forward). In the accent color while the equalizer is on.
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
  const name = `${NAMES[role]} equalizer`;
  return (
    <button
      type="button"
      className={`eq-button${on ? " on" : ""}`}
      aria-label={`${name}, ${on ? "on" : "off"}`}
      title={`${name} (${on ? "on" : "off"})`}
      onClick={() =>
        void ipc
          .openEqualizer(role)
          .catch((err: unknown) => console.error("The equalizer couldn't open:", err))
      }
    >
      EQ
    </button>
  );
}
