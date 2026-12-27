import type { ReactNode } from "react";

/**
 * A tab's title, with what removes its item (the tanda, the track, the
 * slot's cortina) as a ❌ at its right (the owner's, 2026-12-26: room for
 * "Track Metadata" where the buttons were), doing as the button did.
 */
export function PanelTitle({
  children,
  remove,
}: {
  children: ReactNode;
  remove?: { label: string; title: string; onClick: () => void };
}) {
  return (
    <div className="panel-title-row">
      <h3 className="panel-title">{children}</h3>
      {remove && (
        <button
          type="button"
          className="panel-remove"
          aria-label={remove.label}
          title={remove.title}
          onClick={remove.onClick}
        >
          ❌
        </button>
      )}
    </div>
  );
}
