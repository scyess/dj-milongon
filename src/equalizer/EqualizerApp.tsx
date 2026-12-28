import { useEffect, useState } from "react";
import type { EqLevels } from "../ipc/bindings/EqLevels";
import type { Preset } from "../ipc/bindings/Preset";
import type { OutputRole } from "../ipc/bindings/OutputRole";
import { onPreferencesChanged } from "../ipc/settings";
import { usePreferencesStore } from "../settings/preferencesStore";
import { listening } from "../shared/listening";
import { useAppearance } from "../settings/useAppearance";
import { useEqualizerStore } from "./equalizerStore";
import {
  BALANCE_LIMIT,
  BANDS,
  FLAT,
  LIMIT_DB,
  presetOf,
  readLevel,
  showBalance,
  showLevel,
  withLevel,
} from "./levels";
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
 * Balance and Mono (which follow On/Off too), and Reset (all of them back:
 * centered, not mono). The preview's also has "Use settings on Main". The preview's has its own background, so the two are told
 * apart at a glance. Every change is heard at once (Rust glides to it).
 * Under the pre-amp, the clip light: faint, or bright red while the sound
 * clips, with a hint that the pre-amp is the cure.
 */
export function EqualizerApp({ role }: { role: OutputRole }) {
  useAppearance();
  const eq = useEqualizerStore((s) => s.eq);
  const error = useEqualizerStore((s) => s.error);
  const presetsError = useEqualizerStore((s) => s.presetsError);
  const presets = useEqualizerStore((s) => s.presets);
  const chosePreset = useEqualizerStore((s) => s.chosePreset);
  const clipping = useClipping(role);
  const { change } = useEqualizerStore.getState();

  // The appearance: as the DJ chose, and as they change it meanwhile. The
  // presets are read again too: the DJ may have chosen another folder.
  useEffect(() => {
    void usePreferencesStore.getState().load();
    return listening(
      onPreferencesChanged((changed) => {
        const before = usePreferencesStore.getState().preferences.presetFolder;
        usePreferencesStore.getState().adopt(changed);
        if ((changed.presetFolder ?? null) !== (before ?? null))
          void useEqualizerStore.getState().loadPresets();
      }),
    );
  }, []);
  useEffect(() => useEqualizerStore.getState().follow(role), [role]);
  useEffect(() => void useEqualizerStore.getState().loadPresets(), []);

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
        <Presets
          presets={presets}
          shown={eq ? presetOf(presets, eq.levels, chosePreset) : null}
          disabled={!eq}
          onChoose={(preset) => void useEqualizerStore.getState().choosePreset(preset)}
        />
        <Switch
          text={eq?.on ? "On" : "Off"}
          name="Equalizer"
          on={eq?.on ?? false}
          disabled={!eq}
          onChange={(on) => void change((now) => ({ ...now, on }))}
        />
      </header>
      <div className={`eq-levels${eq?.on ? "" : " eq-off"}`}>
        {/* In dB, said so (the owner's, 2026-12-27); a slider says it when read out. */}
        <div className="eq-scale" aria-hidden="true">
          <span>+{LIMIT_DB} dB</span>
          <span>0 dB</span>
          <span>−{LIMIT_DB} dB</span>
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
      <div className={`eq-mix${eq?.on ? "" : " eq-off"}`}>
        <div className="eq-balance">
          <span className="eq-mix-name" aria-hidden="true">
            Balance
          </span>
          <span className="eq-side" aria-hidden="true">
            L
          </span>
          <input
            type="range"
            aria-label="Balance"
            aria-valuetext={showBalance(levels.balance)}
            min={-BALANCE_LIMIT}
            max={BALANCE_LIMIT}
            step={1}
            value={levels.balance}
            disabled={!eq}
            onChange={(e) => {
              const balance = Math.round(Number(e.target.value));
              setLevels((now) => ({ ...now, balance }));
            }}
            // A double-click centers it, as the levels' sliders go to 0.
            onDoubleClick={() => setLevels((now) => ({ ...now, balance: 0 }))}
          />
          <span className="eq-side" aria-hidden="true">
            R
          </span>
          {/* Shows it, and centers it (the keyboard's way back, too). */}
          <button
            type="button"
            className="eq-balance-value"
            aria-label="Center the balance"
            title="Center the balance"
            disabled={!eq || levels.balance === 0}
            onClick={() => setLevels((now) => ({ ...now, balance: 0 }))}
          >
            {showBalance(levels.balance)}
          </button>
        </div>
        <Switch
          text="Mono"
          name="Mono"
          on={levels.mono}
          disabled={!eq}
          onChange={(mono) => setLevels((now) => ({ ...now, mono }))}
        />
        {role === "preview" && <CopyToMain disabled={!eq} />}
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
        {[error, presetsError].map(
          (said) =>
            said && (
              <p key={said} className="eq-error" role="alert">
                {said}
              </p>
            ),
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

/**
 * The presets: a list ("Manual" unless the levels are a preset's), read
 * again as the pointer or the keyboard reaches it (a file may have been
 * put in the folder meanwhile), and Save Preset beside it.
 */
function Presets({
  presets,
  shown,
  disabled,
  onChoose,
}: {
  presets: Preset[];
  shown: string | null;
  disabled: boolean;
  onChoose: (preset: Preset) => void;
}) {
  const { loadPresets, savePreset } = useEqualizerStore.getState();
  const saving = useEqualizerStore((s) => s.saving);
  return (
    <div className="eq-presets">
      <select
        aria-label="Preset"
        value={shown ?? ""}
        disabled={disabled}
        onPointerEnter={() => void loadPresets()}
        onFocus={() => void loadPresets()}
        onChange={(e) => {
          const preset = presets.find((p) => p.name === e.target.value);
          if (preset) onChoose(preset);
        }}
      >
        {/* "" is never a preset's name: a file's is never empty. */}
        <option value="">Manual</option>
        {presets.map((preset) => (
          <option key={preset.name} value={preset.name}>
            {preset.name}
          </option>
        ))}
      </select>
      <button type="button" disabled={disabled || saving} onClick={() => void savePreset()}>
        Save Preset…
      </button>
    </div>
  );
}

/**
 * "Use settings on Main", in the preview's window: the main's equalizer
 * takes these settings (not whether it's on). Says so for a moment.
 */
function CopyToMain({ disabled }: { disabled: boolean }) {
  // What to say, and a count that restarts its moment at each copy.
  const [done, setDone] = useState<{ said: string; count: number } | null>(null);
  const count = done?.count;
  useEffect(() => {
    if (count === undefined) return;
    const timer = setTimeout(() => setDone(null), 3000);
    return () => clearTimeout(timer);
  }, [count]);
  const copy = async () => {
    const main = await useEqualizerStore.getState().copyToMain();
    if (!main) return;
    // Off, the DJ won't hear it yet.
    const said = main.on ? "Main equalizer set." : "Main equalizer set (it's off).";
    setDone((before) => ({ said, count: (before?.count ?? 0) + 1 }));
  };
  return (
    <span className="eq-use-on-main">
      <button type="button" disabled={disabled} onClick={() => void copy()}>
        Use settings on Main
      </button>
      <span className="eq-done" aria-live="polite">
        {done?.said ?? ""}
      </span>
    </span>
  );
}

/** A switch (On/Off, Mono): a slider, as the Phase 2 document asks. */
function Switch({
  text,
  name,
  on,
  disabled,
  onChange,
}: {
  /** Shown beside it. */
  text: string;
  /** Its name, for a screen reader (its state says on or off). */
  name: string;
  on: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="eq-switch">
      <span>{text}</span>
      <button
        type="button"
        role="switch"
        aria-checked={on}
        aria-label={name}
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
