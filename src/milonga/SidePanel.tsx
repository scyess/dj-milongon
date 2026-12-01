import { useRef, useState, type KeyboardEvent } from "react";
import type { MilongaView } from "../ipc/bindings/MilongaView";
import type { TandaOverrides } from "../ipc/bindings/TandaOverrides";
import type { TrackOverrides } from "../ipc/bindings/TrackOverrides";
import type { TrackGap } from "../ipc/bindings/TrackGap";
import type { TrackPos } from "../ipc/bindings/TrackPos";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";
import { formatDuration } from "./format";
import { useMilongaStore } from "./milongaStore";
import { countOverrides, textOverride, titleOverride, yearOverride } from "./overrides";

/** The panel beside the milonga: edits the selected track or tanda. */
export function SidePanel() {
  const view = useMilongaStore((s) => s.view);
  const selection = useMilongaStore((s) => s.selection);

  let content;
  if (
    view &&
    selection?.kind === "track" &&
    view.tandas[selection.at.tanda]?.tracks[selection.at.index]
  ) {
    content = <TrackPanel view={view} at={selection.at} />;
  } else if (view && selection?.kind === "tanda" && view.tandas[selection.index]) {
    content = <TandaPanel view={view} index={selection.index} />;
  } else if (view && selection?.kind === "cortina" && selection.slot < view.cortinas.length) {
    content = <CortinaPanel view={view} slot={selection.slot} />;
  } else {
    content = (
      <>
        <p className="panel-hint">
          Select a track, a tanda header or a cortina to see and edit its details.
        </p>
        {view && <MilongaSettings view={view} />}
      </>
    );
  }
  return (
    <aside className="side-panel" aria-label="Details">
      {content}
    </aside>
  );
}

/** Only sends an edit if the overrides actually changed. */
function useOverrideEditor<T extends object>(current: T, send: (next: T) => void) {
  return (next: T) => {
    const normalize = (o: T) =>
      JSON.stringify(Object.entries(o).filter(([, v]) => v !== null && v !== undefined));
    if (normalize(next) !== normalize(current)) send(next);
  };
}

type TextKey = "orchestra" | "singer" | "genre";

function TrackPanel({ view, at }: { view: MilongaView; at: TrackPos }) {
  const { edit, writeTags } = useMilongaStore.getState();
  const { playFrom } = usePlayerStore.getState();
  const tanda = view.tandas[at.tanda];
  const item = tanda.tracks[at.index];
  const { track, tags, overrides, missing } = item;
  const setOverrides = useOverrideEditor(overrides, (next: TrackOverrides) =>
    edit({ kind: "setTrackOverrides", at, overrides: next }),
  );
  const changes = countOverrides(overrides);
  // Fields re-mount when the track or its values change, discarding stale drafts.
  const key = `${at.tanda}:${at.index}:${track.path}`;

  const textField = (field: TextKey, label: string) => (
    <OverrideField
      key={`${key}:${field}:${track[field]}`}
      label={label}
      shown={track[field] ?? ""}
      original={tags[field] ?? ""}
      overridden={overrides[field] != null}
      origin="File"
      onCommit={(typed) =>
        setOverrides({ ...overrides, [field]: textOverride(typed, tags[field]) })
      }
      onReset={() => setOverrides({ ...overrides, [field]: null })}
    />
  );

  return (
    <>
      <h3 className="panel-title">{track.title}</h3>
      <p className="panel-subtitle" title={track.path}>
        Tanda {at.tanda + 1}, track {at.index + 1} · {track.path.split("/").pop()}
      </p>
      {missing && (
        <p className="panel-warning">The file is missing, so it can't be played or written to.</p>
      )}
      <div className="panel-actions">
        <button
          type="button"
          onClick={() => playFrom({ kind: "track", ...at })}
          disabled={missing}
          title="Play the milonga from this track, replacing what's playing"
        >
          ▶ Play from here
        </button>
        <PreviewButton path={track.path} name={track.title} disabled={missing} text="Preview" />
      </div>

      <OverrideField
        key={`${key}:title:${track.title}`}
        label="Title"
        shown={track.title}
        original={tags.title}
        overridden={overrides.title != null}
        origin="File"
        onCommit={(typed) =>
          setOverrides({ ...overrides, title: titleOverride(typed, tags.title) })
        }
        onReset={() => setOverrides({ ...overrides, title: null })}
      />
      {textField("orchestra", "Orchestra")}
      {textField("singer", "Singer")}
      <OverrideField
        key={`${key}:year:${track.year}`}
        label="Year"
        shown={track.year?.toString() ?? ""}
        original={tags.year?.toString() ?? ""}
        overridden={overrides.year != null}
        origin="File"
        validate={(typed) =>
          yearOverride(typed, tags.year) === "invalid" ? "Enter a four-digit year." : null
        }
        onCommit={(typed) => {
          const year = yearOverride(typed, tags.year);
          if (year !== "invalid") setOverrides({ ...overrides, year });
        }}
        onReset={() => setOverrides({ ...overrides, year: null })}
      />
      {textField("genre", "Genre")}

      <p className="panel-note">Edits are saved in this milonga only.</p>
      <div className="panel-actions">
        <button
          type="button"
          onClick={() => writeTags(at)}
          disabled={changes === 0 || missing}
          title="Save these edits into the audio file's own tags"
        >
          Write changes back to original file
        </button>
      </div>
      <div className="panel-actions">
        <button type="button" className="danger" onClick={() => edit({ kind: "removeTrack", at })}>
          Remove from milonga
        </button>
      </div>
    </>
  );
}

