import type { ReactNode } from "react";
import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TrackGap } from "../../ipc/bindings/TrackGap";
import { SecondsField } from "../../shared/SecondsField";
import { useMilongaStore } from "../milongaStore";
import { REVEAL_SECTION } from "../reveal";
import { usePreferencesStore } from "../../settings/preferencesStore";
import { FADE_AT_MAX_SECONDS, FADE_AT_MIN_SECONDS } from "../../shared/fadeTimes";
import { TandaSizes } from "../../shared/TandaSizes";

/** The gap a newly chosen gap mode starts with. */
const DEFAULT_GAP_MS = 2000;

const GAP_NOTES: Record<TrackGap["mode"], ReactNode> = {
  none: "Tracks play back to back, with only the silence in the files.",
  fixed: "This much silence is added after each track of a tanda.",
  // Measuring the silence holds up the controls, the player bar and the
  // display as a track starts (docs/PLAN.md, Vibe Check INV-02).
  minimum: (
    <>
      At least this much silence after each track of a tanda, counting the silence already in the
      files.{" "}
      <strong>
        This requires reading the next track, so it might cause delays in the controls and the
        display if your files are not local to your computer.
      </strong>{" "}
      This will not affect the audio playback.
    </>
  ),
};

/**
 * Settings saved in this milonga: the gap after each track, the cortina
 * fade time and whether cortinas fade by themselves, and the tracks per
 * tanda.
 */
export function MilongaSettings({ view }: { view: MilongaView }) {
  const { edit } = useMilongaStore.getState();
  const gap = view.trackGap;
  const setGap = (next: TrackGap) => edit({ kind: "setTrackGap", gap: next });

  return (
    <section
      className="milonga-settings"
      aria-label="Milonga settings"
      {...{ [REVEAL_SECTION]: "settings" }}
    >
      <h3 className="panel-title">This milonga</h3>
      <div className="panel-field">
        <label htmlFor="field-gap-mode">After each track of a tanda</label>
        <select
          id="field-gap-mode"
          aria-describedby="gap-note"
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
      <p className="panel-note" id="gap-note">
        {GAP_NOTES[gap.mode]}
      </p>
      <SecondsField
        key={`fade:${view.fadeMs}`}
        id="field-fade"
        label="Cortina fade (seconds)"
        ms={view.fadeMs}
        min={0.5}
        onCommit={(ms) => edit({ kind: "setFadeMs", ms })}
      />
      <p className="panel-note">
        “Fade cortina” fades over this time, then plays 1 second of silence before the next tanda.
        Saved with this milonga; a new one starts with the default fade time from Settings.
      </p>
      <CortinaFadeAt atMs={view.cortinaFadeAtMs ?? null} />
      {/* What "Highlight Incomplete" goes by (milestone 18, item 5). */}
      <TandaSizes
        title="Tanda size by genre"
        sizes={view.tandaSizes}
        onChange={(sizes) => edit({ kind: "setTandaSizes", sizes })}
      />
    </section>
  );
}

/**
 * "Cortina auto-fade" (milestone 20, the owner's, 2026-12-27):
 * off unless turned on in each milonga; turned on, at the time Settings
 * gives, which the DJ can change here. A playing cortina then fades at
 * that time, as "Fade cortina" makes it (pressed earlier, it fades then).
 */
function CortinaFadeAt({ atMs }: { atMs: number | null }) {
  const { edit } = useMilongaStore.getState();
  const fallback = usePreferencesStore((s) => s.preferences.defaultCortinaFadeAtMs);
  const set = (ms: number | null) => edit({ kind: "setCortinaFadeAt", ms });
  return (
    <>
      <label className="setting-check">
        <input
          type="checkbox"
          checked={atMs !== null}
          aria-describedby="fade-at-note"
          onChange={(e) => set(e.target.checked ? fallback : null)}
        />
        Cortina auto-fade
      </label>
      {atMs !== null && (
        <SecondsField
          key={`fade-at:${atMs}`}
          id="field-fade-at"
          label="Fade after (seconds)"
          ms={atMs}
          min={FADE_AT_MIN_SECONDS}
          max={FADE_AT_MAX_SECONDS}
          step={1}
          onCommit={(ms) => set(ms)}
        />
      )}
      <p className="panel-note" id="fade-at-note">
        {atMs === null
          ? "Off: a cortina plays to its end unless you press “Fade cortina”."
          : "Each cortina starts fading this long after it starts (a shorter one plays to its end)."}
      </p>
    </>
  );
}
