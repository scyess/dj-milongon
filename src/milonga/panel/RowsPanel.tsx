import { MAC } from "../../shared/platform";
import { describeRows, type Row } from "../selection";

/**
 * The side panel for several rows (`rows.ts`): what's selected, and what
 * can be done with them. (Editing their tracks' details together comes
 * next: milestone 10, item 2.)
 */
export function RowsPanel({ rows }: { rows: Row[] }) {
  return (
    <section className="rows-panel" aria-label="Selected rows">
      <h3 className="panel-title">{describeRows(rows)} selected</h3>
      <p className="panel-hint">
        Delete removes them from the milonga (their tandas stay, even emptied).{" "}
        {MAC ? "⌘-click" : "Ctrl-click"} adds or removes a row; Shift-click selects every row up to
        it.
      </p>
    </section>
  );
}