/** A cortina slot: what's in it (read-only), and playing or previewing it. */
function CortinaPanel({ view, slot }: { view: MilongaView; slot: number }) {
  const { edit } = useMilongaStore.getState();
  const { playFrom } = usePlayerStore.getState();
  const cortina = view.cortinas[slot];

  return (
    <>
      <h3 className="panel-title">Cortina {slot + 1}</h3>
      <p className="panel-subtitle">
        Between tanda {slot + 1} and tanda {slot + 2}
      </p>
      {cortina ? (
        <>
          {cortina.missing && (
            <p className="panel-warning">The file is missing, so it can't be played.</p>
          )}
          <div className="panel-actions">
            <button
              type="button"
              onClick={() => playFrom({ kind: "cortina", slot })}
              disabled={cortina.missing}
              title="Play the milonga from this cortina, replacing what's playing"
            >
              ▶ Play from here
            </button>
            <PreviewButton
              path={cortina.track.path}
              name={`cortina ${slot + 1}`}
              disabled={cortina.missing}
              text="Preview"
            />
          </div>
          <dl className="panel-readonly">
            <dt>Title</dt>
            <dd>{cortina.track.title}</dd>
            <dt>Artist</dt>
            <dd>{cortina.track.orchestra ?? "(none)"}</dd>
            <dt>Time</dt>
            <dd>{formatDuration(cortina.track.durationMs)}</dd>
            <dt>File</dt>
            <dd className="panel-path" title={cortina.track.path}>
              {cortina.track.path.split("/").pop()}
            </dd>
          </dl>
          <div className="panel-actions">
            <button
              type="button"
              className="danger"
              onClick={() => edit({ kind: "clearCortina", slot })}
            >
              Empty this slot
            </button>
          </div>
        </>
      ) : (
        <p className="panel-hint">Empty: drag a file from Finder onto this slot to fill it.</p>
      )}
    </>
  );
}

type TandaKey = "orchestra" | "singer" | "years" | "genre";

function TandaPanel({ view, index }: { view: MilongaView; index: number }) {
  const { edit, removeSelected } = useMilongaStore.getState();
  const { playFrom } = usePlayerStore.getState();
  const tanda = view.tandas[index];
  const { info, derived, overrides } = tanda;
  const setOverrides = useOverrideEditor(overrides, (next: TandaOverrides) =>
    edit({ kind: "setTandaOverrides", index, overrides: next }),
  );

  const field = (name: TandaKey, label: string) => (
    <OverrideField
      key={`tanda:${index}:${name}:${info[name]}`}
      label={label}
      shown={info[name] ?? ""}
      original={derived[name] ?? ""}
      overridden={overrides[name] != null}
      origin="From tracks"
      onCommit={(typed) =>
        setOverrides({ ...overrides, [name]: textOverride(typed, derived[name]) })
      }
      onReset={() => setOverrides({ ...overrides, [name]: null })}
    />
  );

  return (
    <>
      <h3 className="panel-title">Tanda {index + 1}</h3>
      <p className="panel-subtitle">
        {tanda.tracks.length} {tanda.tracks.length === 1 ? "track" : "tracks"}
      </p>
      <div className="panel-actions">
        <button
          type="button"
          onClick={() => playFrom({ kind: "track", tanda: index, index: 0 })}
          disabled={tanda.tracks.length === 0}
          title="Play the milonga from this tanda, replacing what's playing"
        >
          ▶ Play this tanda
        </button>
      </div>
      {field("orchestra", "Orchestra")}
      {field("singer", "Singer")}
      {field("years", "Years")}
      {field("genre", "Genre")}
      <StyleField
        key={`tanda:${index}:style:${info.style}`}
        value={info.style ?? ""}
        standard={derived.style ?? ""}
        onChange={(style) =>
          setOverrides({ ...overrides, style: style === derived.style ? null : style })
        }
      />
      <p className="panel-note">
        The other fields come from the tracks unless you change them. Saved in this milonga only.
      </p>
      <div className="panel-actions">
        <button type="button" className="danger" onClick={removeSelected}>
          Remove tanda
        </button>
      </div>
    </>
  );
}

