import { useRef, useState, type KeyboardEvent, type ReactNode } from "react";

// The input fields the panels are built from.

/** The styles a tanda can have (the glossary's list). */
const STYLES = ["Traditional", "Nuevo", "Alternative"];

/**
 * A tanda's style: a choice, not read from tags. The default is Traditional;
 * "None" (an empty value) shows no style at all, here or on the display.
 */
export function StyleField({
  value,
  onChange,
}: {
  value: string;
  /** `""` for None. */
  onChange: (style: string) => void;
}) {
  // Keep an unusual value (e.g. from an older file) selectable rather than lose it.
  const options = STYLES.includes(value) || value === "" ? STYLES : [...STYLES, value];
  return (
    <div className="panel-field">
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

type TextFieldProps = {
  label: string;
  /** The value the DJ sees now. */
  shown: string;
  /** More about where the value comes from (which tag), in a tooltip on an ⓘ by the label. */
  info?: string;
  onCommit: (typed: string) => void;
  /** An error message for invalid input, or null. */
  validate?: (typed: string) => string | null;
  /** Shown while the field is empty. */
  placeholder?: string;
  /** Said by screen readers with the field (a placeholder may not be): "Mixed". */
  note?: string;
  /** Added to the field's classes. */
  className?: string;
  /** After the input, on its row. */
  after?: ReactNode;
  /** Under the input, unless there's an error to show. */
  below?: ReactNode;
};

/**
 * One editable text field. Changes are committed on Enter or when leaving
 * the field; Escape puts the value back.
 */
export function TextField({
  label,
  shown,
  info,
  onCommit,
  validate,
  placeholder = "(none)",
  note,
  className,
  after,
  below,
}: TextFieldProps) {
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
    <div className={className ? `panel-field ${className}` : "panel-field"}>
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
          aria-describedby={
            [info && `${id}-info`, note && `${id}-note`].filter(Boolean).join(" ") || undefined
          }
          value={draft}
          placeholder={placeholder}
          aria-invalid={error ? true : undefined}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={onKeyDown}
        />
        {after}
      </div>
      {note && (
        <span id={`${id}-note`} className="visually-hidden">
          {note}
        </span>
      )}
      {error ? <p className="panel-error">{error}</p> : below}
    </div>
  );
}

type OverrideFieldProps = Omit<TextFieldProps, "className" | "after" | "below"> & {
  /** The value without the DJ's edit: from the file. */
  original: string;
  overridden: boolean;
  /** Where `original` comes from, e.g. "File". */
  origin: string;
  onReset: () => void;
  /** ↺'s name for screen readers; "Reset <label>" by default. */
  resetLabel?: string;
  /**
   * A field showing "Mixed" (several tracks): clears it for them all, as an
   * emptied field does for one (an empty field that stays empty commits
   * nothing). The owner's choice, 2026-12-17.
   */
  onClearAll?: () => void;
};

/**
 * A track's field, whose edits can be written to its audio file (outside
 * the app): an edited one is marked, says what the file has, and has ↺ to
 * go back to it. (A tanda's fields are the milonga's own: plain `TextField`s.)
 */
export function OverrideField({
  original,
  overridden,
  origin,
  onReset,
  resetLabel,
  onClearAll,
  label,
  placeholder,
  ...field
}: OverrideFieldProps) {
  return (
    <TextField
      {...field}
      label={label}
      placeholder={placeholder ?? (overridden ? "(hidden)" : "(none)")}
      className={overridden ? "overridden" : undefined}
      after={
        <>
          {onClearAll && (
            <button
              type="button"
              className="reset"
              onClick={onClearAll}
              aria-label={`Clear ${label} for all selected tracks`}
              title="Leave blank for all selected tracks"
            >
              ✕
            </button>
          )}
          {overridden && (
            <button
              type="button"
              className="reset"
              onClick={onReset}
              aria-label={resetLabel ?? `Reset ${label}`}
              title="Use the original value"
            >
              ↺
            </button>
          )}
        </>
      }
      below={
        overridden && (
          <p className="panel-origin">
            {origin}: {original || "(none)"}
          </p>
        )
      }
    />
  );
}
