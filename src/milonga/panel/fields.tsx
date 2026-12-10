import { useRef, useState, type KeyboardEvent } from "react";

// The input fields the panels are built from.

/** The styles a tanda can have (the glossary's list). */
const STYLES = ["Traditional", "Nuevo", "Alternative"];

/**
 * A tanda's style: a choice, not read from tags. The default is Traditional;
 * "None" (an empty override) shows no style at all, here or on the display.
 */
export function StyleField({
  value,
  standard,
  onChange,
}: {
  value: string;
  /** The style when the DJ hasn't chosen one (from Rust: Traditional). */
  standard: string;
  /** `""` for None. */
  onChange: (style: string) => void;
}) {
  // Keep an unusual value (e.g. from an older file) selectable rather than lose it.
  const options = STYLES.includes(value) || value === "" ? STYLES : [...STYLES, value];
  return (
    <div className={`panel-field${value !== standard ? " overridden" : ""}`}>
      <label htmlFor="field-style">Style</label>
      <select id="field-style" value={value} onChange={(e) => onChange(e.target.value)}>
        {options.map((style) => (
          <option key={style} value={style}>
            {style}
          </option>
        ))}
        <option value="">None</option>
      </select>
    </div>
  );
}

type FieldProps = {
  label: string;
  /** The value the DJ sees now. */
  shown: string;
  /** The value without the override: from the file, or derived. */
  original: string;
  overridden: boolean;
  /** Where `original` comes from, e.g. "File". */
  origin: string;
  /** More about where `original` comes from (which tag), in a tooltip on an ⓘ by the label. */
  info?: string;
  onCommit: (typed: string) => void;
  onReset: () => void;
  /** An error message for invalid input, or null. */
  validate?: (typed: string) => string | null;
};

/**
 * One editable field. Changes are committed on Enter or when leaving the
 * field; Escape puts the value back.
 */
export function OverrideField({
  label,
  shown,
  original,
  overridden,
  origin,
  info,
  onCommit,
  onReset,
  validate,
}: FieldProps) {
  const [draft, setDraft] = useState(shown);
  // Set when Escape is pressed, so the blur that follows doesn't commit.
  // A ref is a mutable box that survives re-renders without causing one.
  const cancelled = useRef(false);
  const error = validate?.(draft) ?? null;
  const id = `field-${label.toLowerCase()}`;

  const commit = () => {
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    if (!error && draft !== shown) onCommit(draft);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") event.currentTarget.blur();
    if (event.key === "Escape") {
      cancelled.current = true;
      setDraft(shown);
      event.currentTarget.blur();
    }
  };

  return (
    <div className={`panel-field${overridden ? " overridden" : ""}`}>
      <div className="panel-field-head">
        <label htmlFor={id}>{label}</label>
        {info && (
          <>
            {/* Hover for the tooltip. */}
            <span className="field-info" data-tip={info} aria-hidden="true">
              ⓘ
            </span>
            {/* Screen readers hear it with the field instead. */}
            <span id={`${id}-info`} className="visually-hidden">
              {info}
            </span>
          </>
        )}
      </div>
      <div className="panel-input-row">
        <input
          id={id}
          aria-describedby={info ? `${id}-info` : undefined}
          value={draft}
          placeholder={overridden ? "(hidden)" : "(none)"}
          aria-invalid={error ? true : undefined}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
        {overridden && (
          <button
            type="button"
            className="reset"
            onClick={onReset}
            aria-label={`Reset ${label}`}
            title="Use the original value"
          >
            ↺
          </button>
        )}
      </div>
      {error && <p className="panel-error">{error}</p>}
      {overridden && !error && (
        <p className="panel-origin">
          {origin}: {original || "(none)"}
        </p>
      )}
    </div>
  );
}
