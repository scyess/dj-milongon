import type { MilongaView } from "../../ipc/bindings/MilongaView";
import { PreviewButton } from "../../player/PreviewButton";
import { usePlayerStore } from "../../player/playerStore";
import { formatDuration } from "../../shared/duration";
import { useMilongaStore } from "../milongaStore";
import { CortinaPicker } from "./CortinaPicker";
import { OwnDisplay } from "./OwnDisplay";
import { fileName } from "../../shared/path";
import { RowRepairButton } from "../RepairButton";

/** A cortina slot: what's in it (read-only), and playing or previewing it. */
export function CortinaPanel({ view, slot }: { view: MilongaView; slot: number }) {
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
            <>
              <p className="panel-warning">The file is missing, so it can't be played.</p>
              <RowRepairButton id={cortina.id} name={`cortina ${slot + 1}`} inPanel />
            </>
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
              {fileName(cortina.track.path)}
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
        <p className="panel-hint">
          Empty: pick a cortina below, or drag a file from Finder or a track onto this slot.
        </p>
      )}
      <CortinaPicker slot={slot} current={cortina?.track.path ?? null} />
      <OwnDisplay
        owner={{ kind: "cortina", slot }}
        own={view.cortinaLooks[slot]}
        item={view.cortinaIds[slot]}
      />
    </>
  );
}
