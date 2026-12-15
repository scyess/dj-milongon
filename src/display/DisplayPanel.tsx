import { useRef, useState, type CSSProperties } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import { imageUrl, pickDisplayImage } from "../ipc/display";
import { DISPLAY_FONTS } from "./fonts";
import { IN_A_WINDOW, useDisplayWindow } from "./useDisplayWindow";
import { fileName } from "../shared/path";

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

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

/** A look change not yet saved, and the milonga it was made in. */
interface Draft {
  look: DisplayLook;
  milonga: number;
}

/**
 * In the side panel, under the details: opening the display window (on a
 * monitor, full screen, or in a window), and how it looks for this milonga
 * (background, font, colors). Look changes show on the display right away
 * and are saved with the milonga.
 */
export function DisplayPanel({ look, milonga, onChange }: Props) {
  const display = useDisplayWindow();
  const [error, setError] = useState<string | null>(null);
  /** A change not yet saved: shown instead of `look` until Rust has it. */
  const [draft, setDraft] = useState<Draft | null>(null);
  const draftRef = useRef<Draft | null>(null);
  /** The newest look not yet sent (dragging a color picker sends many). */
  const queued = useRef<Draft | null>(null);
  /** A look is on its way to Rust. One at a time, so they arrive in order. */
  const sending = useRef(false);

  /** Sends the queued look, then whatever was queued meanwhile. */
  const send = () => {
    const next = queued.current;
    if (sending.current) return;
    if (!next) {
      // All saved: show the milonga's look again (or what's left of it,
      // if Rust refused a change).
      draftRef.current = null;
      setDraft(null);
      return;
    }
    queued.current = null;
    sending.current = true;
    // Rust's refusals show in the milonga's error banner; the panel then
    // goes back to the milonga's look.
    onChange(next.look, next.milonga).finally(() => {
      sending.current = false;
      send();
    });
  };

  // A draft from the milonga before is dropped (and never saved: see onChange).
  const shown = draft?.milonga === milonga ? draft.look : look;

  /** Shows the change at once; Rust saves it in the milonga and updates the display. */
  const change = (next: Partial<DisplayLook>) => {
    const pending = draftRef.current;
    const base = pending?.milonga === milonga ? pending.look : look;
    if (!base) return;
    const wanted = { look: { ...base, ...next }, milonga };
    draftRef.current = wanted;
    setDraft(wanted);
    setError(null);
    queued.current = wanted;
    send();
  };

  const chooseImage = async () => {
    try {
      const path = await pickDisplayImage();
      if (path) change({ image: path });
    } catch (err) {
      setError(message(err));
    }
  };

  const shownError = error ?? display.error;
  return (
    <section className="display-panel" aria-label="Display">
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
      {shown && (
        <>
          <div className="panel-field">
            <span className="panel-field-label">Background image</span>
            <Preview look={shown} image={look?.image ?? null} />
            <p className="display-image-name" title={shown.image ?? undefined}>
              {shown.image ? fileName(shown.image) : "None"}
            </p>
            {shown.image && (
              <div className="display-fade">
                <label htmlFor="field-display-fade">Image Fade</label>
                <input
                  id="field-display-fade"
                  type="range"
                  min={0}
                  max={100}
                  step={5}
                  value={shown.imageFade}
                  onChange={(e) => change({ imageFade: Number(e.target.value) })}
                />
                <output htmlFor="field-display-fade">{shown.imageFade}%</output>
              </div>
            )}
            <div className="panel-actions">
              <button type="button" onClick={() => void chooseImage()}>
                Choose image…
              </button>
              {shown.image && (
                <button type="button" onClick={() => change({ image: null, imageFade: 0 })}>
                  Remove image
                </button>
              )}
            </div>
          </div>
          <div className="display-panel-colors">
            <ColorField
              id="field-display-background"
              label="Background Color"
              value={shown.backgroundColor}
              onChange={(backgroundColor) => change({ backgroundColor })}
            />
            <ColorField
              id="field-display-text"
              label="Main Text Color"
              value={shown.textColor}
              onChange={(textColor) => change({ textColor })}
            />
            <ColorField
              id="field-display-highlight"
              label="Highlight Color"
              value={shown.highlightColor}
              onChange={(highlightColor) => change({ highlightColor })}
            />
          </div>
          <div className="panel-field">
            <label htmlFor="field-display-font">Font</label>
            <select
              id="field-display-font"
              value={shown.font}
              onChange={(e) => change({ font: e.target.value })}
            >
              {DISPLAY_FONTS.map((font) => (
                <option key={font.name} value={font.name}>
                  {font.name}
                </option>
              ))}
            </select>
          </div>
          <p className="panel-note">
            The image is fitted to the screen, with the background color around it. Highlight marks
            the playing track and the “Previous Tanda” and “Next Tanda” labels.
          </p>
        </>
      )}
      {shownError && (
        <p className="panel-error" role="status">
          {shownError}
        </p>
      )}
    </section>
  );
}

/**
 * A small picture of the display's background: the image fitted on its
 * color, faded as on the display. `image` is the one Rust has saved: Rust lets windows load an image
 * only then, and a refused load isn't retried for the same URL.
 */
function Preview({ look, image }: { look: DisplayLook; image: string | null }) {
  const shown = image && look.image === image;
  const layer: CSSProperties = {
    backgroundImage: shown ? `url("${imageUrl(image)}")` : undefined,
    opacity: (100 - look.imageFade) / 100,
  };
  return (
    <div
      className="display-image-preview"
      role="img"
      aria-label={look.image ? `Background: ${fileName(look.image)}` : "No background image"}
      style={{ backgroundColor: look.backgroundColor }}
    >
      <div className="display-image-preview-layer" style={layer} />
    </div>
  );
}

function ColorField({
  id,
  label,
  value,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <div className="panel-field">
      <label htmlFor={id}>{label}</label>
      <input id={id} type="color" value={value} onChange={(e) => onChange(e.target.value)} />
    </div>
  );
}
