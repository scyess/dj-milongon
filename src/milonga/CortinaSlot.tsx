import type { TrackView } from "../ipc/bindings/TrackView";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { formatDuration } from "./format";
import { useMilongaStore } from "./milongaStore";

type Props = {
  cortina: TrackView | null;
  slot: number;
  /** Files are being dragged over this slot. */
  hovered: boolean;
};

/** The slot between two tandas. Empty slots are placeholders; nothing fills them automatically. */
export function CortinaSlot({ cortina, slot, hovered }: Props) {
  const edit = useMilongaStore((s) => s.edit);
  const classes = [
    "cortina-slot",
    cortina ? "filled" : "empty",
    hovered && "drop-hover",
    cortina?.missing && "track-missing",
  ];

  return (
    <div
      role="group"
      aria-label={`Cortina ${slot + 1}`}
      className={classes.filter(Boolean).join(" ")}
      title={cortina?.missing ? `File not found: ${cortina.track.path}` : cortina?.track.path}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "cortina", slot }) }}
    >
      <span className="cortina-label">Cortina</span>
      {cortina ? (
        <>
          <span className="cortina-title">
            {cortina.track.title}
            {cortina.track.orchestra && ` — ${cortina.track.orchestra}`}
          </span>
          {cortina.missing && <span className="badge-missing">missing</span>}
          <span className="cortina-duration">{formatDuration(cortina.track.durationMs)}</span>
          <button
            type="button"
            className="cortina-clear"
            onClick={() => edit({ kind: "clearCortina", slot })}
            aria-label={`Remove cortina ${slot + 1}`}
            title="Empty this slot"
          >
            ×
          </button>
        </>
      ) : (
        <span className="cortina-placeholder">Empty: drop a file here</span>
      )}
    </div>
  );
}
