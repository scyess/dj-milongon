import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import { LookEditor } from "./LookEditor";
import { IN_A_WINDOW, useDisplayWindow } from "./useDisplayWindow";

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
  const shownError = display.error;
  return (
    // REVEAL_SECTION's "display" (milonga/reveal.ts): written out, as
    // display/ doesn't use milonga/.
    <section className="display-panel" aria-label="Display" data-reveal="display">
      <div className="display-panel-heading">
        <h3 className="panel-title">Display</h3>
        <button
          type="button"
          onClick={() => void display.toggle()}
          disabled={!display.ready || display.busy}
        >
          {display.open ? "Close display" : "Open display"}
        </button>
      </div>
      <div className="panel-field">
        <label htmlFor="field-display-on">Display on</label>
        <select
          id="field-display-on"
          value={display.choice}
          disabled={display.open}
          // A monitor plugged in since: asked for as the pointer arrives (a
          // native menu takes its options as it opens: on focus is too
          // late on macOS), or the keyboard does.
          onPointerEnter={() => void display.refresh()}
          onFocus={() => void display.refresh()}
          onChange={(e) => display.setChoice(e.target.value)}
        >
          {display.screens.map((screen) => (
            <option key={screen.name} value={screen.name}>
              {screen.name} ({screen.width}×{screen.height}){screen.main ? ", this screen" : ""}
            </option>
          ))}
          <option value={IN_A_WINDOW}>In a window</option>
        </select>
      </div>
      <LookEditor look={look} milonga={milonga} onChange={onChange} />
      {shownError && (
        <p className="panel-error" role="status">
          {shownError}
        </p>
      )}
    </section>
  );
}
