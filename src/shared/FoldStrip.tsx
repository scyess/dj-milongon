import type { RefObject } from "react";
import { classNames } from "./classNames";
import "./fold.css";

/**
 * A panel folded away: a thin strip with the button that opens it again,
 * its name written down the strip.
 */
export function FoldStrip({
  id,
  name,
  icon,
  onOpen,
  button,
  action,
  note,
  dropArea,
}: {
  /** The panel's id (the strip takes it while it's folded). */
  id: string;
  /** "Library", "Details". */
  name: string;
  icon: string;
  onOpen: () => void;
  button?: RefObject<HTMLButtonElement | null>;
  /** What its button does, if not "Show the <name>". */
  action?: string;
  /** Something gone wrong to say (its button failed), under it. */
  note?: string | null;
  /** Where something dragged is dropped (marked by `attribute`), outlined while it's over it. */
  dropArea?: { attribute: string; over: boolean };
}) {
  const label = action ?? `Show the ${name.toLowerCase()}`;
  return (
    <aside
      className={classNames("fold-strip", dropArea?.over && "drop-hover")}
      id={id}
      aria-label={name}
      {...(dropArea ? { [dropArea.attribute]: "" } : {})}
    >
      <button
        ref={button}
        type="button"
        className="fold-open"
        aria-expanded={false}
        aria-controls={id}
        aria-label={label}
        title={label}
        onClick={onOpen}
      >
        <span aria-hidden="true">{icon}</span> {name}
      </button>
      {note && (
        <p className="fold-note" role="alert">
          {note}
        </p>
      )}
    </aside>
  );
}

/** The button that folds a panel away: « on the left one, » on the right one. */
export function FoldButton({
  id,
  name,
  side,
  onFold,
  button,
}: {
  id: string;
  name: string;
  side: "left" | "right";
  onFold: () => void;
  button: RefObject<HTMLButtonElement | null>;
}) {
  return (
    <button
      ref={button}
      type="button"
      className="fold-button"
      aria-expanded={true}
      aria-controls={id}
      aria-label={`Hide the ${name.toLowerCase()}`}
      title={`Hide the ${name.toLowerCase()}, to give the milonga room`}
      onClick={onFold}
    >
      {side === "left" ? "«" : "»"}
    </button>
  );
}
