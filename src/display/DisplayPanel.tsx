import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import { LookEditor } from "./LookEditor";
import { DisplayOnField } from "./DisplayOnField";
import { useDisplayWindow } from "./useDisplayWindow";

interface Props {
  /** The open milonga's look (`null` before a milonga is loaded). */
  look: DisplayLook | null;
  /** Which milonga is open (the store's `generation`). */
  milonga: number;
  /**
   * Saves a new look in the milonga it was made in (dropped if another one
   * is open by then); settles once Rust has it.
   */
  onChange: (look: DisplayLook, milonga: number) => Promise<void>;
}

/**
 * In the side panel, under the details: opening the display window (on a
 * monitor, full screen, or in a window), and how it looks for this milonga
 * (background, font, colors). Look changes show on the display right away
 * and are saved with the milonga.
 */
export function DisplayPanel({ look, milonga, onChange }: Props) {
  const display = useDisplayWindow();
  return (
    // REVEAL_SECTION's "display" (milonga/reveal.ts): written out, as
    // display/ doesn't use milonga/.
    <section className="display-panel" aria-label="Display" data-reveal="display">
      <div className="display-panel-heading">
        <h3 className="panel-title">Display</h3>
        <button type="button" onClick={() => void display.toggle()} disabled={!display.canAct}>
          {display.toggleLabel}
        </button>
      </div>
      <DisplayOnField id="field-display-on" />
      <LookEditor look={look} milonga={milonga} onChange={onChange} preview="example" />
      {display.error && (
        <p className="panel-error" role="status">
          {display.error}
        </p>
      )}
    </section>
  );
}
