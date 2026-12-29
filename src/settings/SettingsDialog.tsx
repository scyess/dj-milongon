import { useEffect, useId, useRef, useState } from "react";
import type { Appearance } from "../ipc/bindings/Appearance";
import type { TagMapping } from "../ipc/bindings/TagMapping";
import { getProblemLog, getUsualPresetFolder, onOpenSettings } from "../ipc/settings";
import { useModalOpener } from "../shared/modal";
import { ModalDialog } from "../shared/ModalDialog";
import { SecondsField } from "../shared/SecondsField";
import { FADE_AT_MAX_SECONDS, FADE_AT_MIN_SECONDS } from "../shared/fadeTimes";
import { TandaSizes } from "../shared/TandaSizes";
import { GenreColors } from "./GenreColors";
import { usePreferencesStore } from "./preferencesStore";
import { useTagMappingStore } from "./tagMappingStore";
import { TagMappingEditor } from "./TagMappingEditor";
import { fileName } from "../shared/path";

/** The appearances, in the order offered (a type error if Rust's change). */
const APPEARANCES: Record<Appearance, string> = {
  system: "System default",
  light: "Light",
  dark: "Dark",
};

function isAppearance(value: string): value is Appearance {
  return value in APPEARANCES;
}

/**
 * The Settings window, opened from the app's menu (Settings…, ⌘,). The DJ's
 * preferences, kept for the app rather than in a milonga. Each change takes
 * effect (and is saved) at once; Done, Escape or a click outside closes it.
 *
 * It's modal: while it's open, everything behind it is `inert` (no clicks,
 * no keyboard focus), and the window-wide keys leave the milonga alone (see
 * `modalOpen`).
 *
 * `onTagsReread` runs once Rust has read the milonga's files again with a
 * changed mapping. (A file's tags are the Track Metadata dialog's to show:
 * the list of the selected track's that was here went, the owner's,
 * 2026-12-28.)
 */
