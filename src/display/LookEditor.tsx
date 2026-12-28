import { useId, useRef, useState } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import { pickDisplayImage } from "../ipc/display";
import { fileName } from "../shared/path";
import { DisplayPreview } from "./DisplayPreview";
import { DISPLAY_FONTS, isBundled } from "./fonts";
import { useSystemFonts } from "./useSystemFonts";

/** The text sizes' range and step, in percent (Rust's `TEXT_SIZES`). */
const SIZE_MIN = 50;
const SIZE_MAX = 200;
const SIZE_STEP = 5;

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

interface Props {
  /** The look as Rust has it (`null` before a milonga is loaded). */
  look: DisplayLook | null;
  /** Which milonga is open (the store's `generation`). */
  milonga: number;
  /**
   * Saves a new look in the milonga it was made in (dropped if another one
   * is open by then); settles once Rust has it.
   */
  onChange: (look: DisplayLook, milonga: number) => Promise<void>;
  /**
   * What the preview shows: "example" (with a Tanda | Cortina switch: the
   * milonga's look), or a tanda's or cortina slot's own screen (null:
   * nothing yet).
   */
  preview: DisplayView | null | "example";
}

/** A look change not yet saved, and the milonga it was made in. */
interface Draft {
  look: DisplayLook;
  milonga: number;
}

/**
 * How the display looks (background image and its fade, colors, font, text
 * sizes): the
 * milonga's in the Display section, a tanda's or cortina slot's own in its
 * tab, with a preview of the display in it. Changes show here at once and
 * are saved with the milonga; Rust updates the display if it shows this look.
 */
export function LookEditor({ look, milonga, onChange, preview }: Props) {
  const id = useId();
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
      // All saved: show Rust's look again (or what's left of it, if Rust
      // refused a change).
      draftRef.current = null;
      setDraft(null);
      return;
    }
    queued.current = null;
    sending.current = true;
    // Rust's refusals show in the milonga's error banner; the editor then
    // goes back to Rust's look.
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

  if (!shown) return null;
  return (
    <>
      <div className="panel-field">
        <DisplayPreview look={shown} image={look?.image ?? null} screen={preview} />
        <p className="display-image-name" title={shown.image ?? undefined}>
          {shown.image ? fileName(shown.image) : "No background image"}
        </p>
        {shown.image && (
          <div className="display-fade">
            <label htmlFor={`${id}-fade`}>Image Fade</label>
            <input
              id={`${id}-fade`}
              type="range"
              min={0}
              max={100}
              step={5}
              value={shown.imageFade}
              onChange={(e) => change({ imageFade: Number(e.target.value) })}
            />
            <output htmlFor={`${id}-fade`}>{shown.imageFade}%</output>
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
          id={`${id}-background`}
          label="Background Color"
          value={shown.backgroundColor}
          onChange={(backgroundColor) => change({ backgroundColor })}
        />
        <ColorField
          id={`${id}-text`}
          label="Main Text Color"
          value={shown.textColor}
          onChange={(textColor) => change({ textColor })}
        />
        <ColorField
          id={`${id}-highlight`}
          label="Highlight Color"
          value={shown.highlightColor}
          onChange={(highlightColor) => change({ highlightColor })}
        />
      </div>
      <div className="panel-field">
        <label htmlFor={`${id}-font`}>Font</label>
        <FontSelect id={`${id}-font`} value={shown.font} onChange={(font) => change({ font })} />
      </div>
      <div className="display-sizes">
        <SizeField
          id={`${id}-main-size`}
          label="Main Text Size"
          value={shown.mainTextSize}
          onChange={(mainTextSize) => change({ mainTextSize })}
        />
        <SizeField
          id={`${id}-corner-size`}
          label="Previous / Next Size"
          value={shown.cornerTextSize}
          onChange={(cornerTextSize) => change({ cornerTextSize })}
        />
      </div>
      {/* On every look (the owner's, 2026-12-27): any screen shows the next tanda. */}
      <label className="setting-check">
        <input
          type="checkbox"
          checked={shown.showNextTanda}
          onChange={(e) => change({ showNextTanda: e.target.checked })}
        />
        Show Next Tanda
      </label>
      {error && (
        <p className="panel-error" role="status">
          {error}
        </p>
      )}
    </>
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

/** A text size's slider, in percent; its label, slider and value line up with the other's. */
function SizeField({
  id,
  label,
  value,
  onChange,
}: {
  id: string;
  label: string;
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <>
      <label htmlFor={id}>{label}</label>
      <input
        id={id}
        type="range"
        min={SIZE_MIN}
        max={SIZE_MAX}
        step={SIZE_STEP}
        value={value}
        aria-valuetext={`${value}%`}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      {/* The slider says its value itself (aria-valuetext). */}
      <span aria-hidden="true">{value}%</span>
    </>
  );
}

/**
 * The Font list: the fonts that ship with the app (they work on any
 * computer), then those installed on this one, alphabetically, and last
 * those for other alphabets and symbols (the owner's, 2026-12-25). A font
 * this computer doesn't have (a milonga made on another) stays chosen,
 * marked, and shows as the first bundled font until it's there.
 */
function FontSelect({
  id,
  value,
  onChange,
}: {
  id: string;
  value: string;
  onChange: (font: string) => void;
}) {
  const system = useSystemFonts();
  const latin = system?.latin.filter((name) => !isBundled(name)) ?? [];
  const other = system?.other.filter((name) => !isBundled(name)) ?? [];
  const known = isBundled(value) || latin.includes(value) || other.includes(value);
  return (
    <select id={id} value={value} onChange={(e) => onChange(e.target.value)}>
      {!known && (
        // Until the installed fonts are known, a font that may be one of them.
        <option value={value}>{system ? `${value} (not on this computer)` : value}</option>
      )}
      <optgroup label="Included with DJ Milongón">
        {DISPLAY_FONTS.map((font) => (
          <option key={font.name} value={font.name}>
            {font.name}
          </option>
        ))}
      </optgroup>
      {latin.length > 0 && (
        <optgroup label="On This Computer">
          {latin.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </optgroup>
      )}
      {other.length > 0 && (
        <optgroup label="Other Alphabets and Symbols">
          {other.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </optgroup>
      )}
    </select>
  );
}
