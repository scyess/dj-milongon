import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import { useMilongaStore } from "./milongaStore";

/**
 * The milonga's name, above the list. Clicking it renames the milonga: the
 * name is saved in the milonga file, and the file keeps its own name.
 * Enter or clicking away keeps the new name, Escape cancels, and an empty
 * name goes back to the file's.
 */
export function MilongaTitle({ view }: { view: MilongaView | null }) {
  const generation = useMilongaStore((s) => s.generation);
  /**
   * The milonga being renamed (the store's generation when the field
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

  if (!view) return <h2>Milonga</h2>;

  const finish = (text: string) => {
    const milonga = renaming;
    setRenaming(null);
    if (cancelled.current) {
      cancelled.current = false;
      return;
    }
    const title = text.trim();
    if (milonga === null || title === view.name) return;
    // The store drops it if another milonga has opened since.
    void useMilongaStore
      .getState()
      .edit({ kind: "setTitle", title: title === "" ? null : title }, milonga);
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

  return (
    // Named outright: the button inside would add a space before the comma.
    <h2
      className="milonga-title"
      aria-label={view.dirty ? `${view.name}, unsaved changes` : view.name}
    >
      {editing ? (
        <input
          aria-label="Milonga name"
          defaultValue={view.name}
          // What an empty name falls back to.
          placeholder={view.path ? "Named after its file" : "Untitled milonga"}
          // Opened by a click on the name, so focusing it is expected.
          autoFocus
          onFocus={(e) => e.currentTarget.select()}
          onBlur={(e) => finish(e.currentTarget.value)}
          onKeyDown={onKeyDown}
        />
      ) : (
        <button
          ref={button}
          type="button"
          title="Rename the milonga"
          onClick={() => setRenaming(generation)}
        >
          {view.name}
          <span className="rename-hint" aria-hidden="true">
            ✎
          </span>
        </button>
      )}
      {view.dirty && (
        <span className="dirty-marker" title="Unsaved changes" aria-hidden="true">
          •
        </span>
      )}
    </h2>
  );
}
