import { Fragment, useState } from "react";
import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplayView } from "../ipc/bindings/DisplayView";
import type { TandaInfo } from "../ipc/bindings/TandaInfo";
import { imageUrl } from "../ipc/display";
import { fileName } from "../shared/path";
import { DisplayContent } from "./DisplayScreen";
import { lookStyle } from "./look";
import { IN_A_WINDOW, useDisplayWindow } from "./useDisplayWindow";
import "./screen.css";

const EXAMPLE_INFO: TandaInfo = {
  orchestra: "Tango Orchestra",
  singer: "Singer",
  years: "1940 – 1942",
  genre: "Tango",
  style: "Traditional",
};
const EXAMPLE_BEFORE: TandaInfo = {
  orchestra: "Vals Orchestra",
  singer: null,
  years: null,
  genre: "Vals",
  style: null,
};
const EXAMPLE_AFTER: TandaInfo = {
  orchestra: "Milonga Orchestra",
  singer: null,
  years: null,
  genre: "Milonga",
  style: null,
};

/**
 * The example the milonga's look is shown with: a tanda of four with its
 * second track playing (so the text and highlight colors both show),
 * between two others.
 */
export const EXAMPLE_TANDA: DisplayView = {
  kind: "tanda",
  info: EXAMPLE_INFO,
  tracks: ["First Tango", "Second Tango", "Third Tango", "Fourth Tango"].map((title) => ({
    title,
    orchestra: null,
  })),
  current: 1,
  previous: EXAMPLE_BEFORE,
  next: EXAMPLE_AFTER,
};

/** And a cortina, after that tanda. */
export const EXAMPLE_CORTINA: DisplayView = {
  kind: "cortina",
  title: "Cortina Title",
  artist: "Artist",
  previous: EXAMPLE_INFO,
  next: EXAMPLE_AFTER,
};

/** A screen's proportions when the display isn't on a known monitor. */
const USUAL_SHAPE = { width: 16, height: 9 };

/**
 * A small copy of the display, in `look`, to scale: the display's own
 * screen (`DisplayContent`, `screen.css`) in a box shaped as the monitor
 * it's set to show on (16:9 in a window, or a monitor not connected).
 * `screen`: what to show: "example", with a Tanda | Cortina switch (the
 * milonga's look, used by both), or a tanda's or cortina slot's own, as
 * it plays (null: nothing yet). `image` is the one Rust has saved: Rust lets
 * windows load an image only then, and a refused load isn't retried for
 * the same URL.
 */
export function DisplayPreview({
  look,
  image,
  screen,
}: {
  look: DisplayLook;
  image: string | null;
  screen: DisplayView | null | "example";
}) {
  const [example, setExample] = useState<"tanda" | "cortina">("tanda");
  const display = useDisplayWindow();
  const monitor =
    display.choice === IN_A_WINDOW
      ? undefined
      : display.screens.find((s) => s.name === display.choice);
  const shape = monitor && monitor.width > 0 && monitor.height > 0 ? monitor : USUAL_SHAPE;
  const shown =
    screen === "example"
      ? example === "tanda"
        ? EXAMPLE_TANDA
        : EXAMPLE_CORTINA
      : (screen ?? ({ kind: "idle" } as const));
  const loadable = image !== null && look.image === image;
  const label = look.image
    ? `Display preview, background: ${fileName(look.image)}`
    : "Display preview, no background image";
  return (
    <>
      <div
        className="display-preview"
        role="img"
        aria-label={label}
        style={{ aspectRatio: `${shape.width} / ${shape.height}` }}
      >
        <div
          className={`display display-${shown.kind}`}
          style={lookStyle(look, loadable ? imageUrl(image) : null)}
          aria-hidden="true"
        >
          <DisplayContent view={shown} showNext={look.showNextTanda} />
        </div>
      </div>
      {screen === "example" && (
        <div className="display-preview-switch" role="group" aria-label="Preview shows">
          {/* Text links (buttons underneath, for the keys and screen readers). */}
          {(["tanda", "cortina"] as const).map((kind, i) => (
            <Fragment key={kind}>
              {i > 0 && <span aria-hidden="true">|</span>}
              <button
                type="button"
                aria-pressed={example === kind}
                onClick={() => setExample(kind)}
              >
                {kind === "tanda" ? "Tanda" : "Cortina"}
              </button>
            </Fragment>
          ))}
        </div>
      )}
    </>
  );
}
