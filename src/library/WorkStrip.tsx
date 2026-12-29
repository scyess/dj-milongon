import type { ReactNode } from "react";

/**
 * A line in the library's Tracks tab saying how work in the background
 * goes (Find BpM, adding music): what it does, a bar (moving to and fro
 * while how much is to do isn't known yet: `value` undefined), and its
 * button (Cancel, or Resume), or × to close a summary.
 */
export function WorkStrip({
  text,
  label,
  value,
  max,
  action,
  onClose,
  alert = false,
}: {
  text: ReactNode;
  /** The bar's name, for screen readers ("Finding BpM"). */
  label?: string;
  value?: number;
  max?: number;
  action?: { text: string; title: string; disabled?: boolean; onClick: () => void };
  /** A summary or a failure, closed with ×. */
  onClose?: () => void;
  /** A failure: read out at once. */
  alert?: boolean;
}) {
  return (
    <div
      className={alert ? "work-strip library-error" : "work-strip"}
      role={alert ? "alert" : "status"}
    >
      <span className="work-strip-text">{text}</span>
      {label && (
        <progress value={value} max={value === undefined ? undefined : max} aria-label={label} />
      )}
      {action && (
        <button
          type="button"
          disabled={action.disabled}
          title={action.title}
          onClick={action.onClick}
        >
          {action.text}
        </button>
      )}
      {onClose && (
        <button
          type="button"
          className="work-strip-close"
          aria-label="Close"
          title="Close"
          onClick={onClose}
        >
          ×
        </button>
      )}
    </div>
  );
}
