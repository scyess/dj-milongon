import type { ReactNode } from "react";
import { useMilongaStore } from "./milongaStore";
import { CortinaPanel } from "./panel/CortinaPanel";
import { MilongaSettings } from "./panel/MilongaSettings";
import { TandaPanel } from "./panel/TandaPanel";
import { TrackPanel } from "./panel/TrackPanel";

/**
 * The panel beside the milonga: shows the selected track, tanda or cortina
 * (each in its own file under `panel/`), or the milonga's settings. Then
 * `children`, whatever the selection.
 */
export function SidePanel({ children }: { children?: ReactNode }) {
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
      {children}
    </aside>
  );
}
