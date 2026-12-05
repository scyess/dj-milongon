import { useEffect, useRef, useState } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import { getDisplayLook, pickBackgroundImage, setDisplayLook } from "../ipc/display";
import { DISPLAY_FONTS } from "./fonts";

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** The last part of a path, for showing a file without its folders. */
function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/**
 * In the side panel, under the details: how the display window looks (its
 * background image, font and colors). Changes show on the display right
 * away and are kept in the app settings, the same for every milonga.
 */
export function DisplayLookPanel() {
  const [look, setLook] = useState<DisplayLook | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** What the panel shows; each change builds on it, not on a stale render. */
  const shown = useRef<DisplayLook | null>(null);
  /** The newest look not yet sent (dragging a color picker sends many). */
  const queued = useRef<DisplayLook | null>(null);
  /** A look is on its way to Rust. One at a time, so they arrive in order. */
  const sending = useRef(false);

  const show = (next: DisplayLook) => {
    shown.current = next;
    setLook(next);
  };

  useEffect(() => {
    getDisplayLook().then(show, (err: unknown) => setError(message(err)));
  }, []);

  /** Sends the queued look, then whatever was queued meanwhile. */
  const send = () => {
    const next = queued.current;
    if (sending.current || !next) return;
    queued.current = null;
    sending.current = true;
    setDisplayLook(next)
      .catch(async (err: unknown) => {
        setError(message(err));
        // Back to what Rust kept, unless a newer change is on its way.
        const kept = await getDisplayLook();
        if (!queued.current) show(kept);
      })
      .catch(() => {})
      .finally(() => {
        sending.current = false;
        send();
      });
  };

  if (!look) {
    return error ? (
      <p className="panel-error" role="status">
        {error}
      </p>
    ) : null;
  }

  /** Shows the change at once; Rust saves it and updates the display. */
  const change = (next: Partial<DisplayLook>) => {
    const wanted = { ...(shown.current ?? look), ...next };
    show(wanted);
    setError(null);
    queued.current = wanted;
    send();
  };

  const chooseImage = async () => {
    try {
      const path = await pickBackgroundImage();
      if (path) change({ background: path });
    } catch (err) {
      setError(message(err));
    }
  };

  return (
    <section className="display-look" aria-label="Display look">
      <h3 className="panel-title">Display</h3>
      <div className="panel-field">
        <span className="panel-field-label">Background</span>
        <p className="panel-subtitle" title={look.background ?? undefined}>
          {look.background ? fileName(look.background) : "Plain dark"}
        </p>
        <div className="panel-actions">
          <button type="button" onClick={() => void chooseImage()}>
            Choose image…
          </button>
          {look.background && (
            <button type="button" onClick={() => change({ background: null })}>
              Remove image
            </button>
          )}
        </div>
      </div>
      <div className="panel-field">
        <label htmlFor="field-display-font">Font</label>
        <select
          id="field-display-font"
          value={look.font}
          onChange={(e) => change({ font: e.target.value })}
        >
          {DISPLAY_FONTS.map((font) => (
            <option key={font.name} value={font.name}>
              {font.name}
            </option>
          ))}
        </select>
      </div>
      <div className="display-look-colors">
        <div className="panel-field">
          <label htmlFor="field-display-main">Main color</label>
          <input
            id="field-display-main"
            type="color"
            value={look.mainColor}
            onChange={(e) => change({ mainColor: e.target.value })}
          />
        </div>
        <div className="panel-field">
          <label htmlFor="field-display-highlight">Highlight color</label>
          <input
            id="field-display-highlight"
            type="color"
            value={look.highlightColor}
            onChange={(e) => change({ highlightColor: e.target.value })}
          />
        </div>
      </div>
      <p className="panel-note">
        Highlight marks the playing track and the “Previous Tanda” and “Next Tanda” labels. Details
        use a quieter shade of the main color.
      </p>
      {error && (
        <p className="panel-error" role="status">
          {error}
        </p>
      )}
    </section>
  );
}
