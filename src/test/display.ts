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

/** Answers the command the Display control sends on start. */
export function displayHandlers() {
  return { display_setup: () => SETUP };
}
