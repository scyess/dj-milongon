import { revealInLibrary } from "../ipc/library";

/** How the main window's page shows a track in the library beside the milonga (App wires it). */
let here: (path: string) => void = () => {};

/** Says how the library beside the milonga shows a track (`library/reveal.ts`'s). */
export function whenShownHere(show: (path: string) => void) {
  here = show;
}

/**
 * "Show in Library" (milestone 18, item 4), from the milonga's right-click
 * menu: the track at `path` shown in the library, selected, the keyboard
 * there; in the library's own window if it's open (Rust tells it, and
 * brings it to the front), else beside the milonga. The milonga and the
 * library meet here, as a drag between them does (`pageDrag.ts`).
 */
export async function showInLibrary(path: string): Promise<void> {
  if ((await revealInLibrary(path)) === "here") here(path);
}
