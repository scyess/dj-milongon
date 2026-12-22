import { FoldButton } from "../shared/FoldStrip";
import { memo, useId, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useMilongaStore } from "./milongaStore";
import { CortinaPanel } from "./panel/CortinaPanel";
import { MilongaSettings } from "./panel/MilongaSettings";
import { RowsPanel } from "./panel/RowsPanel";
import { TandaPanel } from "./panel/TandaPanel";
import { TrackPanel } from "./panel/TrackPanel";
import { sideTabs, type SideTab } from "./selection";

/**
 * The panel beside the milonga, in tabs (`sideTabs`): "Milonga" always (its
 * settings, then `children`: the display's section, shown only there), then
 * the selection's: for a track its tanda's and its own, for a tanda its own,
 * for a cortina its own, for several rows theirs (each view in its own file
 * under `panel/`). Every
 * selection opens its own tab; a tab the DJ opens stays through edits (the
 * store's `tab`).
 */
export const SidePanel = memo(function SidePanel({
  children,
  id: panelId,
  onFold,
  foldButton,
}: {
  children?: ReactNode;
  /** Its element's id (the border beside it says it resizes it). */
  id?: string;
  /** Folds it away (», at its top left), to give the milonga room. */
  onFold?: (collapsed: boolean) => void;
  /** Its » button, for the keyboard's place once it's open again. */
  foldButton?: RefObject<HTMLButtonElement | null>;
}) {
  const view = useMilongaStore((s) => s.view);
  const selection = useMilongaStore((s) => s.selection);
  const opened = useMilongaStore((s) => s.tab);
  const { openTab } = useMilongaStore.getState();
  const id = useId();
  const tabId = (key: SideTab) => `${id}-${key}`;

  const tabs = sideTabs(view, selection);
  const current = opened && tabs.some((t) => t.key === opened) ? opened : tabs[tabs.length - 1].key;

  // Arrow keys (wrapping), Home and End move between the tabs, opening each.
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const at = tabs.findIndex((t) => t.key === current);
    const to = {
      ArrowLeft: (at + tabs.length - 1) % tabs.length,
      ArrowRight: (at + 1) % tabs.length,
      Home: 0,
      End: tabs.length - 1,
    }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    openTab(tabs[to].key);
    document.getElementById(tabId(tabs[to].key))?.focus();
  };

  let content: ReactNode = null;
  if (current === "milonga") {
    content = (
      <>
        {!selection && (
          <p className="panel-hint">
            Select a track, a tanda header or a cortina to see and edit its details.
          </p>
        )}
        {view && <MilongaSettings view={view} />}
        {children}
      </>
    );
  } else if (view && current === "tanda" && selection?.kind === "track") {
    content = <TandaPanel view={view} index={selection.at.tanda} />;
  } else if (view && current === "tanda" && selection?.kind === "tanda") {
    content = <TandaPanel view={view} index={selection.index} />;
  } else if (view && current === "item" && selection?.kind === "track") {
    content = <TrackPanel view={view} at={selection.at} />;
  } else if (view && current === "item" && selection?.kind === "cortina") {
    content = <CortinaPanel view={view} slot={selection.slot} />;
  } else if (view && current === "item" && selection?.kind === "rows") {
    content = <RowsPanel view={view} rows={selection.rows} />;
  }

  return (
    <aside className="side-panel" aria-label="Details" id={panelId}>
      <div className="side-top">
        {onFold && foldButton && panelId && (
          <FoldButton
            id={panelId}
            name="Details"
            side="right"
            onFold={() => onFold(true)}
            button={foldButton}
          />
        )}
        <div className="side-tabs" role="tablist" aria-label="Sections" onKeyDown={onKeyDown}>
          {tabs.map((tab) => (
            <button
              key={tab.key}
              type="button"
              role="tab"
              id={tabId(tab.key)}
              className="side-tab"
              aria-selected={tab.key === current}
              aria-controls={`${id}-panel`}
              tabIndex={tab.key === current ? 0 : -1}
              // The title, which can be long and cut short, in full.
              title={tab.key === "item" ? tab.label : undefined}
              onClick={() => openTab(tab.key)}
            >
              {tab.label}
            </button>
          ))}
        </div>
      </div>
      <div
        className="side-tab-panel"
        id={`${id}-panel`}
        role="tabpanel"
        aria-labelledby={tabId(current)}
      >
        {content}
      </div>
    </aside>
  );
});
