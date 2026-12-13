import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * Rust says a command failed inside the app (a poisoned lock, a failed
 * background task): recorded in the problem log, and the DJ should restart.
 */
export function onProblem(handler: () => void): Promise<UnlistenFn> {
  return listen("problem", () => handler());
}
