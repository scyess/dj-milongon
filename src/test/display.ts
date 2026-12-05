import type { DisplayLook } from "../ipc/bindings/DisplayLook";
import type { DisplaySetup } from "../ipc/bindings/DisplaySetup";

/** A laptop running the app, with a projector plugged in. */
export const SETUP: DisplaySetup = {
  screens: [
    { name: "Built-in Retina Display", width: 1512, height: 982, main: true },
    { name: "Projector", width: 1920, height: 1080, main: false },
  ],
  choice: "Projector",
  open: false,
};

/** The look Rust starts with (its defaults). */
export const LOOK: DisplayLook = {
  background: null,
  font: "Lobster",
  mainColor: "#f4f1ea",
  highlightColor: "#e8b65c",
};

/** Answers the commands the Display control and look panel send on start. */
export function displayHandlers() {
  return { display_setup: () => SETUP, display_look: () => LOOK };
}
