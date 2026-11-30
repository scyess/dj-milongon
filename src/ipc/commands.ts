import { invoke } from "@tauri-apps/api/core";

/**
 * Typed wrappers around Tauri commands. The UI calls these instead of
 * `invoke` directly, so command names and payloads live in one place.
 */
export function getAppVersion(): Promise<string> {
  return invoke<string>("app_version");
}
