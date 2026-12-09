import type { MilongaView } from "../../ipc/bindings/MilongaView";
import type { TrackGap } from "../../ipc/bindings/TrackGap";
import { SecondsField } from "../../shared/SecondsField";
import { useMilongaStore } from "../milongaStore";

/** The gap a newly chosen gap mode starts with. */
const DEFAULT_GAP_MS = 2000;

const GAP_NOTES: Record<TrackGap["mode"], string> = {
  none: "Tracks play back to back, with only the silence in the files.",
  fixed: "This much silence is added after each track of a tanda.",
  minimum:
    "At least this much silence between the tracks of a tanda, counting the silence already in the files.",
};

/** Settings saved in this milonga: the gap between tracks, and the cortina fade time. */
export function MilongaSettings({ view }: { view: MilongaView }) {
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
        ms={view.fadeMs}
        min={0.5}
        onCommit={(ms) => edit({ kind: "setFadeMs", ms })}
      />
      <p className="panel-note">
        “Fade cortina” fades over this time, then plays 1 second of silence before the next tanda.
        Saved with this milonga; a new one starts with the default fade time from Settings.
      </p>
    </section>
  );
}
