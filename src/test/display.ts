import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplaySetup } from "../ipc/bindings/DisplaySetup";
import type { SystemFonts } from "../ipc/bindings/SystemFonts";

/** A laptop running the app, with a projector plugged in. */
export const SETUP: DisplaySetup = {
  screens: [
    { name: "Built-in Retina Display", width: 1512, height: 982, main: true },
    { name: "Projector", width: 1920, height: 1080, main: false },
  ],
  choice: "Projector",
  open: false,
};

/** A milonga's look before the DJ changes it (Rust's defaults). */
export const LOOK: DisplayLook = {
  imageFade: 0,
  backgroundColor: "#0b0b0f",
  font: "Lobster",
  textColor: "#f4f1ea",
  highlightColor: "#e8b65c",
  mainTextSize: 100,
  cornerTextSize: 100,
  showNextTanda: true,
};

/** The fonts on a Mac (a few), as Rust lists them. */
export const FONTS: SystemFonts = {
  latin: ["Baskerville", "Didot", "Zapfino"],
  other: ["Al Bayan", "Webdings"],
};

/** Answers the commands the Display section and the display window send on start. */
export function displayHandlers() {
  return { display_setup: () => SETUP, display_look: () => LOOK, system_fonts: () => FONTS };
}