export function SettingsDialog({ onTagsReread }: { onTagsReread?: () => void }) {
  const { open, close, detail } = useModalOpener(onOpenSettings);
  const preferences = usePreferencesStore((s) => s.preferences);
  const error = usePreferencesStore((s) => s.error);
  const change = usePreferencesStore((s) => s.change);
  const chooseCortinaFolder = usePreferencesStore((s) => s.chooseCortinaFolder);
  const choosePresetFolder = usePreferencesStore((s) => s.choosePresetFolder);
  const mapping = useTagMappingStore((s) => s.mapping);
  const mappingError = useTagMappingStore((s) => s.error);
  const changeMapping = (next: TagMapping | null) =>
    void useTagMappingStore.getState().change(next, onTagsReread);
  useEffect(() => {
    if (open) void useTagMappingStore.getState().load();
  }, [open]);
  const usualPresets = useUsualPresetFolder(open);

  if (!open) return null;
  return (
    <ModalDialog labelledBy="settings-title" onClose={close} keepEscape={draggingTag}>
      <h2 id="settings-title">Settings</h2>
      <label className="setting-check">
        <input
          type="checkbox"
          checked={preferences.doubleClickToPlay}
          onChange={(e) => void change({ doubleClickToPlay: e.target.checked })}
        />
        Double-click a track or cortina to start playing
      </label>
      <p className="setting-hint">
        Plays the milonga from there, like its “Play from here” button, even while something else
        plays.
      </p>
      <div className="panel-field">
        <label htmlFor="field-appearance">Appearance</label>
        <select
          id="field-appearance"
          value={preferences.appearance}
          onChange={(e) => {
            const appearance = e.target.value;
            if (isAppearance(appearance)) void change({ appearance });
          }}
        >
          {Object.entries(APPEARANCES).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </div>
      <p className="setting-hint under-field">
        System default follows your computer’s light or dark setting.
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
      <SecondsField
        key={`fade-at:${preferences.defaultCortinaFadeAtMs}`}
        id="field-default-fade-at"
        label="Cortinas fade by themselves after (seconds)"
        ms={preferences.defaultCortinaFadeAtMs}
        min={FADE_AT_MIN_SECONDS}
        max={FADE_AT_MAX_SECONDS}
        step={1}
        onCommit={(ms) => void change({ defaultCortinaFadeAtMs: ms })}
      />
      <p className="setting-hint under-field">
        Used when “Cortina auto-fade” is turned on in a milonga (it’s off until then)
      </p>
      <TandaSizes
        title="Default tanda size by genre"
        sizes={preferences.defaultTandaSizes}
        onChange={(defaultTandaSizes) => void change({ defaultTandaSizes })}
      />
      <p className="setting-hint under-field">
        A new milonga starts with these, for “Highlight Incomplete”; each milonga keeps its own
      </p>
      <GenreColors
        colors={preferences.genreColors}
        onChange={(genreColors) => void change({ genreColors })}
      />
      <p className="setting-hint under-field">
        The library shows each genre’s tracks in its color, darker or lighter if the theme needs it
        to be readable
      </p>
      <FolderField
        label="Cortina folder"
        folder={preferences.cortinaFolder ?? null}
        unset={{ name: "None" }}
        remove={{ text: "Remove", label: "Remove cortina folder" }}
        hint="Select a cortina slot to pick a cortina from this folder (and its subfolders)."
        onChoose={() => void chooseCortinaFolder()}
        onRemove={() => void change({ cortinaFolder: null })}
      />
      <FolderField
        label="Equalizer preset folder"
        folder={preferences.presetFolder ?? null}
        unset={{
          name: `${usualPresets ? fileName(usualPresets) : "Equalizer"} (default)`,
          path: usualPresets ?? undefined,
        }}
        remove={{ text: "Use Default", label: "Use the default equalizer preset folder" }}
        hint="The equalizer windows’ Preset list shows the presets (.sde files) in this folder, and Save Preset… saves them here."
        onChoose={() => void choosePresetFolder()}
        onRemove={() => void change({ presetFolder: null })}
      />
      {error && (
        <p className="panel-error" role="alert">
          {error}
        </p>
      )}
      <ProblemLogField show={detail === "problem-log"} />
      <section className="setting-section" aria-labelledby="tag-mapping-title">
        <h3 id="tag-mapping-title">Tag mapping</h3>
        <p className="setting-hint under-field">
          Which tags in your music files each field is read from. The first tag with a value wins.
          Drag tags to change the order. “Write changes back” in the track page writes to the first
          tag with a value and all tags before it, too.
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
      </section>
      <div className="modal-actions">
        {/* The dialog opens with the focus here, so Escape and Enter work at once. */}
        <button type="button" autoFocus onClick={close}>
          Done
        </button>
      </div>
    </ModalDialog>
  );
}

/**
 * Whether a tag is being moved with the keyboard in the tag mapping (dnd-kit
 * marks it `aria-pressed`): Escape then cancels the move, not Settings.
 */
function draggingTag(): boolean {
  return document.querySelector('[aria-roledescription="sortable"][aria-pressed="true"]') !== null;
}

/**
 * Where the app records what went wrong (`problems.log`), so the DJ can
 * find it without a terminal. Asked for each time Settings opens (it's
 * only there while Settings is open). `show`: opened to show it.
 */
function ProblemLogField({ show }: { show: boolean }) {
  const [path, setPath] = useState<string | null | undefined>(undefined);
  const section = useRef<HTMLElement>(null);
  // Opened to show it (the problem banner's "Where's the log?", and only
  // then): highlighted, and brought into the middle of the window, with the
  // focus, once its path is there.
  useEffect(() => {
    if (show && path !== undefined) {
      section.current?.scrollIntoView?.({ block: "center" });
      section.current?.focus();
    }
  }, [show, path]);
  useEffect(() => {
    let cancelled = false;
    getProblemLog()
      .then((p) => {
        if (!cancelled) setPath(p);
      })
      .catch(() => {
        if (!cancelled) setPath(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  return (
    <section
      ref={section}
      className={show ? "setting-section highlighted" : "setting-section"}
      aria-labelledby="problem-log-title"
      tabIndex={-1}
    >
      <h3 id="problem-log-title">Problem log</h3>
      <p className="setting-hint under-field">
        If something goes wrong, the app notes it in this file, with the date and time (UTC).
      </p>
      {path !== undefined && <p className="setting-folder-path">{path ?? "Not available"}</p>}
    </section>
  );
}

/** Where the equalizer presets are kept unless chosen (Rust's), once open. */
function useUsualPresetFolder(open: boolean): string | null {
  const [folder, setFolder] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    let live = true;
    getUsualPresetFolder().then(
      (found) => live && setFolder(found),
      () => {
        // Shown without its path: the folder still works.
      },
    );
    return () => {
      live = false;
    };
  }, [open]);
  return folder;
}

/**
 * A folder the DJ chooses with the system's folder dialog (Rust's): the
 * cortinas', the equalizer presets'. Unset, it shows `unset` (the usual
 * folder, if there's one); `remove` unsets it.
 */
function FolderField({
  label,
  folder,
  unset,
  remove,
  hint,
  onChoose,
  onRemove,
}: {
  label: string;
  folder: string | null;
  unset: { name: string; path?: string };
  remove: { text: string; label: string };
  hint: string;
  onChoose: () => void;
  onRemove: () => void;
}) {
  const labelId = useId();
  const path = folder ?? unset.path;
  return (
    <div className="panel-field setting-folder" role="group" aria-labelledby={labelId}>
      <span id={labelId} className="panel-field-label">
        {label}
      </span>
      <p className="setting-folder-name">{folder ? fileName(folder) : unset.name}</p>
      {path && <p className="setting-folder-path">{path}</p>}
      <div className="panel-actions">
        <button type="button" onClick={onChoose}>
          Choose folder…
        </button>
        {folder && (
          <button type="button" onClick={onRemove} aria-label={remove.label}>
            {remove.text}
          </button>
        )}
      </div>
      <p className="setting-hint under-field">{hint}</p>
    </div>
  );
}