const GAP_NOTES: Record<TrackGap["mode"], string> = {
  none: "Tracks play back to back, with only the silence in the files.",
  fixed: "This much silence is added after each track of a tanda.",
  minimum:
    "At least this much silence between the tracks of a tanda, counting the silence already in the files.",
};

/** Settings saved in this milonga: the gap between tracks, and the cortina fade time. */
function MilongaSettings({ view }: { view: MilongaView }) {
  const { edit } = useMilongaStore.getState();
  const gap = view.trackGap;
  const setGap = (next: TrackGap) => edit({ kind: "setTrackGap", gap: next });

  return (
    <section className="milonga-settings" aria-label="Milonga settings">
      <h3 className="panel-title">This milonga</h3>
      <div className="panel-field">
        <label htmlFor="field-gap-mode">Between tracks of a tanda</label>
        <select
          id="field-gap-mode"
          value={gap.mode}
          onChange={(e) => {
            const mode = e.target.value as TrackGap["mode"];
            const ms = gap.mode === "none" ? DEFAULT_GAP_MS : gap.ms;
            setGap(mode === "none" ? { mode } : { mode, ms });
          }}
        >
          <option value="none">No gap</option>
          <option value="fixed">Fixed gap</option>
          <option value="minimum">Minimum gap</option>
        </select>
      </div>
      {gap.mode !== "none" && (
        <SecondsField
          key={`gap:${gap.mode}:${gap.ms}`}
          id="field-gap"
          label="Gap (seconds)"
          ms={gap.ms}
          min={0}
          onCommit={(ms) => setGap({ mode: gap.mode, ms })}
        />
      )}
      <p className="panel-note">{GAP_NOTES[gap.mode]}</p>
      <SecondsField
        key={`fade:${view.fadeMs}`}
        id="field-fade"
        label="Cortina fade (seconds)"
        ms={view.fadeMs ?? view.defaultFadeMs}
        min={0.5}
        overridden={view.fadeMs !== null}
        onCommit={(ms) => edit({ kind: "setFadeMs", ms: ms === view.defaultFadeMs ? null : ms })}
        onReset={() => edit({ kind: "setFadeMs", ms: null })}
      />
      <p className="panel-note">
        “Fade cortina” fades over this time, then plays 1 second of silence before the next tanda.
      </p>
    </section>
  );
}

/** The gap a newly chosen gap mode starts with. */
const DEFAULT_GAP_MS = 2000;
const MAX_SECONDS = 30;

/** A number of seconds, edited as text and committed on Enter or leaving the field. */
function SecondsField({
  id,
  label,
  ms,
  min,
  overridden = false,
  onCommit,
  onReset,
}: {
  id: string;
  label: string;
  ms: number;
  min: number;
  overridden?: boolean;
  onCommit: (ms: number) => void;
  onReset?: () => void;
}) {
  const shown = String(ms / 1000);
  const [draft, setDraft] = useState(shown);
  const seconds = Number(draft);
  const valid = draft.trim() !== "" && seconds >= min && seconds <= MAX_SECONDS;
  const commit = () => {
    if (valid && draft !== shown) onCommit(Math.round(seconds * 1000));
    else if (!valid) setDraft(shown);
  };
  return (
    <div className={`panel-field${overridden ? " overridden" : ""}`}>
      <label htmlFor={id}>{label}</label>
      <div className="panel-input-row">
        <input
          id={id}
          type="number"
          min={min}
          max={MAX_SECONDS}
          step={0.5}
          value={draft}
          aria-invalid={valid ? undefined : true}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
        />
        {overridden && onReset && (
          <button
            type="button"
            className="reset"
            onClick={onReset}
            aria-label={`Reset ${label}`}
            title="Use the app's default"
          >
            ↺
          </button>
        )}
      </div>
      {!valid && (
        <p className="panel-error">
          Enter {min} to {MAX_SECONDS} seconds.
        </p>
      )}
    </div>
  );
}

/** The styles a tanda can have (the glossary's list). */
const STYLES = ["Traditional", "Nuevo", "Alternative"];

/** A tanda's style: a choice, not read from tags. The default is Traditional. */
function StyleField({
  value,
  standard,
  onChange,
}: {
  value: string;
  /** The style when none is chosen (from Rust: Traditional). */
  standard: string;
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
  onCommit: (typed: string) => void;
  onReset: () => void;
  /** An error message for invalid input, or null. */
  validate?: (typed: string) => string | null;
};

/**
 * One editable field. Changes are committed on Enter or when leaving the
 * field; Escape puts the value back.
 */
function OverrideField({
  label,
  shown,
  original,
  overridden,
  origin,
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
      <label htmlFor={id}>{label}</label>
      <div className="panel-input-row">
        <input
          id={id}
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
