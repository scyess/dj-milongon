import { invoke } from "@tauri-apps/api/core";

/**
 * Puts `text` on the system's clipboard ("Copy File Path"), through Tauri's
 * clipboard plugin: a native menu's click isn't one in the page, which the
 * web view's own clipboard would want. The plugin's own command
 * (tauri-plugin-clipboard-manager, Rust): its npm wrapper is this one
 * line, without a license file to list. The app only writes to the
 * clipboard, never reads it.
 */
export function copyText(text: string): Promise<void> {
  return invoke<void>("plugin:clipboard-manager|write_text", { text });
}
