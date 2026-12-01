import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * Runs `shouldClose` when the DJ closes the window (or quits), and keeps the
 * window open if it resolves to false.
 */
export function onCloseRequested(shouldClose: () => Promise<boolean>): Promise<UnlistenFn> {
  return getCurrentWindow().onCloseRequested(async (event) => {
    if (!(await shouldClose())) event.preventDefault();
  });
}
