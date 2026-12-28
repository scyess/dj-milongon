import { useState } from "react";

/**
 * The longest gap or fade, in seconds. Must match Rust's `FADE_RANGE_MS`
 * (milonga/model.rs), as must the fade fields' `min` of 0.5.
 */
const MAX_SECONDS = 30;

/**
 * A number of seconds (a gap, a fade time), edited as text and committed on
 * Enter or leaving the field. Used by the milonga's settings and the app's.
 * Up to `max` (a gap's or fade's longest unless said), in steps of `step`.
 */
export function SecondsField({
  id,
  label,
  ms,
  min,
  max = MAX_SECONDS,
  step = 0.5,
  onCommit,
}: {
  id: string;
  label: string;
  ms: number;
  min: number;
  max?: number;
  step?: number;
  onCommit: (ms: number) => void;
}) {
  const shown = String(ms / 1000);
  const [draft, setDraft] = useState(shown);
  const seconds = Number(draft);
  const valid = draft.trim() !== "" && seconds >= min && seconds <= max;
  const commit = () => {
    if (valid && draft !== shown) onCommit(Math.round(seconds * 1000));
    else if (!valid) setDraft(shown);
  };
  return (
    <div className="panel-field">
      <label htmlFor={id}>{label}</label>
      <div className="panel-input-row">
        <input
          id={id}
          type="number"
          min={min}
          max={max}
          step={step}
          value={draft}
          aria-invalid={valid ? undefined : true}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
        />
      </div>
      {!valid && (
        <p className="panel-error">
          Enter {min} to {max} seconds.
        </p>
      )}
    </div>
  );
}
