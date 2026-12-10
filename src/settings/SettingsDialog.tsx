import { useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import type { TrackView } from "../ipc/bindings/TrackView";
import { onOpenSettings } from "../ipc/settings";
import { SecondsField } from "../shared/SecondsField";
import { usePreferencesStore } from "./preferencesStore";
import { useTagMappingStore } from "./tagMappingStore";
import { TagMappingEditor } from "./TagMappingEditor";
import { TrackTags } from "./TrackTags";

/**
 * The Settings window, opened from the app's menu (Settings…, ⌘,). The DJ's
 * preferences, kept for the app rather than in a milonga. Each change takes
 * effect (and is saved) at once; Done, Escape or a click outside closes it.
 *
 * It's modal: while it's open, everything behind it is `inert` (no clicks,
 * no keyboard focus), and the window-wide keys leave the milonga alone (see
 * `modalOpen`).
 *
 * `file` is the file selected in the milonga, whose tags it shows next to
 * the tag mapping; `onTagsReread` runs once Rust has read the milonga's
 * files again with a changed mapping.
 */
export function SettingsDialog({
  file = null,
  onTagsReread,
}: {
  file?: TrackView | null;
  onTagsReread?: () => void;
}) {
  const [open, setOpen] = useState(false);
  /** `open` for the menu's listener, which is set up once. */
  const openRef = useRef(false);
  const preferences = usePreferencesStore((s) => s.preferences);
  const error = usePreferencesStore((s) => s.error);
  const change = usePreferencesStore((s) => s.change);
  const chooseCortinaFolder = usePreferencesStore((s) => s.chooseCortinaFolder);
  const mapping = useTagMappingStore((s) => s.mapping);
  const mappingError = useTagMappingStore((s) => s.error);
  const changeMapping = (next: TagMapping | null) =>
    void useTagMappingStore.getState().change(next, onTagsReread);
  /** Where the keyboard's focus was, to give it back on closing. */
  const returnTo = useRef<Element | null>(null);
  const backdrop = useRef<HTMLDivElement>(null);

  useEffect(() => {
    // Subscribing is async: unsubscribe even if unmounted before it's done.
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onOpenSettings(() => {
      // Chosen again while open: keep where the focus was before.
      if (openRef.current) return;
      returnTo.current = document.activeElement;
      openRef.current = true;
      setOpen(true);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const close = () => {
    // A field being typed in keeps its text on blur (the fade time): keep
    // it on Escape too, as on Done.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    openRef.current = false;
    setOpen(false);
    if (returnTo.current instanceof HTMLElement) returnTo.current.focus();
  };

  useEffect(() => {
    if (open) void useTagMappingStore.getState().load();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    // Everything else on the page goes inert: Tab can't leave the dialog.
    const behind = [...document.body.children].filter(
      (element) => element !== backdrop.current && !element.hasAttribute("inert"),
    );
    behind.forEach((element) => element.setAttribute("inert", ""));
    // Escape closes, wherever the focus is (even on the page itself),
    // unless it's cancelling a keyboard drag in the tag mapping (dnd-kit
    // marks the tag being moved `aria-pressed`).
    const onKeyDown = (event: KeyboardEvent) => {
      const dragging = document.querySelector(
        '[aria-roledescription="sortable"][aria-pressed="true"]',
      );
      if (event.key === "Escape" && !event.defaultPrevented && !dragging) close();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      behind.forEach((element) => element.removeAttribute("inert"));
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  if (!open) return null;
  // On the page itself (a portal), so the rest of the page can go inert.
  return createPortal(
    <div ref={backdrop} className="modal-backdrop" onClick={close}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-title"
        className="modal"
        // Focusable, so a click on its text keeps the focus in it.
        tabIndex={-1}
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="settings-title">Settings</h2>
        <label className="setting-check">
          <input
            type="checkbox"
            checked={preferences.doubleClickToPlay}
            onChange={(e) => void change({ doubleClickToPlay: e.target.checked })}
          />
          Double-click a track to start playing
        </label>
        <p className="setting-hint">
          Plays the milonga from that track, like its “Play from here” button, even while another
          track plays.
        </p>
        <SecondsField
          key={`fade:${preferences.defaultFadeMs}`}
          id="field-default-fade"
          label="Default cortina fade (seconds)"
          ms={preferences.defaultFadeMs}
          min={0.5}
          onCommit={(ms) => void change({ defaultFadeMs: ms })}
        />
        <p className="setting-hint under-field">
          The cortina fade time (in seconds) a new milonga starts with
        </p>
        <CortinaFolderField
          folder={preferences.cortinaFolder ?? null}
          onChoose={() => void chooseCortinaFolder()}
          onRemove={() => void change({ cortinaFolder: null })}
        />
        {error && (
          <p className="panel-error" role="alert">
            {error}
          </p>
        )}
        <section className="setting-section" aria-labelledby="tag-mapping-title">
          <h3 id="tag-mapping-title">Tag mapping</h3>
          <p className="setting-hint under-field">
            Which tags in your music files each field is read from. The first tag with a value wins.
            Drag tags to change the order. “Write changes back” in the track page writes to the
            first tag with a value and all tags before it, too.
          </p>
          {mapping && <TagMappingEditor mapping={mapping} onChange={changeMapping} />}
          {mappingError && (
            <p className="panel-error" role="alert">
              {mappingError}
            </p>
          )}
          <div className="panel-actions">
            <button type="button" onClick={() => changeMapping(null)}>
              Reset tag mapping
            </button>
          </div>
          {mapping && <TrackTags file={file} mapping={mapping} onChange={changeMapping} />}
        </section>
        <div className="modal-actions">
          {/* The dialog opens with the focus here, so Escape and Enter work at once. */}
          <button type="button" autoFocus onClick={close}>
            Done
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

/** The last part of a path: a folder's name. */
function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** Where the cortinas are: chosen with the system's folder dialog. */
function CortinaFolderField({
  folder,
  onChoose,
  onRemove,
}: {
  folder: string | null;
  onChoose: () => void;
  onRemove: () => void;
}) {
  const labelId = useId();
  return (
    <div className="panel-field setting-folder" role="group" aria-labelledby={labelId}>
      <span id={labelId} className="panel-field-label">
        Cortina folder
      </span>
      <p className="setting-folder-name">{folder ? folderName(folder) : "None"}</p>
      {folder && <p className="setting-folder-path">{folder}</p>}
      <div className="panel-actions">
        <button type="button" onClick={onChoose}>
          Choose folder…
        </button>
        {folder && (
          <button type="button" onClick={onRemove} aria-label="Remove cortina folder">
            Remove
          </button>
        )}
      </div>
      <p className="setting-hint under-field">
        Select a cortina slot to pick a cortina from this folder (and its subfolders).
      </p>
    </div>
  );
}
