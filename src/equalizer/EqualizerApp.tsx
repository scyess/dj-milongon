import { useEffect, useState } from "react";
import type { EqLevels } from "../ipc/bindings/EqLevels";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import { onPreferencesChanged } from "../ipc/settings";
import { usePreferencesStore } from "../settings/preferencesStore";
import { listening } from "../shared/listening";
import { useAppearance } from "../settings/useAppearance";
import { useEqualizerStore } from "./equalizerStore";
import { BANDS, FLAT, LIMIT_DB, readLevel, showLevel, withLevel } from "./levels";
import { useClipping } from "./useClipping";
import "./equalizer.css";

const TITLES: Record<OutputRole, { title: string; output: string }> = {
  main: { title: "Main equalizer", output: "The speakers" },
  preview: { title: "Preview equalizer", output: "The headphones" },
};

/**
 * An equalizer window (one per output, opened by the EQ button by its
 * volume slider): On/Off at the top, then the pre-amp and the ten bands,
 * each a vertical slider from −15 to +15 dB with a box to type a level in,
 * and Reset. The preview's has its own background, so the two are told
 * apart at a glance. Every change is heard at once (Rust glides to it).
 * Under the pre-amp, the clip light: faint, or bright red while the sound
 * clips, with a hint that the pre-amp is the cure.
 */
export function EqualizerApp({ role }: { role: OutputRole }) {
  useAppearance();
  const eq = useEqualizerStore((s) => s.eq);
  const error = useEqualizerStore((s) => s.error);
  const clipping = useClipping(role);
  const { change } = useEqualizerStore.getState();

  // The appearance: as the DJ chose, and as they change it meanwhile.
  useEffect(() => {
    void usePreferencesStore.getState().load();
    return listening(
      onPreferencesChanged((changed) => usePreferencesStore.getState().adopt(changed)),
    );
  }, []);
  useEffect(() => useEqualizerStore.getState().follow(role), [role]);

  const { title, output } = TITLES[role];
  const levels = eq?.levels ?? FLAT;
  const setLevels = (next: (levels: EqLevels) => EqLevels) =>
    void change((now) => ({ ...now, levels: next(now.levels) }));

  return (
    <main className={`equalizer equalizer-${role}`}>
      <header className="eq-header">
        <div>
          <h1>{title}</h1>
          <p className="eq-output">{output}</p>
        </div>
        <OnOff
          on={eq?.on ?? false}
          disabled={!eq}
          onChange={(on) => void change((now) => ({ ...now, on }))}
        />
      </header>
      <div className={`eq-levels${eq?.on ? "" : " eq-off"}`}>
        <div className="eq-scale" aria-hidden="true">
          <span>+{LIMIT_DB}</span>
          <span>0</span>
          <span>−{LIMIT_DB}</span>
        </div>
        <Level
          label="Pre-amp"
          name="Pre-amp"
          db={levels.preamp}
          disabled={!eq}
          onChange={(db) => setLevels((now) => withLevel(now, null, db))}
        />
        <div className="eq-divider" />
        {BANDS.map((band, i) => (
          <Level
            key={band.name}
            label={band.label}
            name={band.name}
            db={levels.bands[i]}
            disabled={!eq}
            onChange={(db) => setLevels((now) => withLevel(now, i, db))}
          />
        ))}
      </div>
      <footer className="eq-footer">
        <span className={`eq-clip${clipping ? " lit" : ""}`} aria-hidden="true">
          <span className="eq-clip-light" />
          Clip
        </span>
        {/* Read out when it changes: the light itself is only seen. */}
        <span role="status" className={`eq-hint${clipping ? " eq-clipping" : ""}`}>
          {hint(clipping, eq?.on ?? true)}
        </span>
        <button
          type="button"
          className="eq-reset"
          disabled={!eq}
          onClick={() => setLevels(() => FLAT)}
        >
          Reset
        </button>
        {error && (
          <p className="eq-error" role="alert">
            {error}
          </p>
        )}
      </footer>
    </main>
  );
}

/**
 * The hint beside the clip light. Off, the pre-amp isn't heard, so clipping
 * then is the recording's own (a loud master): the volume is the cure.
 */
function hint(clipping: boolean, on: boolean): string {
  if (clipping)
    return on ? "Clipping: lower the pre-amp." : "Clipping in the recording: lower the volume.";
  return on
    ? "Boosting? Lower the pre-amp to keep the sound clean."
    : "Off: the music plays as recorded. The levels are kept.";
}

/** The On/Off switch: a slider, as the Phase 2 document asks. */
function OnOff({
  on,
  disabled,
  onChange,
}: {
  on: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="eq-switch">
      <span>{on ? "On" : "Off"}</span>
      <button
        type="button"
        role="switch"
        aria-checked={on}
        aria-label="Equalizer"
        disabled={disabled}
        className={on ? "on" : ""}
        onClick={() => onChange(!on)}
      >
        <span className="eq-knob" />
      </button>
    </label>
  );
}

/**
 * One level: a box to type it in (Enter or leaving the box sets it; a
 * value that isn't a level in the range goes back to the one before;
 * Escape too), a vertical slider, and its label.
 */
function Level({
  label,
  name,
  db,
  disabled,
  onChange,
}: {
  label: string;
  name: string;
  db: number;
  disabled: boolean;
  onChange: (db: number) => void;
}) {
  // What's being typed, while the box has the keyboard.
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    if (typed === null) return;
    const read = readLevel(typed);
    setTyped(null);
    if (read !== null && read !== db) onChange(read);
  };
  return (
    <div className="eq-level">
      <input
        type="text"
        inputMode="decimal"
        className="eq-box"
        aria-label={`${name} (dB)`}
        value={typed ?? showLevel(db)}
        disabled={disabled}
        onFocus={(e) => {
          setTyped(showLevel(db));
          e.currentTarget.select();
        }}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setTyped(showLevel(db));
        }}
      />
      <input
        type="range"
        className="eq-slider"
        aria-label={name}
        aria-valuetext={`${showLevel(db)} dB`}
        min={-LIMIT_DB}
        max={LIMIT_DB}
        step={0.1}
        value={db}
        disabled={disabled}
        onChange={(e) => onChange(Math.round(Number(e.target.value) * 10) / 10)}
        // A double-click puts it back to 0, as most equalizers do.
        onDoubleClick={() => onChange(0)}
      />
      <span className="eq-label">{label}</span>
    </div>
  );
}
