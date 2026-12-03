import type { TrackView } from "../ipc/bindings/TrackView";
import { DROP_TARGET_ATTRIBUTE, encodeTarget } from "./dropTarget";
import { formatDuration } from "../shared/duration";
import { useMilongaStore } from "./milongaStore";
import { samePos } from "../player/nowPlaying";
import { PreviewButton } from "../player/PreviewButton";
import { usePlayerStore } from "../player/playerStore";

type Props = {
  cortina: TrackView | null;
  slot: number;
  /** Files are being dragged over this slot. */
  hovered: boolean;
};

/**
 * The slot between two tandas. Empty slots are placeholders; nothing fills
 * them automatically. Click it to see it in the side panel (play from it,
 * preview it).
 */
export function CortinaSlot({ cortina, slot, hovered }: Props) {
  const edit = useMilongaStore((s) => s.edit);
  const select = useMilongaStore((s) => s.select);
  const selected = useMilongaStore(
    (s) => s.selection?.kind === "cortina" && s.selection.slot === slot,
  );
  const playingAt = usePlayerStore((s) => s.playback?.current?.at);
  const playing = samePos(playingAt, { kind: "cortina", slot });
  const classes = [
    "cortina-slot",
    cortina ? "filled" : "empty",
    hovered && "drop-hover",
    cortina?.missing && "track-missing",
    playing && "playing",
    selected && "selected",
  ];

  return (
    <div
      role="group"
      aria-label={`Cortina ${slot + 1}`}
      aria-current={playing || undefined}
      onClick={() => select({ kind: "cortina", slot })}
      className={classes.filter(Boolean).join(" ")}
      title={cortina?.missing ? `File not found: ${cortina.track.path}` : cortina?.track.path}
      {...{ [DROP_TARGET_ATTRIBUTE]: encodeTarget({ kind: "cortina", slot }) }}
    >
      <span className="cortina-label">{playing ? "▶ Cortina" : "Cortina"}</span>
      {cortina ? (
        <>
          <span className="cortina-title">
            {cortina.track.title}
            {cortina.track.orchestra && ` — ${cortina.track.orchestra}`}
          </span>
          {cortina.missing && <span className="badge-missing">missing</span>}
          <span className="cortina-duration">{formatDuration(cortina.track.durationMs)}</span>
          <PreviewButton
            className="preview-button"
            path={cortina.track.path}
            name={`cortina ${slot + 1}`}
            disabled={cortina.missing}
          />
          <button
            type="button"
            className="cortina-clear"
            onClick={(e) => {
              e.stopPropagation();
              void edit({ kind: "clearCortina", slot });
            }}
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
