import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { useMilongaStore } from "./milongaStore";

type Props = {
  /** The name shown. */
  name: string;
  /** The field's text when it opens (if not `name`: a tanda's own name, empty without one). */
  initial?: string;
  /** The field's name, for screen readers ("Milonga name"). */
  label: string;
  /** What an empty name falls back to, shown in the empty field. */
  placeholder: string;
  /** The button's tooltip ("Rename the milonga"). */
  title: string;
  /**
   * Renames (a trimmed name; null for an empty one, which falls back), in
   * the milonga the field opened in (`milonga`: the store's generation).
   */
  onRename: (name: string | null, milonga: number) => void;
};

/**
 * A name that's renamed by clicking it, as the milonga's and the tandas'
 * are: Enter or clicking away keeps the new name, Escape cancels, an empty
 * name falls back (`placeholder`). It closes if another milonga opens
 * meanwhile, and a rename never lands on that one.
 */
export function RenameField({ name, initial = name, label, placeholder, title, onRename }: Props) {
  const generation = useMilongaStore((s) => s.generation);
  /**
   * The milonga being renamed in (the store's generation when the field
   * opened), or null. Kept from the start, so a rename never lands on a
   * milonga opened meanwhile; the field closes when one is.
   */
  const [renaming, setRenaming] = useState<number | null>(null);
  const editing = renaming !== null && renaming === generation;
  // Set by Escape, so the blur that follows doesn't rename.
  const cancelled = useRef(false);
  // Set by Enter and Escape: the keyboard's focus goes back to the name.
  // (Clicking away leaves the focus where the click put it.)
  const refocus = useRef(false);
  const button = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!editing && refocus.current) {
      refocus.current = false;
      button.current?.focus();
    }
  }, [editing]);

  const finish = (text: string) => {
    const milonga = renaming;
    setRenaming(null);
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    const typed = text.trim();
    if (milonga === null || typed === initial.trim()) return;
    onRename(typed === "" ? null : typed, milonga);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter" || event.key === "Escape") {
      // The focus moves to the name button within this key press: without
      // this, the same Enter would then "click" it and reopen the field.
      event.preventDefault();
      cancelled.current = event.key === "Escape";
      refocus.current = true;
      event.currentTarget.blur();
    }
  };

  return editing ? (
    <input
      className="rename-field"
      aria-label={label}
      defaultValue={initial}
      placeholder={placeholder}
      // Opened by a click on the name, so focusing it is expected.
      autoFocus
      onFocus={(e) => e.currentTarget.select()}
      onBlur={(e) => finish(e.currentTarget.value)}
      onKeyDown={onKeyDown}
      // Its clicks and keys stay its own (a tanda's header selects it).
      onClick={(e) => e.stopPropagation()}
    />
  ) : (
    <button
      ref={button}
      type="button"
      className="rename-button"
      // With the name in full: a long one is cut short (milonga.css).
      title={`${title}: ${name}`}
      // The click goes on to what's around it too (a tanda's header selects
      // the tanda, so its tab shows the one being renamed).
      onClick={() => setRenaming(generation)}
    >
      {name}
      <span className="rename-hint" aria-hidden="true">
        ✎
      </span>
    </button>
  );
}
