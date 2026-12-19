import { IN_A_WINDOW, useDisplayWindow } from "./useDisplayWindow";

/**
 * "Display on": a monitor (full screen) or "In a window". The same choice
 * wherever it's shown (the Display section, the 🖥️'s dialog): it's the
 * display window's shared state. Locked while the display is open.
 */
export function DisplayOnField({ id }: { id: string }) {
  const display = useDisplayWindow();
  return (
    <div className="panel-field">
      <label htmlFor={id}>Display on</label>
      <select
        id={id}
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
  );
}
